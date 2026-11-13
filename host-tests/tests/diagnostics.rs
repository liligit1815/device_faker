use device_faker_host_tests::{
    diagnostic_report::{self, Report},
    diagnostics::{configured_targets, parse_registration},
    process_identity::ProcessIdentity,
};
#[test]
fn summary_targets_deduplicate_main_user_and_keep_clones_distinct() {
    let config = device_faker_host_tests::config::Config::from_toml(
        r#"
        [[apps]]
        package = "test.app"
        [[apps]]
        package = "test.app@0"
        [templates.one]
        packages = ["test.app@0", "test.app@10"]
        [templates.unused]
        packages = []
    "#,
    )
    .unwrap();
    assert_eq!(
        configured_targets(&config)
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        ["test.app@0", "test.app@10"]
    );
    assert_eq!(config.templates.len(), 2);
}
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
};
#[test]
fn registration_partial_failure_is_not_reported_as_complete() {
    let summary = parse_registration(
        "hooks=42; failures=2; pending=[imei, sim_slots]; google_location=waiting_for_sdk",
    )
    .unwrap();
    let value = serde_json::to_value(summary).unwrap();
    assert_eq!(value["failures"], 2);
    assert_eq!(value["pending"], 2);
    assert_eq!(value["google"], "waiting");
    assert!(
        parse_registration(
            "hooks=4; failures=0; pending=[123456789]; google_location=not_requested"
        )
        .is_none()
    );
    assert!(parse_registration("garbage").is_none());
}
#[test]
fn diagnostics_reject_other_boot_process_revision_and_links() {
    let dir = std::env::temp_dir().join(format!("df-report-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let process = ProcessIdentity::current().unwrap();
    let boot = "11111111-1111-4111-8111-111111111111";
    let revision = "22222222-2222-4222-8222-222222222222";
    let report = Report {
        version: 1,
        boot: boot.into(),
        process,
        revision: revision.into(),
        preparation_ok: true,
        runtime_requested: true,
        install_ok: true,
        property_failures: 0,
        global_requested: false,
        registration: "hooks=12; failures=0; pending=[]; google_location=not_requested".into(),
    };
    diagnostic_report::write(&dir, &report).unwrap();
    let uid = unsafe { libc::getuid() };
    assert!(diagnostic_report::read(&dir, uid, process, boot, revision).is_ok());
    assert!(diagnostic_report::read(&dir, uid, process, revision, revision).is_err());
    assert!(diagnostic_report::read(&dir, uid, process, boot, boot).is_err());
    assert!(
        diagnostic_report::read(
            &dir,
            uid,
            ProcessIdentity {
                start_ticks: process.start_ticks + 1,
                ..process
            },
            boot,
            revision
        )
        .is_err()
    );
    let file = dir.join(format!(".device_faker_status_{}.json", process.pid % 256));
    fs::remove_file(&file).unwrap();
    let outside = dir.join("outside");
    fs::write(&outside, "not a report").unwrap();
    symlink(&outside, &file).unwrap();
    assert!(diagnostic_report::read(&dir, uid, process, boot, revision).is_err());
    assert!(diagnostic_report::write(&dir, &report).is_err());
    assert_eq!(fs::read_to_string(outside).unwrap(), "not a report");
    fs::remove_dir_all(dir).unwrap();
}
