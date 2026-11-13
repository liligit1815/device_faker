use device_faker_host_tests::config::Config;
use device_faker_host_tests::identity_supervisor::watch_lock;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};

#[test]
fn guardian_lock_is_exclusive_and_rejects_links_or_public_permissions() {
    assert_eq!(
        unsafe { libc::getuid() },
        0,
        "run as root in the test environment"
    );
    let dir = std::env::temp_dir().join(format!("df-identity-watch-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join(".guardian.lock");
    let lock = watch_lock(&dir).unwrap().unwrap();
    assert!(watch_lock(&dir).unwrap().is_none());
    drop(lock);
    drop(watch_lock(&dir).unwrap().unwrap());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
    assert!(watch_lock(&dir).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let linked = dir.join("linked");
    fs::hard_link(&path, &linked).unwrap();
    assert!(watch_lock(&dir).is_err());
    fs::remove_file(&path).unwrap();
    symlink(&linked, &path).unwrap();
    assert!(watch_lock(&dir).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn configuration_binding_validation() {
    assert!(Config::from_toml("[[apps]]\npackage='io.test.app'").is_ok());
    let valid = format!(
        "revision='01234567-89ab-4cde-8f01-23456789abcd'\n[bindings.'io.test.app@0']\nuid=10042\nsigners=['{}']",
        "a".repeat(64)
    );
    assert!(Config::from_toml(&valid).is_ok());
    for bad in [
        valid.replace("@0", "@01"),
        valid.replace("@0", "@1"),
        valid.replace("@0", ""),
        valid.replace("uid=10042", "uid=99000"),
        valid.replace("01234567-89ab-4cde-8f01-23456789abcd", ""),
        valid.replace("signers=", "extra=1\nsigners="),
    ] {
        assert!(Config::from_toml(&bad).is_err());
    }
}
