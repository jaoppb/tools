//! The `tools.toml` schema of repository settings, labels, milestones, the Project, `[actions]`,
//! `[release]` and `[design]`.
//!
//! These types own every serde attribute of that part of the file (strict tables, defaults,
//! aliases, spelling of the enums). The domain types in [`crate::domain::repo`] know nothing about
//! TOML; each DTO here maps into its domain counterpart through one `From` (or `TryFrom`) impl, and
//! `Config::spec_for`, `Config::actions` and `Config::release` are the only callers.

mod actions;
mod architecture;
mod design;
mod labels;
mod milestones;
mod project;
mod release;
#[cfg(feature = "review")]
mod review;
mod rulesets;
mod settings;

pub use actions::ActionsConfig;
pub use architecture::ArchitectureConfig;
pub use design::DesignConfig;
pub use labels::{LabelsConfig, LabelsOverlayConfig};
pub use milestones::{MilestonesConfig, MilestonesOverlayConfig};
pub use project::ProjectConfig;
pub use release::ReleaseConfig;
#[cfg(feature = "review")]
pub use review::ReviewConfig;
pub use rulesets::{RulesetsConfig, RulesetsOverlayConfig};
pub use settings::RepositorySettingsConfig;

use crate::domain::repo::Unmanaged;
use serde::Deserialize;

/// What to do with remote items that `tools.toml` does not declare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnmanagedConfig {
    /// Say nothing.
    Ignore,
    /// Name the item in the output; the run still succeeds.
    Warn,
    /// Name the item in the output; the run fails.
    Error,
    /// Delete the item on `sync`.
    Prune,
}

impl From<UnmanagedConfig> for Unmanaged {
    fn from(config: UnmanagedConfig) -> Self {
        match config {
            UnmanagedConfig::Ignore => Self::Ignore,
            UnmanagedConfig::Warn => Self::Warn,
            UnmanagedConfig::Error => Self::Error,
            UnmanagedConfig::Prune => Self::Prune,
        }
    }
}

const fn default_labels() -> UnmanagedConfig {
    UnmanagedConfig::Warn
}

const fn default_milestones() -> UnmanagedConfig {
    UnmanagedConfig::Error
}

const fn default_rulesets() -> UnmanagedConfig {
    UnmanagedConfig::Warn
}
