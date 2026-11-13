//! Root-owned, atomic, fsynced recovery storage shared by companion and guardian.
use crate::global_session::Journal;
use anyhow::{Context, Result, bail};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
};

pub struct SessionStorage {
    dir: PathBuf,
    _lock: File,
}
impl SessionStorage {
    pub fn lock(dir: &Path) -> Result<Self> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        if !fs::symlink_metadata(dir)?.is_dir() {
            bail!("session directory is not a directory");
        }
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(dir.join("session.lock"))?;
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(std::io::Error::last_os_error()).context("global recovery lock busy");
        }
        Ok(Self {
            dir: dir.to_path_buf(),
            _lock: file,
        })
    }
    pub fn load(&self) -> Result<Option<Journal>> {
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(self.dir.join("session.json"))
        {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if !file.metadata()?.is_file() {
            bail!("recovery record is not a regular file");
        }
        let mut bytes = Vec::new();
        file.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > 1024 * 1024 {
            bail!("recovery record too large");
        }
        let journal: Journal = serde_json::from_slice(&bytes).context("invalid recovery record")?;
        journal.validate()?;
        Ok(Some(journal))
    }
    pub fn save(&self, journal: &Journal) -> Result<()> {
        journal.validate()?;
        let bytes = serde_json::to_vec(journal)?;
        if bytes.len() > 1024 * 1024 {
            bail!("recovery record too large");
        }
        let temporary = self.dir.join("session.json.new");
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(temporary, self.dir.join("session.json"))?;
        File::open(&self.dir)?.sync_all()?;
        Ok(())
    }
    pub fn clear(&self) -> Result<()> {
        match fs::remove_file(self.dir.join("session.json")) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        File::open(&self.dir)?.sync_all()?;
        Ok(())
    }
}
