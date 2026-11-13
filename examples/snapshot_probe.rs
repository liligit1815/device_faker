//! Exercises the production broker in independent root processes, entirely under /data/local/tmp.
#![allow(dead_code)]
#[path = "../src/build_values.rs"]
mod build_values;
#[path = "../src/config.rs"]
mod config;
#[path = "../src/identity.rs"]
mod identity;
#[path = "../src/process_identity.rs"]
mod process_identity;
#[path = "../src/profile_broker.rs"]
mod profile_broker;
#[path = "../src/profile_snapshot.rs"]
mod profile_snapshot;
#[path = "../src/profile_storage.rs"]
mod profile_storage;
#[path = "../src/runtime_profile.rs"]
mod runtime_profile;
use anyhow::{Result, ensure};
use profile_snapshot::{InactiveReason, Snapshot, Target};
use std::{
    fs,
    os::{fd::AsRawFd, unix::fs::PermissionsExt},
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};
const PACKAGE: &str = "io.github.liligit1815.devicefaker.appprobe";
const REVISION_A: &str = "11111111-1111-4111-8111-111111111111";
const REVISION_B: &str = "22222222-2222-4222-8222-222222222222";
struct OwnedProcess(Child);
impl OwnedProcess {
    fn stop(&mut self) -> Result<()> {
        if self.0.try_wait()?.is_none() {
            self.0.kill()?;
        }
        self.0.wait()?;
        Ok(())
    }
}
impl Drop for OwnedProcess {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
struct Directory(PathBuf);
struct NativeTail(process_identity::ProcessIdentity);
impl NativeTail {
    fn stop(&self) -> Result<()> {
        if self.0.alive()? {
            ensure!(
                unsafe { libc::kill(self.0.pid as i32, libc::SIGKILL) } == 0,
                "native test child cleanup failed"
            );
        }
        for _ in 0..100 {
            if !self.0.alive()? {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        anyhow::bail!("native test child did not exit")
    }
}
impl Drop for NativeTail {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn target(uid: u32) -> Target {
    Target {
        package: PACKAGE.into(),
        user: 0,
        uid,
    }
}
fn acquire(directory: &Path, uid: u32) -> Result<Snapshot> {
    profile_broker::acquire_at(
        &profile_broker::Paths {
            module: &directory.join("module"),
            config: &directory.join("config.toml"),
            profiles: &directory.join("profiles"),
            identity_socket: &directory.join("identity/service.sock"),
        },
        &target(uid),
        std::process::id(),
    )
}
fn publish(
    directory: &Path,
    uid: u32,
    signer: &str,
    label: Option<&str>,
    revision: &str,
) -> Result<()> {
    let content = match label {
        Some(label) => format!(
            "revision='{revision}'\n[bindings.'{PACKAGE}@0']\nuid={uid}\nsigners=['{signer}']\n[[apps]]\npackage='{PACKAGE}@0'\nmodel='{label}'\n[apps.runtime]\nimei='001234567890123'\ngsf_id='18446744073709551615'\nlatitude=0.0\nlongitude=0.0\n[[apps]]\npackage='io.unrelated.app'\nmodel='UNRELATED_PRIVATE_PROFILE'"
        ),
        None => "# No selected applications\n".into(),
    };
    let temporary = directory.join("config.new");
    fs::write(&temporary, content)?;
    fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
    fs::rename(temporary, directory.join("config.toml"))?;
    Ok(())
}
fn launch(directory: &Path, uid: u32, tag: &str) -> Result<OwnedProcess> {
    Ok(OwnedProcess(
        Command::new(std::env::current_exe()?)
            .arg("--client")
            .arg(directory)
            .arg(uid.to_string())
            .arg(tag)
            .spawn()?,
    ))
}
fn receipt(directory: &Path, child: &mut OwnedProcess, tag: &str) -> Result<Snapshot> {
    let path = directory.join(format!("{tag}.json"));
    for _ in 0..150 {
        if path.exists() {
            let bytes = fs::read(&path)?;
            ensure!(
                !String::from_utf8_lossy(&bytes).contains("UNRELATED_PRIVATE_PROFILE"),
                "another application's profile was disclosed"
            );
            return Ok(serde_json::from_slice(&bytes)?);
        }
        ensure!(
            child.0.try_wait()?.is_none(),
            "client {tag} exited before receiving a snapshot"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    anyhow::bail!("client {tag} snapshot timed out")
}
fn expect(snapshot: &Snapshot, label: Option<&str>) -> Result<()> {
    ensure!(
        snapshot.merged.as_ref().and_then(|m| m.model.as_deref()) == label,
        "snapshot model mismatch"
    );
    if let Some(merged) = &snapshot.merged {
        ensure!(
            merged.runtime.imei.as_deref() == Some("001234567890123")
                && merged.runtime.gsf_id.as_deref() == Some("18446744073709551615"),
            "identifier serialization changed values"
        );
    }
    Ok(())
}
fn suite(dex: &Path, uid: u32, signer: &str) -> Result<()> {
    let start = Instant::now();
    let path = PathBuf::from(format!(
        "/data/local/tmp/df-snapshot-suite-{}",
        std::process::id()
    ));
    fs::create_dir(&path)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
    let directory = Directory(path);
    let path = &directory.0;
    fs::create_dir(path.join("module"))?;
    fs::write(
        path.join("module/module.prop"),
        "id=standalone_snapshot_test\n",
    )?;
    let mut helper = OwnedProcess(
        Command::new("/system/bin/app_process")
            .env("CLASSPATH", dex)
            .arg("/system/bin")
            .arg("io.github.liligit1815.devicefaker.identity.IdentityService")
            .arg("--serve")
            .arg(path.join("module"))
            .arg(path.join("identity/service.sock"))
            .spawn()?,
    );
    for _ in 0..100 {
        if path.join("identity/service.sock").exists() {
            break;
        }
        ensure!(
            helper.0.try_wait()?.is_none(),
            "identity helper failed to start"
        );
        std::thread::sleep(Duration::from_millis(30));
    }
    let observed = identity::lookup(&path.join("identity/service.sock"), PACKAGE, 0)?;
    ensure!(
        observed.uid == uid && observed.signers == [signer],
        "unexpected test installation"
    );
    let maps = fs::read_to_string("/proc/self/maps")?.to_lowercase();
    ensure!(!maps.contains("lsposed") && !maps.contains("lspd"));
    publish(path, uid, signer, Some("A"), REVISION_A)?;
    let mut main = launch(path, uid, "main")?;
    let first = receipt(path, &mut main, "main")?;
    expect(&first, Some("A"))?;
    publish(path, uid, signer, Some("B"), REVISION_B)?;
    let mut worker = launch(path, uid, "worker")?;
    let second = receipt(path, &mut worker, "worker")?;
    ensure!(
        serde_json::to_value(&first)? == serde_json::to_value(&second)?,
        "separate broker process did not recover the original snapshot"
    );
    main.stop()?;
    let mut late = launch(path, uid, "late")?;
    expect(&receipt(path, &mut late, "late")?, Some("A"))?;
    worker.stop()?;
    late.stop()?;
    let mut fresh = launch(path, uid, "fresh")?;
    let updated = receipt(path, &mut fresh, "fresh")?;
    expect(&updated, Some("B"))?;
    ensure!(updated.revision.as_deref() == Some(REVISION_B));
    publish(path, uid, signer, Some("C"), REVISION_A)?;
    let mut concurrent = Vec::new();
    for index in 0..8 {
        let tag = format!("concurrent{index}");
        concurrent.push((launch(path, uid, &tag)?, tag));
    }
    for (child, tag) in &mut concurrent {
        let reply = receipt(path, child, tag)?;
        ensure!(
            serde_json::to_value(&reply)? == serde_json::to_value(&updated)?,
            "concurrent process received a different snapshot"
        );
    }
    fresh.stop()?;
    for (child, _) in &mut concurrent {
        child.stop()?;
    }
    let store = profile_storage::Store::open(&path.join("profiles"), &profile_broker::boot_id()?)?;
    ensure!(
        store.reap(
            |p| Ok(p.alive()?),
            |uid| Ok(process_identity::for_uid(uid)?)
        )? == 1,
        "dead generation was not reaped"
    );
    publish(path, uid, signer, Some("native-parent"), REVISION_A)?;
    let mut forker = OwnedProcess(
        Command::new(std::env::current_exe()?)
            .arg("--fork-client")
            .arg(path)
            .arg(uid.to_string())
            .arg("forker")
            .spawn()?,
    );
    expect(
        &receipt(path, &mut forker, "forker")?,
        Some("native-parent"),
    )?;
    let native_pid: u32 = fs::read_to_string(path.join("native.pid"))?.parse()?;
    let tail = NativeTail(
        process_identity::ProcessIdentity::read(native_pid)?
            .ok_or_else(|| anyhow::anyhow!("native child missing"))?,
    );
    for _ in 0..100 {
        if process_identity::for_uid(uid)?.contains(&tail.0)
            && fs::metadata(path.join("native.json"))?.len() > 0
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    ensure!(
        process_identity::for_uid(uid)?.contains(&tail.0),
        "native child did not adopt the test UID"
    );
    let inherited: Snapshot = serde_json::from_slice(&fs::read(path.join("native.json"))?)?;
    expect(&inherited, Some("native-parent"))?;
    forker.stop()?;
    ensure!(
        store.reap(
            |p| Ok(p.alive()?),
            |uid| Ok(process_identity::for_uid(uid)?)
        )? == 0,
        "native tail was lost during cleanup"
    );
    publish(
        path,
        uid,
        signer,
        Some("next-native-generation"),
        REVISION_B,
    )?;
    let mut native_worker = launch(path, uid, "native_worker")?;
    expect(
        &receipt(path, &mut native_worker, "native_worker")?,
        Some("native-parent"),
    )?;
    native_worker.stop()?;
    tail.stop()?;
    ensure!(
        store.reap(
            |p| Ok(p.alive()?),
            |uid| Ok(process_identity::for_uid(uid)?)
        )? == 1,
        "native generation did not drain"
    );
    publish(path, uid, signer, None, REVISION_A)?;
    let mut original = launch(path, uid, "original")?;
    expect(&receipt(path, &mut original, "original")?, None)?;
    publish(path, uid, signer, Some("D"), REVISION_A)?;
    let mut original_worker = launch(path, uid, "original_worker")?;
    expect(
        &receipt(path, &mut original_worker, "original_worker")?,
        None,
    )?;
    original.stop()?;
    original_worker.stop()?;
    let mut enabled = launch(path, uid, "enabled")?;
    expect(&receipt(path, &mut enabled, "enabled")?, Some("D"))?;
    enabled.stop()?;
    publish(path, uid, &"0".repeat(64), Some("wrong-signer"), REVISION_B)?;
    let mut rejected = launch(path, uid, "rejected")?;
    let rejected_view = receipt(path, &mut rejected, "rejected")?;
    ensure!(
        rejected_view.inactive == Some(InactiveReason::IdentityUnavailable)
            && rejected_view.merged.is_none()
    );
    publish(path, uid, signer, Some("E"), REVISION_B)?;
    let mut still_original = launch(path, uid, "still_original")?;
    expect(&receipt(path, &mut still_original, "still_original")?, None)?;
    rejected.stop()?;
    still_original.stop()?;
    let mut final_child = launch(path, uid, "final_child")?;
    expect(&receipt(path, &mut final_child, "final_child")?, Some("E"))?;
    fs::write(path.join("module/disable"), "")?;
    ensure!(
        acquire(path, uid).is_err(),
        "disabled module supplied a snapshot"
    );
    final_child.stop()?;
    ensure!(
        store.reap(
            |p| Ok(p.alive()?),
            |uid| Ok(process_identity::for_uid(uid)?)
        )? == 1
    );
    for _ in 0..100 {
        if helper.0.try_wait()?.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    ensure!(
        helper.0.try_wait()?.is_some() && !path.join("identity/service.sock").exists(),
        "helper cleanup failed"
    );
    println!(
        "SNAPSHOT_SUITE_OK clients=20 concurrent_clients=8 native_fork_tail=1 separate_process_recovery=1 main_exit=1 cold_restart=1 original_view=1 signer_failure=1 private_payload=1 module_disable=1 lsposed_loaded=0 elapsed_ms={}",
        start.elapsed().as_millis()
    );
    Ok(())
}
fn main() -> Result<()> {
    ensure!(
        unsafe { libc::geteuid() } == 0,
        "standalone test requires root"
    );
    let args: Vec<_> = std::env::args().collect();
    ensure!(args.len() == 5, "invalid probe arguments");
    if args[1] == "--client" || args[1] == "--fork-client" {
        let path = Path::new(&args[2]);
        ensure!(
            args[2].starts_with("/data/local/tmp/df-snapshot-suite-")
                && args[4]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_'),
            "invalid test scope"
        );
        let uid = args[3].parse()?;
        let snapshot = acquire(path, uid)?;
        let duplicate = acquire(path, uid)?;
        ensure!(
            serde_json::to_value(&snapshot)? == serde_json::to_value(&duplicate)?,
            "repeat request changed the snapshot"
        );
        if args[1] == "--fork-client" {
            let bytes = serde_json::to_vec(&snapshot)?;
            let file = fs::File::create(path.join("native.json"))?;
            let pid = unsafe { libc::fork() };
            ensure!(pid >= 0, "test fork failed");
            if pid == 0 {
                unsafe {
                    if libc::setgroups(0, std::ptr::null()) != 0
                        || libc::setgid(uid) != 0
                        || libc::setuid(uid) != 0
                    {
                        libc::_exit(2);
                    }
                    if libc::write(file.as_raw_fd(), bytes.as_ptr().cast(), bytes.len())
                        != bytes.len() as isize
                    {
                        libc::_exit(3);
                    }
                    libc::close(file.as_raw_fd());
                    libc::sleep(60);
                    libc::_exit(0);
                }
            }
            fs::write(path.join("native.pid"), pid.to_string())?;
        }
        let temporary = path.join(format!("{}.new", args[4]));
        fs::write(&temporary, serde_json::to_vec(&snapshot)?)?;
        fs::rename(temporary, path.join(format!("{}.json", args[4])))?;
        std::thread::sleep(Duration::from_secs(60));
        return Ok(());
    }
    ensure!(args[1] == "--suite", "unknown mode");
    suite(Path::new(&args[2]), args[3].parse()?, &args[4])
}
