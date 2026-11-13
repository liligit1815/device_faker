//! Configuration files and installation queries stay in the root companion.
use crate::{
    config::Config,
    identity,
    process_identity::ProcessIdentity,
    profile_snapshot::{InactiveReason, Snapshot, Target},
    profile_storage::Store,
};
use anyhow::{Result, ensure};
use std::{
    fs::{self, OpenOptions},
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};
pub const PROFILE_DIR: &str = "/data/adb/device_faker_ext/profiles";
const CONFIG_PATH: &str = "/data/adb/device_faker_ext/config/config.toml";
const MODULE_PATH: &str = "/data/adb/modules/device_faker_ext";
const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

pub struct Paths<'a> {
    pub module: &'a Path,
    pub config: &'a Path,
    pub profiles: &'a Path,
    pub identity_socket: &'a Path,
}

pub fn read_config(path: &Path) -> Result<Config> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(path)?;
    let metadata = file.metadata()?;
    // The ancestor /data/adb is privileged; still reject non-root writers, links and special files.
    ensure!(
        metadata.is_file()
            && metadata.uid() == 0
            && metadata.nlink() == 1
            && metadata.mode() & 0o022 == 0,
        "untrusted profile configuration"
    );
    let mut text = String::new();
    file.take(MAX_CONFIG_BYTES + 1).read_to_string(&mut text)?;
    ensure!(
        text.len() as u64 <= MAX_CONFIG_BYTES,
        "profile configuration too large"
    );
    Config::from_toml(&text)
}
pub fn boot_id() -> Result<String> {
    let id = fs::read_to_string("/proc/sys/kernel/random/boot_id")?
        .trim()
        .to_string();
    ensure!(
        identity::valid_revision(&id),
        "invalid kernel boot identity"
    );
    Ok(id)
}
pub fn acquire(target: &Target, pid: u32) -> Result<Snapshot> {
    acquire_at(
        &Paths {
            module: Path::new(MODULE_PATH),
            config: Path::new(CONFIG_PATH),
            profiles: Path::new(PROFILE_DIR),
            identity_socket: Path::new(identity::SOCKET_PATH),
        },
        target,
        pid,
    )
}

pub fn acquire_at(paths: &Paths<'_>, target: &Target, pid: u32) -> Result<Snapshot> {
    target.validate()?;
    let module = paths.module;
    ensure!(
        module.join("module.prop").is_file()
            && !module.join("disable").exists()
            && !module.join("remove").exists(),
        "module disabled"
    );
    let process =
        ProcessIdentity::read(pid)?.ok_or_else(|| anyhow::anyhow!("profile client exited"))?;
    let boot = boot_id()?;
    let store = Store::open(paths.profiles, &boot)?;
    store.acquire(
        target,
        process,
        |p| Ok(p.alive()?),
        |uid| Ok(crate::process_identity::for_uid(uid)?),
        || {
            let snapshot = match read_config(paths.config) {
                Ok(config) => Snapshot::select(&config, target),
                Err(_) => {
                    Snapshot::inactive(target.clone(), InactiveReason::ConfigurationUnavailable)
                }
            };
            Ok(snapshot)
        },
        |snapshot| {
            // Revalidate the live signing identity for every delivered active snapshot.
            if let Some(binding) = &snapshot.binding {
                identity::authorize_at(
                    paths.identity_socket,
                    binding,
                    &target.package,
                    target.user,
                    target.uid,
                )?;
            }
            ensure!(
                !module.join("disable").exists()
                    && !module.join("remove").exists()
                    && module.join("module.prop").is_file(),
                "module disabled during profile selection"
            );
            Ok(())
        },
    )
}
#[allow(dead_code)] // Used by the separately linked guardian.
pub fn reap() -> Result<usize> {
    let root = Path::new(PROFILE_DIR);
    if !root.exists() {
        return Ok(0);
    }
    let mut inventory = None;
    Store::open(root, &boot_id()?)?.reap(
        |p| Ok(p.alive()?),
        |uid| {
            if inventory.is_none() {
                inventory = Some(crate::process_identity::uid_inventory()?);
            }
            Ok(inventory
                .as_ref()
                .and_then(|map| map.get(&uid))
                .cloned()
                .unwrap_or_default())
        },
    )
}
