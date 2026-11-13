//! Exercises the production identity client against a standalone Android helper.
#[path = "../src/identity.rs"]
#[allow(dead_code)]
mod identity;
use anyhow::{Result, ensure};
use std::{
    io::{Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};

struct Helper(Child);
impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn helper(dex: &Path, module: &Path, socket: &Path) -> Result<Helper> {
    Ok(Helper(
        Command::new("/system/bin/app_process")
            .env("CLASSPATH", dex)
            .arg("/system/bin")
            .arg("io.github.liligit1815.devicefaker.identity.IdentityService")
            .arg("--serve")
            .arg(module)
            .arg(socket)
            .spawn()?,
    ))
}
fn wait_ready(helper: &mut Helper, socket: &Path, package: &str) -> Result<()> {
    for _ in 0..100 {
        ensure!(
            helper.0.try_wait()?.is_none(),
            "helper exited during startup"
        );
        if socket.exists() && identity::lookup(socket, package, 0).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    anyhow::bail!("helper startup timed out")
}
fn wait_exit(helper: &mut Helper) -> Result<std::process::ExitStatus> {
    for _ in 0..100 {
        if let Some(status) = helper.0.try_wait()? {
            return Ok(status);
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    anyhow::bail!("helper shutdown timed out")
}
struct TestDirectory(PathBuf);
impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn suite(args: &[String]) -> Result<()> {
    let dex = Path::new(&args[2]);
    let package = &args[3];
    let directory = PathBuf::from(format!(
        "/data/local/tmp/df-identity-suite-{}",
        std::process::id()
    ));
    std::fs::create_dir(&directory)?;
    let directory = TestDirectory(directory);
    std::fs::set_permissions(&directory.0, std::fs::Permissions::from_mode(0o711))?;
    let module = directory.0.join("module");
    std::fs::create_dir(&module)?;
    std::fs::write(module.join("module.prop"), "id=standalone_identity_test\n")?;
    let socket = directory.0.join("socket/service.sock");
    let mut service = helper(dex, &module, &socket)?;
    wait_ready(&mut service, &socket, package)?;
    let maps =
        std::fs::read_to_string(format!("/proc/{}/maps", service.0.id()))?.to_ascii_lowercase();
    ensure!(
        !maps.contains("lsposed") && !maps.contains("lspd"),
        "unexpected LSPosed helper injection"
    );
    let status = Command::new(std::env::current_exe()?)
        .arg("--run")
        .arg(&socket)
        .args(&args[3..6])
        .status()?;
    ensure!(status.success(), "identity client checks failed");
    let mut duplicate = helper(dex, &module, &socket)?;
    ensure!(
        !wait_exit(&mut duplicate)?.success(),
        "duplicate server accepted"
    );
    ensure!(
        identity::lookup(&socket, package, 0).is_ok(),
        "duplicate server damaged active socket"
    );
    std::fs::write(module.join("disable"), "")?;
    ensure!(
        wait_exit(&mut service)?.success(),
        "disable did not stop helper cleanly"
    );
    ensure!(!socket.exists(), "disabled helper left its socket");
    std::fs::remove_file(module.join("disable"))?;
    let mut restarted = helper(dex, &module, &socket)?;
    wait_ready(&mut restarted, &socket, package)?;
    // Simulate an abrupt guardian death: the helper must exit when reparented.
    restarted.0.kill()?;
    restarted.0.wait()?;
    let mut owner = Helper(
        Command::new(std::env::current_exe()?)
            .arg("--owner-service")
            .arg(dex)
            .arg(&module)
            .arg(&socket)
            .spawn()?,
    );
    let pid_path = module.join("test-helper.pid");
    for _ in 0..100 {
        if pid_path.exists() && identity::lookup(&socket, package, 0).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    ensure!(
        pid_path.exists() && identity::lookup(&socket, package, 0).is_ok(),
        "owned helper did not start"
    );
    owner.0.kill()?;
    owner.0.wait()?;
    for _ in 0..100 {
        if !socket.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    ensure!(
        !socket.exists(),
        "orphaned helper did not clean up its socket"
    );
    let mut removed = helper(dex, &module, &socket)?;
    wait_ready(&mut removed, &socket, package)?;
    std::fs::write(module.join("remove"), "")?;
    ensure!(
        wait_exit(&mut removed)?.success() && !socket.exists(),
        "remove did not stop helper"
    );
    println!(
        "IDENTITY_SUITE_OK duplicate_rejected=1 disable=1 crash_restart=1 owner_death=1 remove=1 lsposed_loaded=0"
    );
    Ok(())
}

fn raw(socket: &Path, bytes: &[u8], declared: u32) -> Result<Vec<u8>> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.write_all(&declared.to_be_bytes())?;
    stream.write_all(bytes)?;
    stream.shutdown(std::net::Shutdown::Write)?;
    let mut reply = Vec::new();
    match stream.read_to_end(&mut reply) {
        Ok(_) => (),
        Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => (),
        Err(error) => return Err(error.into()),
    }
    Ok(reply)
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("");
    if mode == "--suite" {
        ensure!(args.len() == 6, "invalid suite arguments");
        return suite(&args);
    }
    if mode == "--owner-service" {
        ensure!(args.len() == 5, "invalid owner arguments");
        let mut service = helper(
            Path::new(&args[2]),
            Path::new(&args[3]),
            Path::new(&args[4]),
        )?;
        std::fs::write(
            Path::new(&args[3]).join("test-helper.pid"),
            service.0.id().to_string(),
        )?;
        let status = service.0.wait()?;
        ensure!(status.success(), "owned helper failed");
        return Ok(());
    }
    let socket = Path::new(
        args.get(2)
            .ok_or_else(|| anyhow::anyhow!("missing test socket"))?,
    );
    if mode == "--untrusted-server" {
        let listener = UnixListener::bind(socket)?;
        println!("untrusted_ready");
        let (mut stream, _) = listener.accept()?;
        let mut byte = [0];
        let _ = stream.read(&mut byte);
        return Ok(());
    }
    if mode == "--nonroot-client" {
        let package = args
            .get(3)
            .ok_or_else(|| anyhow::anyhow!("missing package"))?;
        let request = serde_json::to_vec(
            &serde_json::json!({"version":1, "request_id":"a".repeat(32), "package":package, "user":0}),
        )?;
        let reply = raw(socket, &request, request.len() as u32);
        match reply {
            Ok(bytes) => ensure!(bytes.is_empty(), "non-root query was answered"),
            Err(error)
                if error.downcast_ref::<std::io::Error>().is_some_and(|error| {
                    matches!(
                        error.kind(),
                        std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset
                    )
                }) => {}
            Err(error) => return Err(error),
        }
        return Ok(());
    }
    let package = args
        .get(3)
        .ok_or_else(|| anyhow::anyhow!("missing package"))?;
    let expected: u32 = args
        .get(4)
        .ok_or_else(|| anyhow::anyhow!("missing UID"))?
        .parse()?;
    let pinned = args
        .get(5)
        .ok_or_else(|| anyhow::anyhow!("missing signer"))?;
    ensure!(unsafe { libc::geteuid() } == 0, "run the test as root");
    let start = Instant::now();
    let record = identity::lookup(socket, package, 0)?;
    let binding = identity::Binding {
        uid: expected,
        signers: vec![pinned.clone()],
    };
    ensure!(
        binding.permits(package, 0, expected, &record),
        "installation did not match independently verified APK"
    );
    ensure!(!binding.permits(package, 0, expected + 1, &record));
    ensure!(!binding.permits(package, 999, 99900000 + expected, &record));
    ensure!(
        !identity::Binding {
            uid: expected,
            signers: vec!["0".repeat(64)]
        }
        .permits(package, 0, expected, &record)
    );
    ensure!(identity::lookup(socket, package, 999).is_err());
    let mut checks = 5;
    let request =
        serde_json::json!({"version":1, "request_id":"a".repeat(32), "package":package, "user":0});
    for bytes in [Vec::new(), b"{}".to_vec(), vec![255], b"[1]".to_vec()] {
        ensure!(
            raw(socket, &bytes, bytes.len() as u32)?.is_empty(),
            "malformed request was answered"
        );
        checks += 1;
    }
    for (key, value) in [
        ("version", serde_json::json!(2)),
        ("request_id", serde_json::json!("bad")),
        ("user", serde_json::json!("0")),
        ("extra", serde_json::json!(1)),
    ] {
        let mut invalid = request.clone();
        invalid[key] = value;
        let bytes = serde_json::to_vec(&invalid)?;
        ensure!(raw(socket, &bytes, bytes.len() as u32)?.is_empty());
        checks += 1;
    }
    ensure!(raw(socket, &[], 16385)?.is_empty());
    checks += 1;
    ensure!(raw(socket, b"{", 4)?.is_empty());
    checks += 1;
    let mut tasks = Vec::new();
    for _ in 0..4 {
        let (socket, package, binding) = (socket.to_owned(), package.clone(), binding.clone());
        tasks.push(std::thread::spawn(move || -> Result<()> {
            for _ in 0..25 {
                let observed = identity::lookup(&socket, &package, 0)?;
                ensure!(binding.permits(&package, 0, expected, &observed));
            }
            Ok(())
        }));
    }
    for task in tasks {
        task.join().unwrap()?;
        checks += 25;
    }
    // Root-owned test directory only: temporarily allow a non-root peer to reach
    // the socket so this tests credentials, rather than filesystem permissions.
    let parent = socket.parent().unwrap();
    std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o711))?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o666))?;
    let child = Command::new(std::env::current_exe()?)
        .arg("--nonroot-client")
        .arg(socket)
        .arg(package)
        .uid(2000)
        .gid(2000)
        .status();
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
    std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
    ensure!(child?.success(), "non-root client rejection failed");
    checks += 1;
    // An untrusted listener must be rejected before any request is transmitted.
    let untrusted = format!(
        "/data/local/tmp/df-identity-untrusted-{}.sock",
        std::process::id()
    );
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--untrusted-server")
        .arg(&untrusted)
        .uid(2000)
        .gid(2000)
        .spawn()?;
    for _ in 0..100 {
        if Path::new(&untrusted).exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let listening = Path::new(&untrusted).exists();
    let result = identity::lookup(Path::new(&untrusted), package, 0);
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(&untrusted);
    ensure!(listening, "non-root listener did not start");
    ensure!(
        result
            .as_ref()
            .err()
            .and_then(|error| error.downcast_ref::<std::io::Error>())
            .is_some_and(|error| error.kind() == std::io::ErrorKind::PermissionDenied),
        "non-root server was not rejected by credentials"
    );
    checks += 1;
    println!(
        "identity_probe checks={checks} concurrent_queries=100 elapsed_ms={}",
        start.elapsed().as_millis()
    );
    Ok(())
}
