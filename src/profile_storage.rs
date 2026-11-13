//! Root-private, crash-safe snapshots. A new configuration is eligible only after every lease exits.
use crate::{
    identity,
    process_identity::ProcessIdentity,
    profile_snapshot::{InactiveReason, Snapshot, Target},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
const MAX_RECORD_BYTES: u64 = 512 * 1024;
const MAX_PROCESSES: usize = 256;
const MAX_TARGETS: usize = 1024;
const LOCK_TIMEOUT: Duration = Duration::from_millis(600);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u8,
    boot: String,
    snapshot: Snapshot,
    processes: Vec<ProcessIdentity>,
}
impl Record {
    fn validate(&self, boot: &str, uid: u32) -> Result<()> {
        ensure!(
            self.version == 1 && self.boot == boot && self.snapshot.target.uid == uid,
            "snapshot record identity mismatch"
        );
        self.snapshot.validate(&self.snapshot.target)?;
        ensure!(
            !self.processes.is_empty() && self.processes.len() <= MAX_PROCESSES,
            "invalid snapshot lease count"
        );
        let mut seen = std::collections::HashSet::new();
        ensure!(
            self.processes.iter().all(|p| p.pid > 0
                && p.pid <= i32::MAX as u32
                && p.start_ticks > 0
                && seen.insert(p.pid)),
            "invalid snapshot lease identity"
        );
        Ok(())
    }
}

fn private_dir(path: &Path) -> Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => (),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e.into()),
    }
    let stat = fs::symlink_metadata(path)?;
    ensure!(
        stat.is_dir()
            && stat.uid() == 0
            && stat.mode() & 0o077 == 0
            && fs::canonicalize(path)? == path,
        "untrusted snapshot directory"
    );
    Ok(())
}
fn private_file(file: &File) -> Result<()> {
    let stat = file.metadata()?;
    ensure!(
        stat.is_file() && stat.uid() == 0 && stat.nlink() == 1 && stat.mode() & 0o077 == 0,
        "untrusted snapshot file"
    );
    Ok(())
}
fn open_private(path: &Path, create: bool) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(create)
        .create(create)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)?;
    private_file(&file)?;
    Ok(file)
}
fn lock(path: &Path, wait: bool) -> Result<File> {
    let file = open_private(path, true)?;
    let deadline = Instant::now() + if wait { LOCK_TIMEOUT } else { Duration::ZERO };
    loop {
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(file);
        }
        let e = std::io::Error::last_os_error();
        if e.kind() != std::io::ErrorKind::WouldBlock || Instant::now() >= deadline {
            return Err(e.into());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub struct Store {
    root: PathBuf,
    directory: PathBuf,
    boot: String,
}

#[derive(Serialize)]
#[allow(dead_code)] // Used by the guardian CLI, not the injected library.
pub struct DiagnosticSnapshot {
    pub target: Target,
    pub revision: Option<String>,
    pub inactive: Option<InactiveReason>,
    pub processes: Vec<ProcessIdentity>,
}
impl Store {
    /// Deliberately excludes profile values and signing identities from diagnostic output.
    #[allow(dead_code)]
    pub fn inspect(&self, uid: u32) -> Result<Option<DiagnosticSnapshot>> {
        Ok(self.load(uid)?.map(|record| DiagnosticSnapshot {
            target: record.snapshot.target,
            revision: record.snapshot.revision,
            inactive: record.snapshot.inactive,
            processes: record.processes,
        }))
    }
    pub fn open(root: &Path, boot: &str) -> Result<Self> {
        ensure!(
            identity::valid_revision(boot),
            "invalid snapshot boot identity"
        );
        private_dir(root)?;
        let directory = root.join(boot);
        private_dir(&directory)?;
        Ok(Self {
            root: root.to_owned(),
            directory,
            boot: boot.into(),
        })
    }
    fn lease_lock(&self, uid: u32, wait: bool) -> Result<File> {
        let path = self.directory.join(format!("{uid}.lock"));
        if !path.exists() {
            let _creation = lock(&self.directory.join("creation.lock"), wait)?;
            if !path.exists() {
                let count = fs::read_dir(&self.directory)?
                    .filter_map(std::result::Result::ok)
                    .filter(|e| e.path().extension().is_some_and(|ext| ext == "lock"))
                    .count();
                ensure!(count <= MAX_TARGETS, "snapshot target limit reached");
                drop(open_private(&path, true)?);
            }
        }
        lock(&path, wait)
    }
    fn path(&self, uid: u32) -> PathBuf {
        self.directory.join(format!("{uid}.json"))
    }
    fn load(&self, uid: u32) -> Result<Option<Record>> {
        let file = match open_private(&self.path(uid), false) {
            Ok(file) => file,
            Err(e)
                if e.downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) =>
            {
                return Ok(None);
            }
            Err(e) => return Err(e),
        };
        let mut bytes = Vec::new();
        file.take(MAX_RECORD_BYTES + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= MAX_RECORD_BYTES,
            "snapshot record too large"
        );
        // Serde errors can quote a malformed value. These errors reach companion
        // diagnostics, where application profile data must never be echoed.
        let record: Record = serde_json::from_slice(&bytes)
            .map_err(|_| anyhow::anyhow!("invalid snapshot record"))?;
        record.validate(&self.boot, uid)?;
        Ok(Some(record))
    }
    fn save(&self, record: &Record) -> Result<()> {
        let uid = record.snapshot.target.uid;
        record.validate(&self.boot, uid)?;
        let bytes = serde_json::to_vec(record)?;
        ensure!(
            bytes.len() as u64 <= MAX_RECORD_BYTES,
            "snapshot record too large"
        );
        let temporary = self.directory.join(format!("{uid}.new"));
        let mut file = open_private(&temporary, true)?;
        file.set_len(0)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(temporary, self.path(uid))?;
        File::open(&self.directory)?.sync_all()?;
        Ok(())
    }
    /// Selection and live authorization run under this UID's lock, never a global app lock.
    /// Persist before delivery, so another companion incarnation cannot choose a new view.
    pub fn acquire(
        &self,
        target: &Target,
        process: ProcessIdentity,
        mut alive: impl FnMut(ProcessIdentity) -> Result<bool>,
        members: impl FnOnce(u32) -> Result<Vec<ProcessIdentity>>,
        select: impl FnOnce() -> Result<Snapshot>,
        authorize: impl FnOnce(&Snapshot) -> Result<()>,
    ) -> Result<Snapshot> {
        target.validate()?;
        ensure!(
            process.pid > 0 && process.start_ticks > 0 && alive(process)?,
            "snapshot client is not alive"
        );
        let _lock = self.lease_lock(target.uid, true)?;
        let mut old = self.load(target.uid)?;
        if let Some(record) = &mut old {
            let mut retained = Vec::new();
            for lease in &record.processes {
                if alive(*lease)? {
                    retained.push(*lease);
                }
            }
            record.processes = retained;
        }
        let mut existing = Vec::new();
        if old
            .as_ref()
            .is_none_or(|record| record.processes.is_empty())
        {
            for member in members(target.uid)? {
                if member != process && alive(member)? && !existing.contains(&member) {
                    existing.push(member);
                }
            }
            ensure!(
                existing.len() < MAX_PROCESSES,
                "snapshot UID process limit reached"
            );
            if let Some(record) = &mut old {
                record.processes = existing.clone();
                if record.processes.is_empty() {
                    old = None;
                }
            }
        }
        let fresh = old.is_none();
        let mut record = match old {
            Some(record) => record,
            None => Record {
                version: 1,
                boot: self.boot.clone(),
                snapshot: if existing.is_empty() {
                    select()?
                } else {
                    Snapshot::inactive(target.clone(), InactiveReason::ExistingProcesses)
                },
                processes: existing,
            },
        };
        record.snapshot.validate(target)?;
        if let Err(error) = authorize(&record.snapshot) {
            if !fresh {
                return Err(error);
            }
            record.snapshot =
                Snapshot::inactive(target.clone(), InactiveReason::IdentityUnavailable);
        }
        ensure!(
            alive(process)?,
            "snapshot client exited during authorization"
        );
        if !record.processes.contains(&process) {
            ensure!(
                record.processes.len() < MAX_PROCESSES,
                "snapshot process limit reached"
            );
            record.processes.push(process);
        }
        self.save(&record)?;
        Ok(record.snapshot)
    }
    pub fn reap(
        &self,
        mut alive: impl FnMut(ProcessIdentity) -> Result<bool>,
        mut members: impl FnMut(u32) -> Result<Vec<ProcessIdentity>>,
    ) -> Result<usize> {
        let mut removed = 0;
        let deadline = Instant::now() + Duration::from_millis(500);
        let mut pending = false;
        for entry in fs::read_dir(&self.directory)? {
            if Instant::now() >= deadline {
                break;
            }
            let entry = entry?;
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "json") {
                continue;
            }
            let Some(uid) = path
                .file_stem()
                .and_then(|v| v.to_str())
                .and_then(|v| v.parse::<u32>().ok())
            else {
                continue;
            };
            let result = (|| -> Result<usize> {
                let _lock = match self.lease_lock(uid, false) {
                    Ok(lock) => lock,
                    Err(e)
                        if e.downcast_ref::<std::io::Error>()
                            .is_some_and(|e| e.kind() == std::io::ErrorKind::WouldBlock) =>
                    {
                        return Ok(0);
                    }
                    Err(e) => return Err(e),
                };
                let Some(mut record) = self.load(uid)? else {
                    return Ok(0);
                };
                let before = record.processes.clone();
                let mut retained = Vec::new();
                for process in &record.processes {
                    if alive(*process)? {
                        retained.push(*process);
                    }
                }
                record.processes = retained;
                if record.processes.is_empty() {
                    for process in members(uid)? {
                        if alive(process)? && !record.processes.contains(&process) {
                            record.processes.push(process);
                        }
                    }
                    ensure!(
                        record.processes.len() <= MAX_PROCESSES,
                        "snapshot UID process limit reached"
                    );
                }
                if record.processes.is_empty() {
                    fs::remove_file(path)?;
                    return Ok(1);
                } else if record.processes != before {
                    self.save(&record)?;
                }
                Ok(0)
            })();
            match result {
                Ok(count) => removed += count,
                Err(_) => pending = true,
            }
        }
        // A different kernel boot cannot retain any of these old process leases.
        for entry in fs::read_dir(&self.root)? {
            if Instant::now() >= deadline {
                break;
            }
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if name == self.boot || !identity::valid_revision(name) {
                continue;
            }
            let path = entry.path();
            let result = (|| -> Result<()> {
                private_dir(&path)?;
                for child in fs::read_dir(&path)? {
                    if Instant::now() >= deadline {
                        return Ok(());
                    }
                    let child = child?;
                    let file = open_private(&child.path(), false)?;
                    drop(file);
                    fs::remove_file(child.path())?;
                }
                fs::remove_dir(path)?;
                Ok(())
            })();
            if result.is_err() {
                pending = true;
            }
        }
        File::open(&self.directory)?.sync_all()?;
        ensure!(!pending, "some application snapshot records need recovery");
        Ok(removed)
    }
}
