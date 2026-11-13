//! Platform-independent ownership rules shared by the companion and regression tests.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionSpec {
    pub props: HashMap<String, String>,
    pub delete_props: Vec<String>,
    pub density: Option<u32>,
}

impl SessionSpec {
    pub fn new(
        props: HashMap<String, String>,
        mut delete_props: Vec<String>,
        density: Option<u32>,
    ) -> Self {
        delete_props.sort_unstable();
        delete_props.dedup();
        Self {
            props,
            delete_props,
            density,
        }
    }
}

/// None is a meaningful *original density* (reset), not evidence of ownership.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DensityBackup {
    Unmanaged,
    Managed(Option<u32>),
}

impl DensityBackup {
    pub fn capture<E>(
        requested: Option<u32>,
        read: impl FnOnce() -> Result<Option<u32>, E>,
    ) -> Result<Self, E> {
        if requested.is_some() {
            read().map(Self::Managed)
        } else {
            Ok(Self::Unmanaged)
        }
    }

    pub fn restore<E>(&self, write: impl FnOnce(Option<u32>) -> Result<(), E>) -> Result<(), E> {
        match self {
            Self::Unmanaged => Ok(()),
            Self::Managed(original) => write(*original),
        }
    }
}
