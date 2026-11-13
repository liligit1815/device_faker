//! Global properties have one physical value. Identical foreground leases may
//! share it; conflicting or unconfigured visible apps require the real baseline.
//! All writes are preceded by a durable undo record and restored conditionally.
use crate::{
    process_identity::ProcessIdentity,
    session_policy::{DensityBackup, SessionSpec},
};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    pub schema: u32,
    pub boot_id: String,
    pub owner: ProcessIdentity,
    pub spec: SessionSpec,
    pub properties: BTreeMap<String, Option<String>>,
    pub density: DensityBackup,
}

pub trait Backend {
    fn property(&mut self, key: &str) -> Result<Option<String>>;
    fn set_property(&mut self, key: &str, value: Option<&str>) -> Result<()>;
    fn density(&mut self) -> Result<Option<u32>>;
    fn set_density(&mut self, value: Option<u32>) -> Result<()>;
    fn load(&mut self) -> Result<Option<Journal>>;
    /// Return only after both file contents and its directory entry are durable.
    fn save(&mut self, journal: &Journal) -> Result<()>;
    fn clear(&mut self) -> Result<()>;
    fn alive(&mut self, identity: ProcessIdentity) -> Result<bool>;
}

impl Journal {
    pub fn validate(&self) -> Result<()> {
        if self.schema != 1
            || self.boot_id.is_empty()
            || self.boot_id.len() > 64
            || self.owner.pid == 0
            || self.owner.start_ticks == 0
        {
            bail!("invalid global recovery journal header");
        }
        let mut expected: Vec<_> = self
            .spec
            .props
            .keys()
            .chain(self.spec.delete_props.iter())
            .collect();
        expected.sort_unstable();
        expected.dedup();
        if expected != self.properties.keys().collect::<Vec<_>>() {
            bail!("global recovery journal has incomplete originals");
        }
        if self.spec.density.is_some() != matches!(self.density, DensityBackup::Managed(_)) {
            bail!("global recovery journal has inconsistent density ownership");
        }
        Ok(())
    }

    pub fn target(&self, key: &str) -> Option<&str> {
        if self.spec.delete_props.iter().any(|deleted| deleted == key) {
            None
        } else {
            self.spec.props.get(key).map(String::as_str)
        }
    }
}

/// Recheck each key before undoing it, so another module/user's later change is
/// not overwritten. A retry can safely revisit already restored keys.
pub fn recover(backend: &mut impl Backend, journal: &Journal, boot_id: &str) -> Result<()> {
    journal.validate()?;
    let mut failures = Vec::new();
    if journal.boot_id == boot_id {
        for (key, before) in &journal.properties {
            let result = (|| -> Result<()> {
                let now = backend.property(key)?;
                if now.as_deref() == journal.target(key) && now != *before {
                    backend.set_property(key, before.as_deref())?;
                }
                Ok(())
            })();
            if result.is_err() {
                failures.push(format!("property {key}"));
            }
        }
    }
    // wm density is persisted across reboot; ordinary resetprop writes are not.
    let density_result = journal.density.restore(|before| -> Result<()> {
        let now = backend.density()?;
        if now == journal.spec.density && now != before {
            backend.set_density(before)?;
        }
        Ok(())
    });
    if density_result.is_err() {
        failures.push("density".to_string());
    }
    if !failures.is_empty() {
        bail!("global recovery pending: {}", failures.join(", "));
    }
    backend.clear()?;
    Ok(())
}

fn activate(
    backend: &mut impl Backend,
    spec: &SessionSpec,
    owner: ProcessIdentity,
    boot: &str,
) -> Result<Journal> {
    let mut properties = BTreeMap::new();
    for key in spec.props.keys().chain(spec.delete_props.iter()) {
        if !properties.contains_key(key) {
            properties.insert(key.clone(), backend.property(key)?);
        }
    }
    let density = DensityBackup::capture(spec.density, || backend.density())?;
    let journal = Journal {
        schema: 1,
        boot_id: boot.to_string(),
        owner,
        spec: spec.clone(),
        properties,
        density,
    };
    journal.validate()?;
    backend.save(&journal)?; // no global mutation may precede this barrier
    let result = (|| -> Result<()> {
        for (key, original) in &journal.properties {
            let target = journal.target(key);
            if target != original.as_deref() {
                backend.set_property(key, target)?;
            }
        }
        if let Some(value) = spec.density {
            backend.set_density(Some(value))?;
        }
        Ok(())
    })();
    if result.is_err() {
        let rollback = recover(backend, &journal, boot);
        bail!(
            "global activation failed; rollback {}",
            if rollback.is_ok() {
                "completed"
            } else {
                "pending"
            }
        );
    }
    Ok(journal)
}

#[derive(Debug, Clone)]
pub struct Lease {
    pub process: ProcessIdentity,
    pub package: String,
    pub spec: SessionSpec,
}

#[derive(Debug, Default)]
pub struct Coordinator {
    leases: Vec<Lease>,
    active: Option<Journal>,
    pub conflicts: bool,
    empty_since: Option<Instant>,
}

impl Coordinator {
    pub fn register(&mut self, lease: Lease) -> Result<()> {
        if let Some(existing) = self.leases.iter_mut().find(|v| v.process == lease.process) {
            *existing = lease;
        } else {
            if self.leases.len() >= 512 {
                bail!("too many live global sessions");
            }
            self.leases.push(lease);
        }
        Ok(())
    }
    pub fn count(&self) -> usize {
        self.leases.len()
    }
    pub fn is_active(&self) -> bool {
        self.active.is_some()
    }

    pub fn reconcile(
        &mut self,
        backend: &mut impl Backend,
        owner: ProcessIdentity,
        boot: &str,
        top: &[String],
        ready: bool,
    ) -> Result<()> {
        self.reconcile_at(backend, owner, boot, top, ready, Instant::now())
    }

    pub fn reconcile_at(
        &mut self,
        backend: &mut impl Backend,
        owner: ProcessIdentity,
        boot: &str,
        top: &[String],
        ready: bool,
        now: Instant,
    ) -> Result<()> {
        let mut uncertain = false;
        self.leases
            .retain(|lease| match backend.alive(lease.process) {
                Ok(alive) => alive,
                Err(_) => {
                    uncertain = true;
                    true
                }
            });
        self.conflicts = false;
        let mut desired: Option<SessionSpec> = None;
        if ready && !uncertain && !top.is_empty() {
            for package in top {
                let matching: Vec<_> = self
                    .leases
                    .iter()
                    .filter(|v| &v.package == package)
                    .collect();
                if matching.is_empty() {
                    self.conflicts = true;
                    break;
                }
                for lease in matching {
                    if let Some(spec) = &desired {
                        if spec != &lease.spec {
                            self.conflicts = true;
                            break;
                        }
                    } else {
                        desired = Some(lease.spec.clone());
                    }
                }
                if self.conflicts {
                    break;
                }
            }
        }
        if self.conflicts {
            desired = None;
        }
        if ready && !uncertain && top.is_empty() {
            let since = self.empty_since.get_or_insert(now);
            if now.saturating_duration_since(*since) < Duration::from_millis(500)
                && let Some(active) = &self.active
                && self.leases.iter().any(|lease| lease.spec == active.spec)
            {
                desired = Some(active.spec.clone());
            }
        } else {
            self.empty_since = None;
        }
        let mut stored = backend.load()?;
        if stored.is_none()
            && let Some(active) = &self.active
        {
            // An unexpectedly lost journal must not turn our fake value into
            // the next baseline. Preserve the in-memory undo record first.
            backend.save(active)?;
            stored = Some(active.clone());
        }
        if let Some(journal) = stored {
            journal.validate()?;
            if journal.owner != owner && journal.boot_id == boot && backend.alive(journal.owner)? {
                bail!("another live companion owns the global recovery record");
            }
            if self.active.as_ref().map(|active| &active.spec) == desired.as_ref()
                && desired.as_ref() == Some(&journal.spec)
                && journal.owner == owner
                && journal.boot_id == boot
            {
                return Ok(());
            }
            self.active = None;
            recover(backend, &journal, boot)?;
        } else {
            self.active = None;
        }
        if let Some(spec) = desired {
            self.active = Some(activate(backend, &spec, owner, boot)?);
        }
        Ok(())
    }
}
