//! PID plus kernel start time; kill(pid, 0) alone cannot distinguish PID reuse.
use serde::{Deserialize, Serialize};
use std::{fs, io};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessIdentity {
    pub pid: u32,
    pub start_ticks: u64,
}

pub fn parse_stat(pid: u32, text: &str) -> io::Result<Option<ProcessIdentity>> {
    let (_, fields) = text
        .rsplit_once(')')
        .ok_or_else(|| io::Error::other("invalid process stat"))?;
    let fields: Vec<_> = fields.split_whitespace().collect();
    if fields.len() < 20 {
        return Err(io::Error::other("short process stat"));
    }
    if matches!(fields[0], "Z" | "X" | "x") {
        return Ok(None);
    }
    let start_ticks = fields[19]
        .parse()
        .map_err(|_| io::Error::other("invalid process start time"))?;
    Ok(Some(ProcessIdentity { pid, start_ticks }))
}

impl ProcessIdentity {
    pub fn read(pid: u32) -> io::Result<Option<Self>> {
        if pid == 0 || pid > i32::MAX as u32 {
            return Ok(None);
        }
        match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(text) => parse_stat(pid, &text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
    pub fn current() -> io::Result<Self> {
        Self::read(std::process::id())?
            .ok_or_else(|| io::Error::other("current process unavailable"))
    }
    pub fn alive(self) -> io::Result<bool> {
        Ok(Self::read(self.pid)? == Some(self))
    }
}

/// Find same-UID processes that may have inherited a view through native fork.
/// Verify start time on both sides of reading status, so PID reuse cannot attach a stranger.
pub fn for_uid(uid: u32) -> io::Result<Vec<ProcessIdentity>> {
    Ok(uid_inventory()?.remove(&uid).unwrap_or_default())
}

pub fn uid_inventory() -> io::Result<std::collections::HashMap<u32, Vec<ProcessIdentity>>> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    let mut found: std::collections::HashMap<u32, Vec<ProcessIdentity>> =
        std::collections::HashMap::new();
    for entry in fs::read_dir("/proc")? {
        if std::time::Instant::now() >= deadline {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let entry = entry?;
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        let Some(before) = ProcessIdentity::read(pid)? else {
            continue;
        };
        let status = match fs::read_to_string(format!("/proc/{pid}/status")) {
            Ok(status) => status,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let mut values = status
            .lines()
            .find_map(|line| line.strip_prefix("Uid:"))
            .ok_or_else(|| io::Error::other("missing process UID"))?
            .split_whitespace()
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| io::Error::other("invalid process UID"))?;
        if values.len() != 4 {
            return Err(io::Error::other("invalid process UID count"));
        }
        if ProcessIdentity::read(pid)? == Some(before) {
            values.sort_unstable();
            values.dedup();
            for uid in values {
                found.entry(uid).or_default().push(before);
            }
        }
    }
    for processes in found.values_mut() {
        processes.sort_by_key(|p| (p.pid, p.start_ticks));
    }
    Ok(found)
}
