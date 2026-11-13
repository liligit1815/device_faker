use anyhow::{Result, bail};
use device_faker_host_tests::{
    global_session::{Backend, Coordinator, Journal, Lease, recover},
    process_identity::{ProcessIdentity, parse_stat},
    session_policy::SessionSpec,
};
use std::{
    collections::{BTreeMap, HashSet},
    time::{Duration, Instant},
};
fn identity(pid: u32) -> ProcessIdentity {
    ProcessIdentity {
        pid,
        start_ticks: pid as u64 * 7,
    }
}
fn spec(value: &str) -> SessionSpec {
    SessionSpec::new([("ro.test".into(), value.into())].into(), vec![], None)
}
fn lease(pid: u32, package: &str, value: &str) -> Lease {
    Lease {
        process: identity(pid),
        package: package.into(),
        spec: spec(value),
    }
}

#[derive(Default)]
struct Fake {
    props: BTreeMap<String, String>,
    density: Option<u32>,
    journal: Option<Journal>,
    live: HashSet<ProcessIdentity>,
    events: Vec<String>,
    density_reads: usize,
    fail_save: bool,
    fail_clear: bool,
    fail_value: Option<String>,
    fail_after_value: Option<String>,
}
impl Fake {
    fn new() -> Self {
        Self {
            props: [("ro.test".into(), "real".into())].into(),
            density: Some(420),
            live: [identity(10), identity(11), identity(12), identity(900)].into(),
            ..Self::default()
        }
    }
    fn tick(&mut self, state: &mut Coordinator, top: &[&str]) -> Result<()> {
        state.reconcile(
            self,
            identity(900),
            "boot-1",
            &top.iter().map(|v| (*v).to_string()).collect::<Vec<_>>(),
            true,
        )
    }
}
impl Backend for Fake {
    fn property(&mut self, key: &str) -> Result<Option<String>> {
        Ok(self.props.get(key).cloned())
    }
    fn set_property(&mut self, key: &str, value: Option<&str>) -> Result<()> {
        self.events.push(format!("write:{key}"));
        if value.is_some() && value == self.fail_value.as_deref() {
            bail!("injected write failure");
        }
        if let Some(value) = value {
            self.props.insert(key.into(), value.into());
        } else {
            self.props.remove(key);
        }
        if value.is_some() && value == self.fail_after_value.as_deref() {
            bail!("injected failure after mutation");
        }
        Ok(())
    }
    fn density(&mut self) -> Result<Option<u32>> {
        self.density_reads += 1;
        Ok(self.density)
    }
    fn set_density(&mut self, value: Option<u32>) -> Result<()> {
        self.events.push("density".into());
        self.density = value;
        Ok(())
    }
    fn load(&mut self) -> Result<Option<Journal>> {
        Ok(self.journal.clone())
    }
    fn save(&mut self, journal: &Journal) -> Result<()> {
        if self.fail_save {
            bail!("injected persistence failure");
        }
        self.events.push("durable".into());
        self.journal = Some(journal.clone());
        Ok(())
    }
    fn clear(&mut self) -> Result<()> {
        if self.fail_clear {
            bail!("injected clear failure");
        }
        self.journal = None;
        Ok(())
    }
    fn alive(&mut self, identity: ProcessIdentity) -> Result<bool> {
        Ok(self.live.contains(&identity))
    }
}

#[test]
fn background_registration_cannot_steal_foreground_and_switching_resamples_real_values() {
    let mut backend = Fake::new();
    let mut state = Coordinator::default();
    state.register(lease(10, "a@0", "A")).unwrap();
    backend.tick(&mut state, &["a@0"]).unwrap();
    state.register(lease(11, "b@0", "B")).unwrap();
    backend.tick(&mut state, &["a@0"]).unwrap();
    assert_eq!(backend.props["ro.test"], "A");
    assert_eq!(state.count(), 2);
    backend.tick(&mut state, &["b@0"]).unwrap();
    assert_eq!(backend.props["ro.test"], "B");
    assert_eq!(
        backend.journal.as_ref().unwrap().properties["ro.test"].as_deref(),
        Some("real")
    );
    backend.tick(&mut state, &["a@0"]).unwrap();
    assert_eq!(backend.props["ro.test"], "A");
    backend.tick(&mut state, &["unconfigured@0"]).unwrap();
    assert_eq!(backend.props["ro.test"], "real");
    assert!(backend.journal.is_none());
    assert_eq!(backend.density_reads, 0);
}

#[test]
fn conflicting_foreground_profiles_restore_but_identical_processes_share_a_lease() {
    let mut backend = Fake::new();
    let mut state = Coordinator::default();
    state.register(lease(10, "a@0", "A")).unwrap();
    state.register(lease(11, "b@0", "B")).unwrap();
    backend.tick(&mut state, &["a@0"]).unwrap();
    backend.tick(&mut state, &["a@0", "b@0"]).unwrap();
    assert!(state.conflicts);
    assert_eq!(backend.props["ro.test"], "real");
    state.register(lease(11, "b@0", "A")).unwrap();
    backend.tick(&mut state, &["a@0", "b@0"]).unwrap();
    assert_eq!(backend.props["ro.test"], "A");
    state.register(lease(12, "a@0", "A")).unwrap();
    backend.live.remove(&identity(10));
    backend.tick(&mut state, &["a@0"]).unwrap();
    assert_eq!(backend.props["ro.test"], "A");
    backend.live.remove(&identity(12));
    backend.tick(&mut state, &["a@0"]).unwrap();
    assert_eq!(backend.props["ro.test"], "real");
}

#[test]
fn empty_foreground_grace_is_bounded_and_death_does_not_wait_for_a_new_event() {
    let mut backend = Fake::new();
    let mut state = Coordinator::default();
    state.register(lease(10, "a@0", "A")).unwrap();
    backend.tick(&mut state, &["a@0"]).unwrap();
    let now = Instant::now();
    state
        .reconcile_at(&mut backend, identity(900), "boot-1", &[], true, now)
        .unwrap();
    assert_eq!(backend.props["ro.test"], "A");
    state
        .reconcile_at(
            &mut backend,
            identity(900),
            "boot-1",
            &[],
            true,
            now + Duration::from_millis(501),
        )
        .unwrap();
    assert_eq!(backend.props["ro.test"], "real");
    backend.tick(&mut state, &["a@0"]).unwrap();
    backend.live.remove(&identity(10));
    backend.tick(&mut state, &["a@0"]).unwrap();
    assert_eq!(backend.props["ro.test"], "real");
}

#[test]
fn persistence_barrier_and_partial_failure_rollback_prevent_dirty_baselines() {
    let mut backend = Fake::new();
    let mut state = Coordinator::default();
    state.register(lease(10, "a@0", "A")).unwrap();
    backend.fail_save = true;
    assert!(backend.tick(&mut state, &["a@0"]).is_err());
    assert!(backend.events.is_empty());
    backend.fail_save = false;
    backend.fail_after_value = Some("A".into());
    backend.fail_value = Some("real".into());
    assert!(backend.tick(&mut state, &["a@0"]).is_err());
    assert_eq!(backend.events[0], "durable");
    assert_eq!(backend.props["ro.test"], "A");
    let backup = backend.journal.clone();
    state.register(lease(11, "b@0", "B")).unwrap();
    assert!(backend.tick(&mut state, &["b@0"]).is_err());
    assert_eq!(backend.journal, backup);
    backend.fail_value = None;
    backend.fail_after_value = None;
    backend.tick(&mut state, &["b@0"]).unwrap();
    assert_eq!(
        backend.journal.unwrap().properties["ro.test"].as_deref(),
        Some("real")
    );
}

#[test]
fn restart_restores_absence_empty_values_and_density_without_overwriting_later_writers() {
    let mut backend = Fake::new();
    backend.props.insert("ro.empty".into(), "".into());
    let mut request = lease(10, "a@0", "A");
    request.spec.props.insert("ro.created".into(), "new".into());
    request.spec.delete_props.push("ro.empty".into());
    request.spec.density = Some(500);
    let mut state = Coordinator::default();
    state.register(request).unwrap();
    backend.tick(&mut state, &["a@0"]).unwrap();
    backend.props.insert("ro.test".into(), "external".into());
    let journal = backend.journal.clone().unwrap();
    recover(&mut backend, &journal, "boot-1").unwrap();
    assert_eq!(backend.props["ro.test"], "external");
    assert_eq!(backend.props["ro.empty"], "");
    assert!(!backend.props.contains_key("ro.created"));
    assert_eq!(backend.density, Some(420));
}

#[test]
fn reboot_does_not_restore_old_rom_properties_and_live_owner_blocks_takeover() {
    let mut backend = Fake::new();
    let mut state = Coordinator::default();
    let mut request = lease(10, "a@0", "A");
    request.spec.density = Some(500);
    state.register(request).unwrap();
    backend.tick(&mut state, &["a@0"]).unwrap();
    let mut restarted = Coordinator::default();
    assert!(
        restarted
            .reconcile(&mut backend, identity(901), "boot-1", &[], false)
            .is_err()
    );
    assert_eq!(backend.props["ro.test"], "A");
    backend.props.insert("ro.test".into(), "new-rom".into());
    restarted
        .reconcile(&mut backend, identity(901), "boot-2", &[], false)
        .unwrap();
    assert_eq!(backend.props["ro.test"], "new-rom");
    assert_eq!(backend.density, Some(420));
}

#[test]
fn lost_record_is_recreated_from_memory_and_invalid_records_block_new_mutations() {
    let mut backend = Fake::new();
    let mut state = Coordinator::default();
    state.register(lease(10, "a@0", "A")).unwrap();
    backend.tick(&mut state, &["a@0"]).unwrap();
    backend.journal = None;
    backend.tick(&mut state, &["a@0"]).unwrap();
    assert_eq!(
        backend.journal.as_ref().unwrap().properties["ro.test"].as_deref(),
        Some("real")
    );
    backend.journal.as_mut().unwrap().schema = 999;
    assert!(backend.tick(&mut state, &["unconfigured@0"]).is_err());
    assert_eq!(backend.props["ro.test"], "A");
}

#[test]
fn recovery_attempts_all_keys_and_retries_failed_journal_removal() {
    let mut backend = Fake::new();
    backend
        .props
        .insert("ro.second".into(), "second-real".into());
    let mut request = lease(10, "a@0", "A");
    request
        .spec
        .props
        .insert("ro.second".into(), "second-fake".into());
    let mut state = Coordinator::default();
    state.register(request).unwrap();
    backend.tick(&mut state, &["a@0"]).unwrap();
    let journal = backend.journal.clone().unwrap();
    backend.fail_value = Some("second-real".into());
    assert!(recover(&mut backend, &journal, "boot-1").is_err());
    assert_eq!(backend.props["ro.test"], "real");
    assert_eq!(backend.props["ro.second"], "second-fake");
    assert_eq!(backend.journal.as_ref(), Some(&journal));
    backend.fail_value = None;
    backend.fail_clear = true;
    assert!(recover(&mut backend, &journal, "boot-1").is_err());
    assert_eq!(backend.props["ro.second"], "second-real");
    assert_eq!(backend.journal.as_ref(), Some(&journal));
    backend.fail_clear = false;
    let writes = backend.events.len();
    recover(&mut backend, &journal, "boot-1").unwrap();
    assert_eq!(backend.events.len(), writes);
    assert!(backend.journal.is_none());
}

#[test]
fn pid_reuse_and_zombies_are_not_live_leases() {
    let tail = (0..19)
        .map(|_| "0")
        .chain(["12345"])
        .collect::<Vec<_>>()
        .join(" ");
    let text = format!(
        "42 (name with ) spaces) S {}",
        tail.split_once(' ').unwrap().1
    );
    assert_eq!(
        parse_stat(42, &text).unwrap(),
        Some(ProcessIdentity {
            pid: 42,
            start_ticks: 12345
        })
    );
    assert_eq!(parse_stat(42, &text.replace(") S ", ") Z ")).unwrap(), None);
    assert!(parse_stat(42, "42 (broken) S").is_err());
    let current = ProcessIdentity::current().unwrap();
    assert!(current.alive().unwrap());
    assert!(
        !ProcessIdentity {
            start_ticks: current.start_ticks + 1,
            ..current
        }
        .alive()
        .unwrap()
    );
}
