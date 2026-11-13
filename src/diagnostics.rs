//! Read-only root status. Registration is reported separately from observed API values.
use crate::{
    diagnostic_report, identity, process_identity, profile_broker,
    profile_snapshot::InactiveReason, profile_storage::Store,
};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::{collections::BTreeSet, path::Path};

#[derive(Debug, Serialize)]
pub struct Registration {
    hooks: u32,
    failures: u32,
    pending: usize,
    google: &'static str,
}
pub fn parse_registration(text: &str) -> Option<Registration> {
    let parts: Vec<_> = text.split("; ").collect();
    if parts.len() != 4 {
        return None;
    }
    let number = |part: &str, prefix| -> Option<u32> {
        part.strip_prefix(prefix)?
            .parse::<u32>()
            .ok()
            .filter(|v| *v <= 1_000_000)
    };
    let hooks = number(parts[0], "hooks=")?;
    let failures = number(parts[1], "failures=")?;
    let list = parts[2].strip_prefix("pending=[")?.strip_suffix(']')?;
    let pending = if list.is_empty() {
        0
    } else {
        list.split(", ").count()
    };
    if pending > 64
        || !list
            .bytes()
            .all(|c| c.is_ascii_lowercase() || b"_, ".contains(&c))
    {
        return None;
    }
    let value = parts[3].strip_prefix("google_location=")?;
    let google = match value {
        "not_requested" => "not_requested",
        "waiting_for_sdk" => "waiting",
        "unavailable" => "unavailable",
        value if value.starts_with("ready=") => {
            let (ready, incomplete) = value.strip_prefix("ready=")?.split_once(", incomplete=")?;
            let ready: u32 = ready.parse().ok()?;
            let (incomplete, capacity) = incomplete
                .split_once(", ")
                .map_or((incomplete, false), |(count, tail)| {
                    (count, tail == "loader_capacity_reached")
                });
            let incomplete: u32 = incomplete.parse().ok()?;
            if incomplete > 0 || capacity {
                "partial"
            } else if ready > 0 {
                "registered"
            } else {
                "waiting"
            }
        }
        _ => return None,
    };
    Some(Registration {
        hooks,
        failures,
        pending,
        google,
    })
}
#[derive(Serialize)]
struct ProcessStatus {
    pid: u32,
    start_ticks: u64,
    state: &'static str,
    registration: Option<Registration>,
    property_failures: Option<u32>,
    global_requested: bool,
    observed: bool,
}
#[derive(Serialize)]
struct TargetStatus {
    target: String,
    bound: bool,
    revision: Option<String>,
    state: &'static str,
    inactive: Option<InactiveReason>,
    processes: Vec<ProcessStatus>,
}
#[derive(Serialize)]
struct Status {
    version: u8,
    boot: String,
    revision: Option<String>,
    summary: ConfigSummary,
    targets: Vec<TargetStatus>,
}
#[derive(Serialize)]
struct ConfigSummary {
    apps: usize,
    templates: usize,
}

pub fn configured_targets(config: &crate::config::Config) -> Result<BTreeSet<String>> {
    let keys = config
        .apps
        .iter()
        .map(|a| a.package.as_str())
        .chain(
            config
                .templates
                .values()
                .flat_map(|t| t.packages.iter().map(String::as_str)),
        )
        .map(|key| {
            identity::config_target_key(key).map(|(package, user)| format!("{package}@{user}"))
        })
        .collect::<Result<BTreeSet<_>>>()?;
    ensure!(keys.len() <= 1024, "diagnostic target limit");
    Ok(keys)
}

pub fn status() -> Result<serde_json::Value> {
    ensure!(unsafe { libc::getuid() } == 0, "diagnostics requires root");
    let config =
        profile_broker::read_config(Path::new("/data/adb/device_faker_ext/config/config.toml"))?;
    let boot = profile_broker::boot_id()?;
    let root = Path::new(profile_broker::PROFILE_DIR);
    let store = if root.exists() {
        Some(Store::open(root, &boot)?)
    } else {
        None
    };
    let inventory = process_identity::uid_inventory()?;
    let keys = configured_targets(&config)?;
    // Counts and diagnostics describe the same disk read, including external
    // edits that do not change revision. Never replace the WebUI editing draft.
    let summary = ConfigSummary {
        apps: keys.len(),
        templates: config.templates.len(),
    };
    let mut targets = Vec::new();
    for key in keys {
        let mut target = TargetStatus {
            target: key.clone(),
            bound: false,
            revision: None,
            state: "unbound",
            inactive: None,
            processes: Vec::new(),
        };
        if let Some(binding) = config
            .bindings
            .get(&key)
            .filter(|_| config.revision.is_some())
        {
            target.bound = true;
            let live = inventory.get(&binding.uid).cloned().unwrap_or_default();
            target.state = if live.is_empty() {
                "not_running"
            } else {
                "no_snapshot"
            };
            if let Some(snapshot) = store
                .as_ref()
                .map(|s| s.inspect(binding.uid))
                .transpose()?
                .flatten()
                .filter(|s| s.target.key() == key)
            {
                target.revision = snapshot.revision.clone();
                target.inactive = snapshot.inactive;
                let revision_matches = snapshot.revision == config.revision;
                for process in snapshot
                    .processes
                    .iter()
                    .filter(|process| live.contains(process))
                {
                    let mut status = ProcessStatus {
                        pid: process.pid,
                        start_ticks: process.start_ticks,
                        state: "report_unavailable",
                        registration: None,
                        property_failures: None,
                        global_requested: false,
                        observed: false,
                    };
                    for base in ["/data/user", "/data/user_de"] {
                        let path = format!(
                            "{base}/{}/{}",
                            snapshot.target.user, snapshot.target.package
                        );
                        if let Ok(report) = diagnostic_report::read(
                            Path::new(&path),
                            binding.uid,
                            *process,
                            &boot,
                            snapshot.revision.as_deref().unwrap_or_default(),
                        ) {
                            status.registration = parse_registration(&report.registration);
                            status.property_failures = Some(report.property_failures);
                            status.global_requested = report.global_requested;
                            status.state = if !report.preparation_ok || !report.install_ok {
                                "failed"
                            } else if report.property_failures > 0 {
                                "partial"
                            } else if !report.runtime_requested {
                                "properties_applied"
                            } else if let Some(registration) = &status.registration {
                                if registration.failures > 0
                                    || registration.pending > 0
                                    || matches!(
                                        registration.google,
                                        "partial" | "unavailable" | "waiting"
                                    )
                                {
                                    "partial"
                                } else {
                                    "registered"
                                }
                            } else {
                                "report_unavailable"
                            };
                            break;
                        }
                    }
                    target.processes.push(status);
                }
                if !target.processes.is_empty() {
                    target.state = if snapshot.inactive.is_some() {
                        "inactive"
                    } else if !revision_matches {
                        "restart_required"
                    } else {
                        "snapshot_selected"
                    };
                }
            }
        }
        targets.push(target);
    }
    Ok(serde_json::to_value(Status {
        version: 1,
        boot,
        revision: config.revision,
        summary,
        targets,
    })?)
}
