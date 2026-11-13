use device_faker_host_tests::{
    authenticated_frame, bounded_command,
    global_session::Journal,
    process_identity::ProcessIdentity,
    session_policy::{DensityBackup, SessionSpec},
    session_storage::SessionStorage,
};
use std::{
    fs,
    os::{
        fd::OwnedFd,
        unix::{
            fs::{PermissionsExt, symlink},
            net::UnixStream,
        },
    },
    process::{Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

// A concurrent spawn can briefly inherit another test's flock FD before exec
// closes CLOEXEC descriptors. Keep fork/exec fixtures separate from the test
// that asserts immediate reacquisition after dropping its last local handle.
static PROCESS_BOUNDARY: Mutex<()> = Mutex::new(());

#[test]
fn credentials_identify_current_child_and_reject_privilege_drop_on_root_created_socket() {
    let _boundary = PROCESS_BOUNDARY.lock().unwrap();
    assert_eq!(
        unsafe { libc::getuid() },
        0,
        "run the security integration test as root in the test environment"
    );
    for mode in ["root", "drop", "midframe"] {
        let (mut server, client) = UnixStream::pair().unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let fd: OwnedFd = client.into();
        let mut child = Command::new(env!("CARGO_BIN_EXE_auth_sender"))
            .arg(mode)
            .stdin(Stdio::from(fd))
            .spawn()
            .unwrap();
        let result = authenticated_frame::receive(&mut server);
        if mode == "root" {
            let (peer, bytes) = result.unwrap();
            assert_eq!(peer.pid, child.id());
            assert_eq!(peer.uid, 0);
            assert_eq!(bytes, vec![7; 256 * 1024]);
        } else {
            assert_eq!(
                result.unwrap_err().kind(),
                std::io::ErrorKind::PermissionDenied
            );
        }
        drop(server);
        assert!(child.wait().unwrap().success());
    }
}

#[test]
fn journal_is_exclusive_private_atomic_and_refuses_corruption_and_symlinks() {
    let _boundary = PROCESS_BOUNDARY.lock().unwrap();
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "device-faker-session-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let storage = SessionStorage::lock(&dir).unwrap();
    assert!(SessionStorage::lock(&dir).is_err());
    let journal = Journal {
        schema: 1,
        boot_id: "boot".into(),
        owner: ProcessIdentity::current().unwrap(),
        spec: SessionSpec::new([("ro.test".into(), "fake".into())].into(), vec![], None),
        properties: [("ro.test".into(), None)].into(),
        density: DensityBackup::Unmanaged,
    };
    storage.save(&journal).unwrap();
    assert_eq!(storage.load().unwrap(), Some(journal));
    assert_eq!(
        fs::metadata(dir.join("session.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    fs::write(dir.join("session.json"), "{").unwrap();
    assert!(storage.load().is_err());
    storage.clear().unwrap();
    assert!(storage.load().unwrap().is_none());
    fs::write(dir.join("untouched"), "sentinel").unwrap();
    symlink(dir.join("untouched"), dir.join("session.json")).unwrap();
    assert!(storage.load().is_err());
    assert_eq!(
        fs::read_to_string(dir.join("untouched")).unwrap(),
        "sentinel"
    );
    drop(storage);
    let second = SessionStorage::lock(&dir).unwrap();
    drop(second);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn commands_have_bounded_time_output_and_exit_status() {
    let _boundary = PROCESS_BOUNDARY.lock().unwrap();
    assert_eq!(
        bounded_command::output(
            Command::new("sh").args(["-c", "printf 'ok'"]),
            Duration::from_secs(1)
        )
        .unwrap(),
        "ok"
    );
    assert!(
        bounded_command::output(
            Command::new("sh").args(["-c", "exit 4"]),
            Duration::from_secs(1)
        )
        .is_err()
    );
    let started = std::time::Instant::now();
    assert!(
        bounded_command::output(
            Command::new("sh").args(["-c", "sleep 20"]),
            Duration::from_millis(100)
        )
        .is_err()
    );
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(
        bounded_command::output(
            Command::new("sh").args(["-c", "yes text"]),
            Duration::from_secs(1)
        )
        .is_err()
    );
}
