use device_faker_host_tests::{
    config::{Config, NumberSetting},
    process_identity::ProcessIdentity,
    profile_broker,
    profile_snapshot::{InactiveReason, Snapshot, Target},
    profile_storage::Store,
};
use std::{
    fs,
    os::{
        fd::AsRawFd,
        unix::fs::{PermissionsExt, symlink},
    },
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
const BOOT: &str = "11111111-1111-4111-8111-111111111111";
const NEXT_BOOT: &str = "22222222-2222-4222-8222-222222222222";
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        assert_eq!(unsafe { libc::geteuid() }, 0);
        let path = std::env::temp_dir().join(format!(
            "df-snapshots-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        Self(path)
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn target(user: u32) -> Target {
    Target {
        package: "io.test.app".into(),
        user,
        uid: user * 100000 + 10042,
    }
}
fn process(pid: u32) -> ProcessIdentity {
    ProcessIdentity {
        pid,
        start_ticks: pid as u64 * 10,
    }
}
fn selected(target: &Target, label: &str) -> Snapshot {
    let text = format!(
        "revision='{BOOT}'\n[bindings.'{}']\nuid={}\nsigners=['{}']\n[[apps]]\npackage='{}'\nmodel='{label}'\nsdk_int='__DELETE__'\n[apps.runtime]\nimei='001234567890123'\ngsf_id='18446744073709551615'\nlatitude=0.0\nlongitude=0.0\n[apps.runtime.sim_slots.1]\nimei='002234567890123'\nsim_operator_name='{label}'\n[[apps]]\npackage='io.other.app'\nmodel='OTHER_APP_PRIVATE_VALUE'",
        target.key(),
        target.uid,
        "a".repeat(64),
        target.key()
    );
    Snapshot::select(&Config::from_toml(&text).unwrap(), target)
}
fn acquire(store: &Store, target: &Target, pid: u32, live: &[u32], label: &str) -> Snapshot {
    store
        .acquire(
            target,
            process(pid),
            |p| Ok(live.contains(&p.pid) && p == process(p.pid)),
            |_| Ok(Vec::new()),
            || Ok(selected(target, label)),
            |_| Ok(()),
        )
        .unwrap()
}
fn label(snapshot: &Snapshot) -> Option<&str> {
    if let Some(profile) = &snapshot.merged {
        assert_eq!(
            profile.runtime.sim_slots["1"].sim_operator_name,
            profile.model
        );
    }
    snapshot.merged.as_ref().and_then(|m| m.model.as_deref())
}

#[test]
fn selected_snapshot_roundtrip_preserves_numeric_markers_and_excludes_other_apps() {
    let snapshot = selected(&target(0), "A");
    snapshot.validate(&target(0)).unwrap();
    let bytes = serde_json::to_vec(&snapshot).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("OTHER_APP_PRIVATE_VALUE"));
    let copy: Snapshot = serde_json::from_slice(&bytes).unwrap();
    copy.validate(&target(0)).unwrap();
    let profile = copy.merged.unwrap();
    assert_eq!(profile.sdk_int, Some(NumberSetting::Delete));
    assert_eq!(
        profile.runtime.gsf_id.as_deref(),
        Some("18446744073709551615")
    );
    assert_eq!(profile.runtime.imei.as_deref(), Some("001234567890123"));
    assert_eq!(
        profile.runtime.sim_slots["1"].imei.as_deref(),
        Some("002234567890123")
    );
    assert_eq!(profile.runtime.latitude, Some(0.0));
    let source = selected(&target(0), "A").merged.unwrap();
    assert_eq!(
        Config::build_merged_property_map_with_explicit(&source),
        Config::build_merged_property_map_with_explicit(&profile)
    );
}

#[test]
fn main_and_workers_keep_one_view_across_updates_restart_and_main_exit() {
    let dir = TestDir::new();
    let store = Store::open(&dir.0, BOOT).unwrap();
    let t = target(0);
    assert_eq!(label(&acquire(&store, &t, 10, &[10], "A")), Some("A"));
    let restarted = Store::open(&dir.0, BOOT).unwrap();
    assert_eq!(
        label(&acquire(&restarted, &t, 11, &[10, 11], "B")),
        Some("A")
    );
    assert_eq!(
        label(&acquire(&restarted, &t, 12, &[11, 12], "C")),
        Some("A")
    );
    assert_eq!(label(&acquire(&restarted, &t, 13, &[13], "D")), Some("D"));
    let reused = ProcessIdentity {
        pid: 13,
        start_ticks: 99999,
    };
    let result = store
        .acquire(
            &t,
            reused,
            |p| Ok(p == reused),
            |_| Ok(Vec::new()),
            || Ok(selected(&t, "E")),
            |_| Ok(()),
        )
        .unwrap();
    assert_eq!(label(&result), Some("E"));
}

#[test]
fn an_original_view_is_pinned_before_enabling_or_rebinding() {
    let dir = TestDir::new();
    let store = Store::open(&dir.0, BOOT).unwrap();
    let t = target(0);
    let initial = store
        .acquire(
            &t,
            process(10),
            |_| Ok(true),
            |_| Ok(Vec::new()),
            || Ok(Snapshot::inactive(t.clone(), InactiveReason::NotSelected)),
            |_| Ok(()),
        )
        .unwrap();
    assert!(initial.merged.is_none());
    assert!(
        acquire(&store, &t, 11, &[10, 11], "newly-enabled")
            .merged
            .is_none()
    );
    assert_eq!(
        label(&acquire(&store, &t, 12, &[12], "after-cold-start")),
        Some("after-cold-start")
    );
}

#[test]
fn every_active_join_rechecks_authorization_without_advancing_the_snapshot() {
    let dir = TestDir::new();
    let store = Store::open(&dir.0, BOOT).unwrap();
    let t = target(0);
    acquire(&store, &t, 10, &[10], "A");
    assert!(
        store
            .acquire(
                &t,
                process(11),
                |_| Ok(true),
                |_| Ok(Vec::new()),
                || panic!("cached profile must not be replaced"),
                |_| anyhow::bail!("signer changed")
            )
            .is_err()
    );
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.0.join(BOOT).join("10042.json")).unwrap()).unwrap();
    assert_eq!(record["processes"].as_array().unwrap().len(), 1);
    assert_eq!(label(&acquire(&store, &t, 12, &[10, 12], "B")), Some("A"));
    let rejected = store
        .acquire(
            &t,
            process(20),
            |p| Ok(p.pid == 20),
            |_| Ok(Vec::new()),
            || Ok(selected(&t, "C")),
            |_| anyhow::bail!("service unavailable"),
        )
        .unwrap();
    assert_eq!(rejected.inactive, Some(InactiveReason::IdentityUnavailable));
    assert!(acquire(&store, &t, 21, &[20, 21], "D").merged.is_none());
}

#[test]
fn users_packages_and_boots_do_not_inherit_each_others_profiles() {
    let dir = TestDir::new();
    let store = Store::open(&dir.0, BOOT).unwrap();
    let t = target(0);
    acquire(&store, &t, 10, &[10], "user0");
    assert_eq!(
        label(&acquire(&store, &target(999), 11, &[10, 11], "user999")),
        Some("user999")
    );
    let mut collision = t.clone();
    collision.package = "io.other.app".into();
    assert!(
        store
            .acquire(
                &collision,
                process(12),
                |_| Ok(true),
                |_| Ok(Vec::new()),
                || Ok(selected(&collision, "bad")),
                |_| Ok(())
            )
            .is_err()
    );
    let next = Store::open(&dir.0, NEXT_BOOT).unwrap();
    assert_eq!(
        label(&acquire(&next, &t, 13, &[13], "new-boot")),
        Some("new-boot")
    );
    next.reap(|p| Ok(p.pid == 13), |_| Ok(Vec::new())).unwrap();
    assert!(!dir.0.join(BOOT).exists());
}

#[test]
fn corrupt_or_linked_records_never_fall_back_to_a_new_generation() {
    for kind in ["corrupt", "oversized", "symlink", "hardlink", "public"] {
        let dir = TestDir::new();
        let store = Store::open(&dir.0, BOOT).unwrap();
        let t = target(0);
        acquire(&store, &t, 10, &[10], "A");
        let path = dir.0.join(BOOT).join("10042.json");
        match kind {
            "corrupt" => fs::write(&path, b"{").unwrap(),
            "oversized" => fs::write(&path, vec![b' '; 512 * 1024 + 1]).unwrap(),
            "symlink" => {
                let saved = dir.0.join("saved");
                fs::rename(&path, &saved).unwrap();
                symlink(saved, &path).unwrap();
            }
            "hardlink" => fs::hard_link(&path, dir.0.join("linked")).unwrap(),
            "public" => fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap(),
            _ => unreachable!(),
        }
        assert!(
            store
                .acquire(
                    &t,
                    process(11),
                    |_| Ok(true),
                    |_| Ok(Vec::new()),
                    || panic!("must fail closed"),
                    |_| Ok(())
                )
                .is_err(),
            "{kind}"
        );
        assert_eq!(
            label(&acquire(&store, &target(1), 12, &[12], "independent")),
            Some("independent")
        );
    }
}

#[test]
fn blocked_uid_has_a_deadline_and_does_not_block_another_uid() {
    let dir = TestDir::new();
    let store = Store::open(&dir.0, BOOT).unwrap();
    let t = target(0);
    acquire(&store, &t, 10, &[10], "A");
    let lock = fs::File::open(dir.0.join(BOOT).join("10042.lock")).unwrap();
    assert_eq!(
        unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
        0
    );
    let start = Instant::now();
    acquire(&store, &target(1), 11, &[11], "other");
    assert!(start.elapsed() < Duration::from_millis(500));
    let start = Instant::now();
    assert!(
        store
            .acquire(
                &t,
                process(12),
                |_| Ok(true),
                |_| Ok(Vec::new()),
                || Ok(selected(&t, "B")),
                |_| Ok(())
            )
            .is_err()
    );
    assert!(
        start.elapsed() >= Duration::from_millis(500) && start.elapsed() < Duration::from_secs(2)
    );
    assert_eq!(store.reap(|_| Ok(false), |_| Ok(Vec::new())).unwrap(), 1); // skips the busy group, removes the other
}

#[test]
fn publish_failure_never_follows_a_temporary_symlink_or_returns_unpersisted_data() {
    let dir = TestDir::new();
    let store = Store::open(&dir.0, BOOT).unwrap();
    let t = target(0);
    let protected = dir.0.join("keep");
    fs::write(&protected, "unchanged").unwrap();
    symlink(&protected, dir.0.join(BOOT).join("10042.new")).unwrap();
    assert!(
        store
            .acquire(
                &t,
                process(10),
                |_| Ok(true),
                |_| Ok(Vec::new()),
                || Ok(selected(&t, "A")),
                |_| Ok(())
            )
            .is_err()
    );
    assert_eq!(fs::read_to_string(protected).unwrap(), "unchanged");
    assert!(!dir.0.join(BOOT).join("10042.json").exists());
}

#[test]
fn configuration_reader_rejects_links_writable_files_and_excessive_input() {
    let dir = TestDir::new();
    let path = dir.0.join("config.toml");
    fs::write(&path, "debug=false").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(profile_broker::read_config(&path).is_ok());
    let link = dir.0.join("link");
    symlink(&path, &link).unwrap();
    assert!(profile_broker::read_config(&link).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
    assert!(profile_broker::read_config(&path).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&path, vec![b' '; 1024 * 1024 + 1]).unwrap();
    assert!(profile_broker::read_config(&path).is_err());
}

#[test]
fn bounded_lease_and_target_counts_reject_overflow() {
    let dir = TestDir::new();
    let store = Store::open(&dir.0, BOOT).unwrap();
    let t = target(0);
    for pid in 1..=256 {
        store
            .acquire(
                &t,
                process(pid),
                |_| Ok(true),
                |_| Ok(Vec::new()),
                || Ok(selected(&t, "A")),
                |_| Ok(()),
            )
            .unwrap();
    }
    assert!(
        store
            .acquire(
                &t,
                process(257),
                |_| Ok(true),
                |_| Ok(Vec::new()),
                || panic!(),
                |_| Ok(())
            )
            .is_err()
    );
    for uid in 20000..21023 {
        let path = dir.0.join(BOOT).join(format!("{uid}.lock"));
        fs::write(&path, "").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert!(
        store
            .acquire(
                &target(1),
                process(300),
                |_| Ok(true),
                |_| Ok(Vec::new()),
                || Ok(selected(&target(1), "B")),
                |_| Ok(())
            )
            .is_err()
    );
}

#[test]
fn native_fork_members_hold_a_generation_and_preexisting_processes_pin_original_values() {
    let dir = TestDir::new();
    let store = Store::open(&dir.0, BOOT).unwrap();
    let t = target(0);
    acquire(&store, &t, 10, &[10], "A");
    let inherited = store
        .acquire(
            &t,
            process(12),
            |p| Ok([11, 12].contains(&p.pid)),
            |_| Ok(vec![process(11)]),
            || panic!("native tail must retain A"),
            |_| Ok(()),
        )
        .unwrap();
    assert_eq!(label(&inherited), Some("A"));
    assert_eq!(
        store
            .reap(|p| Ok(p.pid == 11), |_| Ok(vec![process(11)]))
            .unwrap(),
        0
    );
    assert_eq!(label(&acquire(&store, &t, 13, &[13], "B")), Some("B"));
    let other = target(1);
    let original = store
        .acquire(
            &other,
            process(21),
            |_| Ok(true),
            |_| Ok(vec![process(20)]),
            || panic!("preexisting process has no selected snapshot"),
            |_| Ok(()),
        )
        .unwrap();
    assert_eq!(original.inactive, Some(InactiveReason::ExistingProcesses));
    assert!(
        acquire(&store, &other, 22, &[20, 21, 22], "C")
            .merged
            .is_none()
    );
}

#[test]
fn one_corrupt_group_does_not_prevent_other_groups_from_being_cleaned() {
    let dir = TestDir::new();
    let store = Store::open(&dir.0, BOOT).unwrap();
    acquire(&store, &target(0), 10, &[10], "bad");
    acquire(&store, &target(1), 11, &[11], "healthy");
    fs::write(dir.0.join(BOOT).join("10042.json"), "{").unwrap();
    assert!(store.reap(|_| Ok(false), |_| Ok(Vec::new())).is_err());
    assert!(dir.0.join(BOOT).join("10042.json").exists());
    assert!(!dir.0.join(BOOT).join("110042.json").exists());
}

#[test]
fn malformed_record_diagnostics_do_not_echo_profile_values() {
    let dir = TestDir::new();
    let store = Store::open(&dir.0, BOOT).unwrap();
    acquire(&store, &target(0), 10, &[10], "A");
    let path = dir.0.join(BOOT).join("10042.json");
    let mut record: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    record["snapshot"]["merged"]["runtime"]["latitude"] =
        serde_json::json!("PRIVATE_PROFILE_VALUE");
    fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
    let error = store
        .acquire(
            &target(0),
            process(11),
            |_| Ok(true),
            |_| Ok(Vec::new()),
            || panic!("corruption must not select a new snapshot"),
            |_| Ok(()),
        )
        .unwrap_err();
    assert_eq!(format!("{error:#}"), "invalid snapshot record");
}
