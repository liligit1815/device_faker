//! Bounded, app-private registration reports. These are diagnostic evidence, not attestation.
use crate::{identity, process_identity::ProcessIdentity};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub version: u8,
    pub boot: String,
    pub process: ProcessIdentity,
    pub revision: String,
    pub preparation_ok: bool,
    pub runtime_requested: bool,
    pub install_ok: bool,
    pub property_failures: u32,
    pub global_requested: bool,
    pub registration: String,
}
impl Report {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1
                && identity::valid_revision(&self.boot)
                && identity::valid_revision(&self.revision),
            "invalid diagnostic identity"
        );
        ensure!(
            self.process.pid > 0 && self.process.start_ticks > 0,
            "invalid diagnostic process"
        );
        ensure!(
            self.registration.len() <= 2048
                && self
                    .registration
                    .bytes()
                    .all(|c| c.is_ascii_graphic() || c == b' '),
            "invalid diagnostic summary"
        );
        Ok(())
    }
}
fn file_name(process: ProcessIdentity) -> String {
    // A fixed-size ring bounds disk use even when applications restart indefinitely.
    format!(".device_faker_status_{}.json", process.pid % 256)
}
fn directory(path: &Path, uid: u32) -> Result<File> {
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)?;
    ensure!(
        dir.metadata()?.uid() == uid,
        "diagnostic directory owner mismatch"
    );
    Ok(dir)
}
fn report_file(dir: &File, process: ProcessIdentity, uid: u32, write: bool) -> Result<File> {
    use std::os::fd::{AsRawFd, FromRawFd};
    let name = std::ffi::CString::new(file_name(process))?;
    let flags = libc::O_NOFOLLOW
        | libc::O_CLOEXEC
        | libc::O_NONBLOCK
        | if write {
            libc::O_WRONLY | libc::O_CREAT
        } else {
            libc::O_RDONLY
        };
    let fd = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags, 0o600) };
    ensure!(fd >= 0, "diagnostic file unavailable");
    let file = unsafe { File::from_raw_fd(fd) };
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.uid() == uid && meta.nlink() == 1 && meta.mode() & 0o077 == 0,
        "untrusted diagnostic file"
    );
    Ok(file)
}
pub fn write(path: &Path, report: &Report) -> Result<()> {
    report.validate()?;
    let uid = unsafe { libc::getuid() };
    let dir = directory(path, uid)?;
    let mut file = report_file(&dir, report.process, uid, true)?;
    let bytes = serde_json::to_vec(report)?;
    ensure!(bytes.len() <= 8192, "diagnostic too large");
    file.set_len(0)?;
    file.write_all(&bytes)?;
    Ok(())
}
pub fn read(
    path: &Path,
    uid: u32,
    process: ProcessIdentity,
    boot: &str,
    revision: &str,
) -> Result<Report> {
    let dir = directory(path, uid)?;
    let mut text = Vec::new();
    report_file(&dir, process, uid, false)?
        .take(8193)
        .read_to_end(&mut text)?;
    ensure!(text.len() <= 8192, "diagnostic too large");
    let report: Report =
        serde_json::from_slice(&text).map_err(|_| anyhow::anyhow!("invalid diagnostic report"))?;
    report.validate()?;
    ensure!(
        report.process == process
            && report.boot == boot
            && report.revision == revision
            && process.alive()?,
        "stale diagnostic report"
    );
    Ok(report)
}
