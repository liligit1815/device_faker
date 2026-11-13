//! Root helper lifetime belongs to the existing module guardian.
use std::{
    fs::{File, OpenOptions},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// Only one guardian may own the helper/recovery loop for this module.
pub fn watch_lock(module: &Path) -> std::io::Result<Option<File>> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(module.join(".guardian.lock"))?;
    let stat = file.metadata()?;
    if !stat.is_file() || stat.uid() != 0 || stat.nlink() != 1 || stat.mode() & 0o077 != 0 {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = std::io::Error::last_os_error();
        if error.kind() == std::io::ErrorKind::WouldBlock {
            return Ok(None);
        }
        return Err(error);
    }
    Ok(Some(file))
}
pub struct Supervisor {
    child: Option<Child>,
    next_start: Instant,
}
impl Default for Supervisor {
    fn default() -> Self {
        Self {
            child: None,
            next_start: Instant::now(),
        }
    }
}
impl Supervisor {
    pub fn tick(&mut self, module: &Path, disabled: bool) -> std::io::Result<()> {
        if disabled {
            self.stop();
            return Ok(());
        }
        if let Some(child) = self.child.as_mut() {
            if child.try_wait()?.is_none() {
                return Ok(());
            }
            self.child = None;
            self.next_start = Instant::now() + Duration::from_secs(5);
        }
        if Instant::now() < self.next_start {
            return Ok(());
        }
        self.next_start = Instant::now() + Duration::from_secs(5);
        self.child = Some(
            Command::new("/system/bin/app_process")
                .env("CLASSPATH", module.join("identity/identity.dex"))
                .arg("/system/bin")
                .arg("io.github.liligit1815.devicefaker.identity.IdentityService")
                .arg("--serve")
                .arg(module)
                .stdin(Stdio::null())
                .spawn()?,
        );
        Ok(())
    }
    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            // The helper observes disable/remove and normally exits itself.
            for _ in 0..10 {
                if child.try_wait().ok().flatten().is_some() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
impl Drop for Supervisor {
    fn drop(&mut self) {
        self.stop();
    }
}
