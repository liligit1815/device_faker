//! Read-only Android probe for real AMS registration and initial UID seeding.
#[path = "../src/bounded_command.rs"]
mod bounded_command;
#[path = "../src/fg_observer.rs"]
mod fg_observer;
#[path = "../src/foreground_identity.rs"]
mod foreground_identity;
#[path = "../src/foreground_snapshot.rs"]
mod foreground_snapshot;
use anyhow::{Result, ensure};
use std::{
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};
fn run() -> Result<()> {
    ensure!(unsafe { libc::getuid() } == 0, "root required");
    fg_observer::spawn_fg_source(Arc::new(|packages| {
        println!("OBSERVED top_count={}", packages.len())
    }));
    let deadline = Instant::now() + Duration::from_secs(15);
    while !fg_observer::FG_READY.load(Ordering::Acquire) {
        ensure!(Instant::now() < deadline, "observer failed to bootstrap");
        std::thread::sleep(Duration::from_millis(100));
    }
    let text = bounded_command::output_with_limit(
        std::process::Command::new("/system/bin/dumpsys").args(["activity", "processes"]),
        Duration::from_secs(5),
        4 * 1024 * 1024,
    )?;
    let states = foreground_snapshot::parse(&text)?;
    let map = foreground_identity::parse_packages(&std::fs::read_to_string(
        "/data/system/packages.list",
    )?);
    let mut expected = Vec::new();
    for (uid, state) in &states {
        if state.top {
            let mut packages = foreground_identity::packages_for_uid(&map, *uid);
            if packages.is_empty() {
                packages.push(format!("!unresolved-uid:{uid}"));
            }
            expected.extend(packages);
        }
    }
    expected.sort_unstable();
    expected.dedup();
    ensure!(
        fg_observer::FG_READY.load(Ordering::Acquire),
        "observer lost service"
    );
    ensure!(
        fg_observer::current_top() == expected,
        "foreground changed or initial snapshot disagreed"
    );
    println!(
        "FOREGROUND_PROBE_OK uid_count={} top_count={} initial_snapshot_matches=true",
        states.len(),
        expected.len()
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("FOREGROUND_PROBE_FAILED: {error:#}");
        std::process::exit(1);
    }
}
