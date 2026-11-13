//! One immutable input view per live application generation, including an unmodified view.
use crate::{
    config::{Config, MergedAppConfig},
    identity::{self, Binding},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

pub const MAX_SNAPSHOT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub package: String,
    pub user: u32,
    pub uid: u32,
}
impl Target {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            identity::valid_package(&self.package)
                && self.user <= 21473
                && self.uid <= i32::MAX as u32
                && self.uid / 100_000 == self.user
                && (10_000..99_000).contains(&(self.uid % 100_000)),
            "unsupported application identity"
        );
        Ok(())
    }
    pub fn key(&self) -> String {
        format!("{}@{}", self.package, self.user)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InactiveReason {
    ExistingProcesses,
    NotSelected,
    Unbound,
    ConfigurationUnavailable,
    IdentityUnavailable,
    InvalidProfile,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub target: Target,
    pub revision: Option<String>,
    pub binding: Option<Binding>,
    pub merged: Option<MergedAppConfig>,
    pub debug: bool,
    pub template_conflicts: usize,
    pub inactive: Option<InactiveReason>,
}
impl Snapshot {
    pub fn inactive(target: Target, reason: InactiveReason) -> Self {
        Self {
            target,
            revision: None,
            binding: None,
            merged: None,
            debug: false,
            template_conflicts: 0,
            inactive: Some(reason),
        }
    }
    pub fn select(config: &Config, target: &Target) -> Self {
        let key = target.key();
        let Some(merged) = config
            .get_merged_config(&key)
            .or_else(|| config.get_merged_config(&target.package))
        else {
            return Self::inactive(target.clone(), InactiveReason::NotSelected);
        };
        let (Some(revision), Some(binding)) = (&config.revision, config.bindings.get(&key)) else {
            return Self::inactive(target.clone(), InactiveReason::Unbound);
        };
        let selected = Self {
            target: target.clone(),
            revision: Some(revision.clone()),
            binding: Some(binding.clone()),
            merged: Some(merged),
            debug: config.debug,
            template_conflicts: config.conflicting_templates_for_package(&key).len().max(
                config
                    .conflicting_templates_for_package(&target.package)
                    .len(),
            ),
            inactive: None,
        };
        if selected.validate(target).is_err() {
            return Self::inactive(target.clone(), InactiveReason::InvalidProfile);
        }
        selected
    }
    pub fn validate(&self, target: &Target) -> Result<()> {
        target.validate()?;
        ensure!(self.target == *target, "snapshot target mismatch");
        match (&self.merged, &self.binding, &self.revision, self.inactive) {
            (Some(merged), Some(binding), Some(revision), None) => {
                ensure!(
                    identity::valid_revision(revision) && binding.uid == target.uid,
                    "invalid snapshot revision or UID"
                );
                binding.validate(target.user)?;
                merged.runtime.validate().map_err(anyhow::Error::msg)?;
                let (props, _) = Config::build_merged_property_map_with_explicit(merged);
                crate::build_values::sdk_int(&props).map_err(anyhow::Error::msg)?;
            }
            (None, None, None, Some(_)) => {
                ensure!(
                    !self.debug && self.template_conflicts == 0,
                    "invalid inactive snapshot diagnostics"
                )
            }
            _ => anyhow::bail!("inconsistent snapshot state"),
        }
        ensure!(
            serde_json::to_vec(self)?.len() <= MAX_SNAPSHOT_BYTES,
            "snapshot too large"
        );
        Ok(())
    }
}
