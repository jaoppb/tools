//! The `[architecture]` table of `tools.toml`: where the structural Rust checks look and what
//! they enforce.

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::domain::architecture::settings::{Layers, Limits, Scan};
use crate::domain::architecture::{Architecture, ArchitectureError, Glob, Layer};

/// `[architecture]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureConfig {
    /// Directories searched for Rust files and `Cargo.toml`, default `["crates", "tests"]`.
    #[serde(default = "default_roots")]
    roots: Vec<String>,
    /// Directory names never entered, default `["target", "fixtures", "node_modules"]`.
    #[serde(default = "default_skip_dirs")]
    skip_dirs: Vec<String>,
    /// Globs of the files the shape rules apply to, default `["crates/*/src/**"]`.
    #[serde(default = "default_production")]
    production: Vec<String>,
    /// The most fields a struct may have, default 4.
    #[serde(default = "default_max_fields")]
    max_fields: usize,
    /// The most lines a Rust file may have, default 250.
    #[serde(default = "default_max_file_lines")]
    max_file_lines: usize,
    /// Struct name endings that are rejected.
    #[serde(default = "default_bag_suffixes")]
    bag_suffixes: Vec<String>,
    /// Layers whose multi-field structs may hold no primitive and no mixed-in collection.
    #[serde(default)]
    modelled_layers: Vec<String>,
    /// Layers whose serde-derived structs may keep public fields.
    #[serde(default)]
    wire_layers: Vec<String>,
    /// Rules switched off, by name.
    #[serde(default)]
    disable: Vec<String>,
    /// `[[architecture.layers]]`, the first layer holding a path wins.
    #[serde(default)]
    layers: Vec<LayerConfig>,
}

/// `[[architecture.layers]]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayerConfig {
    name: String,
    paths: Vec<String>,
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn default_roots() -> Vec<String> {
    strings(&["crates", "tests"])
}

fn default_skip_dirs() -> Vec<String> {
    strings(&["target", "fixtures", "node_modules"])
}

fn default_production() -> Vec<String> {
    strings(&["crates/*/src/**"])
}

const fn default_max_fields() -> usize {
    4
}

const fn default_max_file_lines() -> usize {
    250
}

fn default_bag_suffixes() -> Vec<String> {
    strings(&["Args", "Params", "Dto", "Data", "Info", "Bag"])
}

impl TryFrom<ArchitectureConfig> for Architecture {
    type Error = ArchitectureError;

    fn try_from(config: ArchitectureConfig) -> Result<Self, Self::Error> {
        let scan = Scan {
            roots: config.roots,
            skip_dirs: config.skip_dirs,
            production: config
                .production
                .iter()
                .map(|glob| Glob::new(glob))
                .collect(),
        };
        let limits = Limits {
            max_fields: config.max_fields,
            max_file_lines: config.max_file_lines,
            bag_suffixes: config.bag_suffixes,
        };
        let layers = Layers {
            all: config
                .layers
                .iter()
                .map(|layer| Layer::new(layer.name.clone(), &layer.paths))
                .collect(),
            modelled: config.modelled_layers.into_iter().collect::<BTreeSet<_>>(),
            wire: config.wire_layers.into_iter().collect::<BTreeSet<_>>(),
        };
        Self::new(scan, limits, layers, &config.disable)
    }
}
