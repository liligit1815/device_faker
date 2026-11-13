//! Independent recovery supervisor: survives a companion crash and runs at boot.
#[path = "../bounded_command.rs"]
mod bounded_command;
#[path = "../build_values.rs"]
#[allow(dead_code)]
mod build_values;
#[path = "../config.rs"]
#[allow(dead_code)]
mod config;
#[path = "../config_manager.rs"]
mod config_manager;
#[path = "../diagnostic_report.rs"]
#[allow(dead_code)]
mod diagnostic_report;
#[path = "../diagnostics.rs"]
mod diagnostics;
#[path = "../global_android.rs"]
mod global_android;
#[path = "../global_session.rs"]
#[allow(dead_code)]
mod global_session;
#[path = "../identity.rs"]
#[allow(dead_code)]
mod identity;
#[path = "../identity_supervisor.rs"]
mod identity_supervisor;
#[path = "../process_identity.rs"]
#[allow(dead_code)]
mod process_identity;
#[path = "../profile_broker.rs"]
#[allow(dead_code)]
mod profile_broker;
#[path = "../profile_snapshot.rs"]
#[allow(dead_code)]
mod profile_snapshot;
#[path = "../profile_storage.rs"]
#[allow(dead_code)]
mod profile_storage;
#[path = "../runtime_profile.rs"]
#[allow(dead_code)]
mod runtime_profile;
#[path = "../session_policy.rs"]
#[allow(dead_code)]
mod session_policy;
#[path = "../session_storage.rs"]
mod session_storage;
use anyhow::{Result, bail};
use global_session::Backend;
use std::{path::Path, time::Duration};

fn recover_once(force: bool) -> Result<bool> {
    let mut backend = global_android::AndroidBackend::open(Path::new(global_android::SESSION_DIR))?;
    let Some(journal) = backend.load()? else {
        return Ok(false);
    };
    let boot = global_android::boot_id()?;
    if !force && journal.boot_id == boot && journal.owner.alive()? {
        return Ok(true);
    }
    global_session::recover(&mut backend, &journal, &boot)?;
    Ok(false)
}
fn run() -> Result<()> {
    if unsafe { libc::getuid() } != 0 {
        bail!("recovery requires root");
    }
    let args: Vec<_> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--status") => println!("{}", diagnostics::status()?),
        Some("--config-commit") => {
            let path = args
                .get(2)
                .ok_or_else(|| anyhow::anyhow!("missing request file"))?;
            println!(
                "{}",
                serde_json::to_string(&config_manager::commit_file(Path::new(path)))?
            );
        }
        Some("--config-check") => {
            use std::io::Read;
            let path = args
                .get(2)
                .ok_or_else(|| anyhow::anyhow!("missing config file"))?;
            let mut text = String::new();
            std::fs::File::open(path)?
                .take(config_manager::MAX_CONFIG as u64 + 1)
                .read_to_string(&mut text)?;
            config_manager::validate(&text)?;
            println!("{{\"version\":1,\"valid\":true}}");
        }
        Some("--once") => {
            recover_once(false)?;
        }
        Some("--restore") => {
            recover_once(true)?;
        }
        Some("--watch") => {
            let module = args
                .get(2)
                .ok_or_else(|| anyhow::anyhow!("missing module directory"))?;
            let module = Path::new(module);
            let Some(_watch_lock) = identity_supervisor::watch_lock(module)? else {
                return Ok(());
            };
            let mut last_error = String::new();
            let mut identity = identity_supervisor::Supervisor::default();
            let mut identity_error = false;
            let mut snapshot_error = false;
            let mut next_reap = std::time::Instant::now();
            loop {
                let removed = !module.join("module.prop").exists();
                let disabled =
                    removed || module.join("disable").exists() || module.join("remove").exists();
                if identity.tick(module, disabled).is_err() {
                    if !identity_error {
                        eprintln!(
                            "Installation identity service unavailable; selected profiles stay inactive"
                        );
                    }
                    identity_error = true;
                } else {
                    identity_error = false;
                }
                match recover_once(disabled) {
                    Ok(pending) => {
                        if !last_error.is_empty() {
                            eprintln!("Global recovery resumed successfully");
                            last_error.clear();
                        }
                        if disabled && !pending {
                            return Ok(());
                        }
                    }
                    Err(error) => {
                        let message = error.to_string();
                        if message != last_error {
                            eprintln!("Global recovery pending: {message}");
                            last_error = message;
                        }
                    }
                }
                // Recovery of externally changed global values has priority over cache GC.
                if std::time::Instant::now() >= next_reap {
                    let failed = profile_broker::reap().is_err();
                    if failed && !snapshot_error {
                        eprintln!(
                            "Application snapshot cleanup pending; affected profiles may stay inactive"
                        );
                    }
                    snapshot_error = failed;
                    next_reap = std::time::Instant::now() + Duration::from_secs(5);
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        _ => bail!("usage: df_guardian --once | --restore | --watch MODULE_DIR"),
    }
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
}
