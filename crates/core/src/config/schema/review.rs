//! The `[review]` table of `tools.toml`: file kinds, lens rules and baseline rules that replace
//! or extend the built-in ones of `tools review diff classify`.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::domain::review::diff::{Overrides, RuleOverride};

/// `[review]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewConfig {
    /// `[review.kinds]`: a kind and the globs that name it, tried before the built-in kinds.
    #[serde(default)]
    kinds: BTreeMap<String, Vec<String>>,
    /// `[review.lenses.<name>]`.
    #[serde(default)]
    lenses: BTreeMap<String, RuleConfig>,
    /// `[review.baselines.<name>]`.
    #[serde(default)]
    baselines: BTreeMap<String, RuleConfig>,
}

/// One `[review.lenses.<name>]` or `[review.baselines.<name>]` table.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleConfig {
    /// A CEL expression over `diff` that activates it.
    #[serde(default)]
    when: Option<String>,
    /// A CEL expression over `delta` that invalidates an earlier round.
    #[serde(default)]
    invalidated_by: Option<String>,
    /// Whether the lens always blocks the trivial path (lenses only).
    #[serde(default)]
    hard: Option<bool>,
}

impl From<&RuleConfig> for RuleOverride {
    fn from(config: &RuleConfig) -> Self {
        Self {
            when: config.when.clone(),
            invalidated_by: config.invalidated_by.clone(),
            hard: config.hard,
        }
    }
}

impl From<&ReviewConfig> for Overrides {
    fn from(config: &ReviewConfig) -> Self {
        let rules = |map: &BTreeMap<String, RuleConfig>| {
            map.iter()
                .map(|(name, rule)| (name.clone(), RuleOverride::from(rule)))
                .collect()
        };
        Self {
            lenses: rules(&config.lenses),
            baselines: rules(&config.baselines),
            kinds: config
                .kinds
                .iter()
                .map(|(kind, globs)| (kind.clone(), globs.clone()))
                .collect(),
        }
    }
}
