//! Runs product recovery code against exclusively synthetic Android properties.
//! Never installs a module, changes density, or touches app/user identifiers.
#[path = "../src/authenticated_frame.rs"]
mod authenticated_frame;
#[path = "../src/bounded_command.rs"]
mod bounded_command;
#[path = "../src/framing.rs"]
#[allow(dead_code)]
mod framing;
#[path = "../src/global_android.rs"]
#[allow(dead_code)]
mod global_android;
#[path = "../src/global_session.rs"]
#[allow(dead_code)]
mod global_session;
#[path = "../src/process_identity.rs"]
#[allow(dead_code)] // this standalone probe uses only part of the product module
mod process_identity;
#[path = "../src/session_policy.rs"]
mod session_policy;
#[path = "../src/session_storage.rs"]
mod session_storage;

use anyhow::{Result, bail, ensure};
use global_android::{AndroidBackend, boot_id};
use global_session::{Backend, Coordinator, Lease, recover};
use process_identity::ProcessIdentity;
use session_policy::SessionSpec;
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::{
        fd::{FromRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

struct OwnedChild(Child);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn child(mode: &str, id: &str) -> Result<OwnedChild> {
    let mut child = OwnedChild(
        Command::new(std::env::current_exe()?)
            .args([mode, id])
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let mut ready = String::new();
    BufReader::new(child.0.stdout.take().unwrap()).read_line(&mut ready)?;
    ensure!(ready.trim() == "READY", "child did not initialize");
    Ok(child)
}
fn hold() -> Result<()> {
    println!("READY");
    std::io::stdout().flush()?;
    std::thread::sleep(Duration::from_secs(45));
    Ok(())
}
struct Fixture {
    dir: PathBuf,
    keys: [String; 3],
}
impl Fixture {
    fn new(id: &str) -> Result<Self> {
        ensure!(
            !id.is_empty() && id.len() <= 20 && id.bytes().all(|v| v.is_ascii_digit()),
            "invalid probe ID"
        );
        let prefix = format!("debug.device_faker_ext.probe.{id}");
        Ok(Self {
            dir: PathBuf::from(format!("/data/local/tmp/device-faker-ext-session-{id}")),
            keys: [
                format!("{prefix}.existing"),
                format!("{prefix}.empty"),
                format!("{prefix}.created"),
            ],
        })
    }
    fn spec(&self, value: &str) -> SessionSpec {
        SessionSpec::new(
            [
                (self.keys[0].clone(), value.into()),
                (self.keys[2].clone(), "created".into()),
            ]
            .into(),
            vec![self.keys[1].clone()],
            None,
        )
    }
    fn lease(&self, process: ProcessIdentity, package: &str, value: &str) -> Lease {
        Lease {
            process,
            package: package.into(),
            spec: self.spec(value),
        }
    }
    fn baseline(&self, backend: &mut AndroidBackend) -> Result<()> {
        ensure!(
            backend.property(&self.keys[0])?.as_deref() == Some("real"),
            "existing baseline mismatch"
        );
        ensure!(
            backend.property(&self.keys[1])?.as_deref() == Some(""),
            "empty baseline mismatch"
        );
        ensure!(
            backend.property(&self.keys[2])?.is_none(),
            "absence baseline mismatch"
        );
        ensure!(backend.load()?.is_none(), "journal not cleared");
        Ok(())
    }
    fn cleanup(&self) -> Result<()> {
        if !self.dir.join("owned-fixture").is_file() {
            return Ok(());
        }
        let mut backend = AndroidBackend::open(&self.dir)?;
        if let Some(journal) = backend.load()? {
            ensure!(
                journal.properties.keys().all(|key| self.keys.contains(key))
                    && journal.spec.density.is_none(),
                "unexpected probe journal"
            );
            ensure!(!journal.owner.alive()?, "probe child still owns journal");
            recover(&mut backend, &journal, &boot_id()?)?;
        }
        for key in &self.keys {
            if backend.property(key)?.is_some() {
                backend.set_property(key, None)?;
            }
        }
        println!("CLEANUP_OK synthetic properties absent; density untouched");
        Ok(())
    }
}

fn tick(state: &mut Coordinator, backend: &mut AndroidBackend, top: &[&str]) -> Result<()> {
    state.reconcile(
        backend,
        ProcessIdentity::current()?,
        &boot_id()?,
        &top.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        true,
    )
}
fn session_checks(fixture: &Fixture, id: &str) -> Result<()> {
    let density = global_android::query_density()?;
    let mut backend = AndroidBackend::open(&fixture.dir)?;
    ensure!(backend.load()?.is_none(), "preexisting journal");
    for key in &fixture.keys {
        ensure!(
            backend.property(key)?.is_none(),
            "preexisting probe property"
        );
    }
    std::fs::write(fixture.dir.join("owned-fixture"), b"synthetic-v1")?;
    backend.set_property(&fixture.keys[0], Some("real"))?;
    backend.set_property(&fixture.keys[1], Some(""))?;
    let a = ProcessIdentity::current()?;
    let mut b = child("--hold", id)?;
    let b_id =
        ProcessIdentity::read(b.0.id())?.ok_or_else(|| anyhow::anyhow!("missing test child"))?;
    let mut state = Coordinator::default();
    state.register(fixture.lease(a, "probe.a@0", "A"))?;
    tick(&mut state, &mut backend, &["probe.a@0"])?;
    ensure!(
        backend.property(&fixture.keys[0])?.as_deref() == Some("A"),
        "A activation"
    );
    let independent = bounded_command::output(
        Command::new("/system/bin/getprop").arg(&fixture.keys[0]),
        Duration::from_secs(2),
    )?;
    ensure!(
        independent.trim() == "A",
        "independent property reader disagreed"
    );
    state.register(fixture.lease(b_id, "probe.b@0", "B"))?;
    tick(&mut state, &mut backend, &["probe.a@0"])?;
    ensure!(
        backend.property(&fixture.keys[0])?.as_deref() == Some("A"),
        "background B stole A"
    );
    tick(&mut state, &mut backend, &["probe.b@0"])?;
    ensure!(
        backend.property(&fixture.keys[0])?.as_deref() == Some("B"),
        "B activation"
    );
    ensure!(
        backend.load()?.unwrap().properties[&fixture.keys[0]].as_deref() == Some("real"),
        "fake became baseline"
    );
    tick(&mut state, &mut backend, &["probe.a@0", "probe.b@0"])?;
    ensure!(state.conflicts, "conflict missing");
    fixture.baseline(&mut backend)?;
    tick(&mut state, &mut backend, &["probe.b@0"])?;
    b.0.kill()?;
    b.0.wait()?;
    tick(&mut state, &mut backend, &["probe.b@0"])?;
    fixture.baseline(&mut backend)?;
    println!("PASS foreground arbitration, partial identity views, client death");
    tick(&mut state, &mut backend, &["probe.a@0"])?;
    backend.set_property(&fixture.keys[0], Some("external"))?;
    tick(&mut state, &mut backend, &["unconfigured@0"])?;
    ensure!(
        backend.property(&fixture.keys[0])?.as_deref() == Some("external"),
        "later writer overwritten"
    );
    backend.set_property(&fixture.keys[0], Some("real"))?;
    fixture.baseline(&mut backend)?;
    drop(backend);
    let mut owner = child("--crash-owner", id)?;
    let mut backend = AndroidBackend::open(&fixture.dir)?;
    let journal = backend
        .load()?
        .ok_or_else(|| anyhow::anyhow!("missing durable journal"))?;
    ensure!(
        journal.owner.pid == owner.0.id() && journal.owner.alive()?,
        "owner identity"
    );
    let mut replacement = Coordinator::default();
    ensure!(
        tick(&mut replacement, &mut backend, &[]).is_err(),
        "live owner was replaced"
    );
    ensure!(
        backend.property(&fixture.keys[0])?.as_deref() == Some("crashed"),
        "live owner's view lost"
    );
    owner.0.kill()?;
    owner.0.wait()?;
    ensure!(!journal.owner.alive()?, "dead owner still live");
    tick(&mut replacement, &mut backend, &[])?;
    fixture.baseline(&mut backend)?;
    ensure!(
        global_android::query_density()? == density,
        "unmanaged density changed"
    );
    println!(
        "PASS durable recovery after SIGKILL, live-owner exclusion, later-writer preservation"
    );
    Ok(())
}
fn drop_identity() -> Result<()> {
    unsafe {
        ensure!(libc::setgroups(0, std::ptr::null()) == 0, "setgroups");
        ensure!(libc::setgid(65534) == 0, "setgid");
        ensure!(libc::setuid(65534) == 0, "setuid");
    }
    Ok(())
}
fn auth_sender(mode: &str) -> Result<()> {
    let mut stream = unsafe { UnixStream::from_raw_fd(0) };
    if mode == "--auth-drop" {
        drop_identity()?;
    }
    if mode == "--auth-midframe" {
        let mut ready = [0];
        stream.read_exact(&mut ready)?;
        ensure!(ready == [0xd1], "handshake");
        stream.write_all(&16u32.to_le_bytes())?;
        drop_identity()?;
        let _ = stream.write_all(&[7; 16]);
    } else {
        let _ = authenticated_frame::send(&mut stream, &vec![7; 256 * 1024]);
    }
    Ok(())
}
fn auth_checks() -> Result<()> {
    for mode in ["--auth-root", "--auth-drop", "--auth-midframe"] {
        let (mut receiver, sender) = UnixStream::pair()?;
        receiver.set_read_timeout(Some(Duration::from_secs(5)))?;
        receiver.set_write_timeout(Some(Duration::from_secs(5)))?;
        let mut child = OwnedChild(
            Command::new(std::env::current_exe()?)
                .arg(mode)
                .stdin(Stdio::from(OwnedFd::from(sender)))
                .spawn()?,
        );
        let result = authenticated_frame::receive(&mut receiver);
        if mode == "--auth-root" {
            let (peer, bytes) = result?;
            ensure!(
                peer.pid == child.0.id() && bytes == vec![7; 256 * 1024],
                "authenticated payload mismatch"
            );
        } else {
            ensure!(result.is_err(), "lower-privilege frame accepted");
        }
        drop(receiver);
        ensure!(child.0.wait()?.success(), "auth child failed");
        println!("PASS {mode}");
    }
    Ok(())
}
fn run() -> Result<()> {
    ensure!(unsafe { libc::getuid() } == 0, "requires root");
    let args: Vec<_> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("");
    if mode.starts_with("--auth-") {
        return auth_sender(mode);
    }
    let id = args
        .get(2)
        .ok_or_else(|| anyhow::anyhow!("missing numeric run ID"))?;
    let fixture = Fixture::new(id)?;
    match mode {
        "--hold" => hold(),
        "--cleanup" => fixture.cleanup(),
        "--crash-owner" => {
            let mut backend = AndroidBackend::open(Path::new(&fixture.dir))?;
            let mut state = Coordinator::default();
            state.register(fixture.lease(
                ProcessIdentity::current()?,
                "probe.crash@0",
                "crashed",
            ))?;
            tick(&mut state, &mut backend, &["probe.crash@0"])?;
            drop(backend);
            hold()
        }
        "--run" => {
            let result = session_checks(&fixture, id).and_then(|_| auth_checks());
            // Cleanup happens in a separate invocation: a live journal owner is
            // deliberately never force-reaped by this test's cleanup command.
            result?;
            println!("SESSION_PROBE_OK");
            Ok(())
        }
        _ => bail!("usage: session_probe --run|--cleanup ID"),
    }
}
fn main() {
    if let Err(error) = run() {
        eprintln!("SESSION_PROBE_FAILED: {error:#}");
        std::process::exit(1);
    }
}
