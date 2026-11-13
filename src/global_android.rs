use crate::{
    global_session::{Backend, Journal},
    process_identity::ProcessIdentity,
    session_storage::SessionStorage,
};
use anyhow::{Result, bail};
use prop_rs_android::{resetprop::ResetProp, sys_prop};
use std::{path::Path, time::Duration};

pub const SESSION_DIR: &str = "/data/adb/device_faker_ext/state";
pub struct AndroidBackend {
    storage: SessionStorage,
}
impl AndroidBackend {
    pub fn open(path: &Path) -> Result<Self> {
        Ok(Self {
            storage: SessionStorage::lock(path)?,
        })
    }
}
pub fn boot_id() -> Result<String> {
    Ok(std::fs::read_to_string("/proc/sys/kernel/random/boot_id")?
        .trim()
        .to_string())
}
pub fn read_property(key: &str) -> Result<Option<String>> {
    sys_prop::init().map_err(|e| anyhow::anyhow!("property API unavailable: {e}"))?;
    if sys_prop::find(key).is_none() {
        return Ok(None);
    }
    sys_prop::get(key)
        .map(Some)
        .ok_or_else(|| anyhow::anyhow!("existing property cannot be read: {key}"))
}
fn density_command(args: &[&str]) -> Result<String> {
    crate::bounded_command::output(
        std::process::Command::new("/system/bin/wm")
            .arg("density")
            .args(args),
        Duration::from_secs(5),
    )
}
pub fn query_density() -> Result<Option<u32>> {
    let output = density_command(&[])?;
    let mut physical = false;
    for line in output.lines() {
        let Some((label, value)) = line.split_once(':') else {
            continue;
        };
        if label.trim().eq_ignore_ascii_case("physical density") {
            physical = value.trim().parse::<u32>().is_ok();
        }
        if label.trim().eq_ignore_ascii_case("override density") {
            let density = value.trim().parse::<u32>()?;
            return Ok((density != 0).then_some(density));
        }
    }
    // Command success without a recognized response is not evidence of no override.
    if !physical {
        bail!("unrecognized wm density response");
    }
    Ok(None)
}
impl Backend for AndroidBackend {
    fn property(&mut self, key: &str) -> Result<Option<String>> {
        read_property(key)
    }
    fn set_property(&mut self, key: &str, value: Option<&str>) -> Result<()> {
        sys_prop::init().map_err(|e| anyhow::anyhow!("property API unavailable: {e}"))?;
        let rp = ResetProp {
            skip_svc: true,
            persistent: false,
            persist_only: false,
            verbose: false,
            show_context: false,
            rebuild: false,
        };
        match value {
            Some(value) => {
                rp.set(key, value)
                    .map_err(|e| anyhow::anyhow!("property set failed: {key}: {e}"))?;
            }
            None => {
                rp.delete(key)
                    .map_err(|e| anyhow::anyhow!("property delete failed: {key}: {e}"))?;
            }
        }
        // Do not rebuild/remap a whole context behind other processes' cached
        // prop_info pointers. Allocation failure is handled by durable rollback.
        if read_property(key)?.as_deref() != value {
            bail!("property readback mismatch: {key}");
        }
        Ok(())
    }
    fn density(&mut self) -> Result<Option<u32>> {
        query_density()
    }
    fn set_density(&mut self, value: Option<u32>) -> Result<()> {
        let argument = value
            .map(|value| value.to_string())
            .unwrap_or_else(|| "reset".to_string());
        density_command(&[&argument])?;
        if query_density()? != value {
            bail!("density readback mismatch");
        }
        Ok(())
    }
    fn load(&mut self) -> Result<Option<Journal>> {
        self.storage.load()
    }
    fn save(&mut self, journal: &Journal) -> Result<()> {
        self.storage.save(journal)
    }
    fn clear(&mut self) -> Result<()> {
        self.storage.clear()
    }
    fn alive(&mut self, identity: ProcessIdentity) -> Result<bool> {
        Ok(identity.alive()?)
    }
}
