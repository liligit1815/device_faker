//! Observe the complete AMS TOP UID set. Window focus alone cannot establish
//! which other apps are visible, so an unavailable observer disables global
//! mutation until registration succeeds again. Process-local hooks keep working.
use crate::foreground_identity::{
    PackageMap, packages_for_uid, parse_packages, parse_window_target,
};
use crate::foreground_snapshot::{UidState, UidStates};
use log::{debug, error, info};
use rsbinder::{ProcessState, Strong, hub};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

include!(concat!(env!("OUT_DIR"), "/fg_binder.rs"));
use self::android::app::IActivityManager::IActivityManager;
use self::android::app::IUidObserver::{BnUidObserver, IUidObserver};

pub static FG_READY: AtomicBool = AtomicBool::new(false);
static CURRENT_TOP: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn current_top() -> Vec<String> {
    CURRENT_TOP.lock().unwrap().clone()
}
pub const PROCESS_STATE_TOP: i32 = 2;
const UID_OBSERVER_PROCSTATE: i32 = 1 << 0;
const UID_OBSERVER_GONE: i32 = 1 << 1;
const PACKAGES_LIST: &str = "/data/system/packages.list";
pub type FgSink = Arc<dyn Fn(&[String]) + Send + Sync>;

/// This lock covers an entire callback publication, including package mapping.
/// Retiring an observer takes the same lock, so delayed callbacks from a dead
/// service cannot overwrite the next observer's foreground state.
struct Generation {
    live: Mutex<bool>,
    sink: FgSink,
}
impl Generation {
    fn retire(&self) {
        let mut live = self.live.lock().unwrap();
        if *live {
            *live = false;
            FG_READY.store(false, Ordering::Release);
            CURRENT_TOP.lock().unwrap().clear();
            (self.sink)(&[]);
        }
    }
}
impl rsbinder::DeathRecipient for Generation {
    fn binder_died(&self, _who: &rsbinder::WIBinder) {
        self.retire();
    }
}
#[derive(Clone)]
pub struct UidObserverState {
    uid_to_pkg: Arc<Mutex<PackageMap>>,
    states: Arc<Mutex<UidStates>>,
    generation: Arc<Generation>,
}
impl rsbinder::Interface for UidObserverState {}
impl UidObserverState {
    fn change(&self, update: impl FnOnce(&mut UidStates)) {
        let live = self.generation.live.lock().unwrap();
        if !*live {
            return;
        }
        let uids = {
            let mut states = self.states.lock().unwrap();
            update(&mut states);
            if !states.seeded {
                return;
            }
            states.top()
        };
        let mut map = self.uid_to_pkg.lock().unwrap();
        let mut packages = Vec::new();
        for uid in uids {
            let mut resolved = packages_for_uid(&map, uid);
            if resolved.is_empty() {
                if let Ok(fresh) = read_packages_list() {
                    *map = fresh;
                }
                resolved = packages_for_uid(&map, uid);
            }
            if resolved.is_empty() {
                // An unresolved visible UID must block global writes, rather
                // than disappearing and making a partial set look complete.
                resolved.push(format!("!unresolved-uid:{uid}"));
            }
            packages.extend(resolved);
        }
        packages.sort_unstable();
        packages.dedup();
        let mut current = CURRENT_TOP.lock().unwrap();
        if *current == packages {
            return;
        }
        *current = packages.clone();
        drop(current);
        info!("fg observer: top={packages:?}");
        (self.generation.sink)(&packages);
    }
}
impl IUidObserver for UidObserverState {
    fn r#onUidStateChanged(
        &self,
        uid: i32,
        proc_state: i32,
        seq: i64,
        _capability: i32,
    ) -> rsbinder::BinderResult<()> {
        self.change(|states| {
            states.update(
                uid,
                UidState {
                    seq,
                    top: proc_state == PROCESS_STATE_TOP,
                },
            )
        });
        Ok(())
    }
    fn r#onUidGone(&self, uid: i32, _disabled: bool) -> rsbinder::BinderResult<()> {
        self.change(|states| states.gone(uid));
        Ok(())
    }
    fn r#onUidActive(&self, _uid: i32) -> rsbinder::BinderResult<()> {
        Ok(())
    }
    fn r#onUidIdle(&self, _uid: i32, _disabled: bool) -> rsbinder::BinderResult<()> {
        Ok(())
    }
    fn r#onUidProcAdjChanged(&self, _uid: i32, _adj: i32) -> rsbinder::BinderResult<()> {
        Ok(())
    }
    fn r#onUidCachedChanged(&self, _uid: i32, _cached: bool) -> rsbinder::BinderResult<()> {
        Ok(())
    }
}

pub fn spawn_fg_source(sink: FgSink) {
    let result = std::thread::Builder::new()
        .name("fg-observer".into())
        .spawn(move || {
            let mut last_error = String::new();
            loop {
                let generation = Arc::new(Generation {
                    live: Mutex::new(true),
                    sink: sink.clone(),
                });
                let result = register_until_death(generation.clone());
                generation.retire();
                if let Err(error) = result {
                    let message = error.to_string();
                    if message != last_error {
                        error!("UidObserver unavailable; global profiles suspended: {message}");
                        last_error = message;
                    }
                    // Diagnostic only. A focused window is not proof of a complete
                    // foreground set in multi-window mode and never enables writes.
                    if let Ok(focus) = diagnostic_focus() {
                        debug!("Window focus (not an authorization source): {focus:?}");
                    }
                } else {
                    last_error.clear();
                }
                std::thread::sleep(Duration::from_secs(5));
            }
        });
    if let Err(error) = result {
        error!("Cannot start foreground observer: {error}");
    }
}
fn register_until_death(generation: Arc<Generation>) -> anyhow::Result<()> {
    ProcessState::init_default().map_err(|e| anyhow::anyhow!("binder init: {e}"))?;
    let uid_to_pkg = read_packages_list()?;
    // No unbounded wait for service registration: retry after a bounded delay.
    let bp: Strong<dyn IActivityManager> = hub::check_interface("activity")?;
    let binder = bp.as_binder();
    binder.link_to_death_arc(&generation)?;
    let state = UidObserverState {
        uid_to_pkg: Arc::new(Mutex::new(uid_to_pkg)),
        states: Arc::new(Mutex::new(UidStates::default())),
        generation: generation.clone(),
    };
    let observer: Strong<dyn IUidObserver> = BnUidObserver::new_binder(state.clone());
    ProcessState::start_thread_pool();
    let result = (|| -> anyhow::Result<()> {
        bp.r#registerUidObserver(
            &observer,
            UID_OBSERVER_PROCSTATE | UID_OBSERVER_GONE,
            -1,
            "device_faker_ext",
        )?;
        // registerUidObserver subscribes to future changes; it does not report
        // every already-visible UID. Seed from AMS before publishing readiness,
        // merging events that arrived during the snapshot by their sequence.
        let snapshot = crate::bounded_command::output_with_limit(
            std::process::Command::new("/system/bin/dumpsys").args(["activity", "processes"]),
            Duration::from_secs(5),
            4 * 1024 * 1024,
        )?;
        let snapshot = crate::foreground_snapshot::parse(&snapshot)?;
        let mut seeded = Ok(());
        state.change(|states| seeded = states.seed(snapshot));
        seeded?;
        {
            let live = generation.live.lock().unwrap();
            anyhow::ensure!(*live, "activity service died during registration");
            FG_READY.store(true, Ordering::Release);
        }
        info!("UidObserver active; complete TOP UID tracking enabled");
        while *generation.live.lock().unwrap() {
            std::thread::sleep(Duration::from_millis(500));
        }
        Ok(())
    })();
    // Retain the proxy, observer and strong death recipient for the registration.
    generation.retire();
    let _ = bp.r#unregisterUidObserver(&observer);
    let _ = binder.unlink_to_death_arc(&generation);
    result
}
fn read_packages_list() -> anyhow::Result<PackageMap> {
    let map = parse_packages(&std::fs::read_to_string(PACKAGES_LIST)?);
    anyhow::ensure!(!map.is_empty(), "packages.list empty/unreadable");
    Ok(map)
}
fn diagnostic_focus() -> anyhow::Result<Option<String>> {
    let text = crate::bounded_command::output(
        std::process::Command::new("/system/bin/dumpsys").args(["window", "windows"]),
        Duration::from_secs(2),
    )?;
    Ok(text.lines().find_map(|line| {
        line.trim()
            .strip_prefix("mCurrentFocus=")
            .and_then(parse_window_target)
    }))
}
