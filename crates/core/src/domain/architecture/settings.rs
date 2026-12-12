//! The validated `[architecture]` settings.

use std::collections::BTreeSet;

use super::glob::Glob;
use super::report::Rule;

/// A named group of paths, such as `domain` or `adapters`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    name: String,
    paths: Vec<Glob>,
}

impl Layer {
    /// The layer `name` holding every path that matches one of `paths`.
    #[must_use]
    pub fn new(name: impl Into<String>, paths: &[String]) -> Self {
        Self {
            name: name.into(),
            paths: paths.iter().map(|path| Glob::new(path)).collect(),
        }
    }

    /// The layer's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    fn holds(&self, path: &str) -> bool {
        self.paths.iter().any(|glob| glob.matches(path))
    }
}

/// Why `[architecture]` is invalid.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ArchitectureError {
    /// `disable` names a rule that does not exist.
    #[error("unknown rule `{name}` in `disable`")]
    UnknownRule {
        /// The name written.
        name: String,
    },
    /// `modelled_layers` or `wire_layers` names a layer that is not declared.
    #[error("`{key}` names the undeclared layer `{name}`")]
    UnknownLayer {
        /// The key that names it.
        key: &'static str,
        /// The layer written.
        name: String,
    },
    /// Two layers share a name.
    #[error("the layer `{name}` is declared twice")]
    DuplicateLayer {
        /// The repeated name.
        name: String,
    },
}

/// What a repository asks the structural checks to enforce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Architecture {
    pub(crate) scan: Scan,
    pub(crate) limits: Limits,
    pub(crate) layers: Layers,
    pub(crate) disabled: BTreeSet<Rule>,
}

/// Where the checks look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    pub(crate) roots: Vec<String>,
    pub(crate) skip_dirs: Vec<String>,
    pub(crate) production: Vec<Glob>,
}

/// The numeric limits and the banned name endings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    pub(crate) max_fields: usize,
    pub(crate) max_file_lines: usize,
    pub(crate) bag_suffixes: Vec<String>,
}

/// The layers and which of them the field rules treat specially.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layers {
    pub(crate) all: Vec<Layer>,
    pub(crate) modelled: BTreeSet<String>,
    pub(crate) wire: BTreeSet<String>,
}

impl Architecture {
    /// Settings from validated parts.
    ///
    /// # Errors
    ///
    /// [`ArchitectureError`] for an unknown rule, an undeclared or repeated layer.
    pub fn new(
        scan: Scan,
        limits: Limits,
        layers: Layers,
        disable: &[String],
    ) -> Result<Self, ArchitectureError> {
        let mut disabled = BTreeSet::new();
        for name in disable {
            let rule = Rule::from_name(name)
                .ok_or_else(|| ArchitectureError::UnknownRule { name: name.clone() })?;
            disabled.insert(rule);
        }
        let mut seen = BTreeSet::new();
        for layer in &layers.all {
            if !seen.insert(layer.name()) {
                return Err(ArchitectureError::DuplicateLayer {
                    name: layer.name().to_owned(),
                });
            }
        }
        for (key, names) in [
            ("modelled_layers", &layers.modelled),
            ("wire_layers", &layers.wire),
        ] {
            if let Some(name) = names.iter().find(|name| !seen.contains(name.as_str())) {
                return Err(ArchitectureError::UnknownLayer {
                    key,
                    name: name.clone(),
                });
            }
        }
        Ok(Self {
            scan,
            limits,
            layers,
            disabled,
        })
    }

    /// The directories, relative to the root, searched for Rust files and manifests.
    #[must_use]
    pub fn roots(&self) -> &[String] {
        &self.scan.roots
    }

    /// Directory names never entered.
    #[must_use]
    pub fn skip_dirs(&self) -> &[String] {
        &self.scan.skip_dirs
    }

    /// The most fields a struct may have.
    #[must_use]
    pub const fn max_fields(&self) -> usize {
        self.limits.max_fields
    }

    /// The most lines a Rust file may have.
    #[must_use]
    pub const fn max_file_lines(&self) -> usize {
        self.limits.max_file_lines
    }

    /// The struct name endings that are rejected.
    #[must_use]
    pub fn bag_suffixes(&self) -> &[String] {
        &self.limits.bag_suffixes
    }

    /// Whether `rule` runs.
    #[must_use]
    pub fn enabled(&self, rule: Rule) -> bool {
        !self.disabled.contains(&rule)
    }

    /// Whether the shape rules apply to the file at `path`.
    #[must_use]
    pub fn is_production(&self, path: &str) -> bool {
        self.scan.production.iter().any(|glob| glob.matches(path))
    }

    /// The first layer holding `path`.
    #[must_use]
    pub fn layer_of(&self, path: &str) -> Option<&str> {
        self.layers
            .all
            .iter()
            .find(|layer| layer.holds(path))
            .map(Layer::name)
    }

    /// Whether the primitive and collection rules apply to the layer of `path`.
    #[must_use]
    pub fn is_modelled(&self, path: &str) -> bool {
        self.layer_of(path)
            .is_some_and(|name| self.layers.modelled.contains(name))
    }

    /// Whether serde-derived structs of the layer of `path` may have public fields.
    #[must_use]
    pub fn exempts_wire_structs(&self, path: &str) -> bool {
        self.layer_of(path)
            .is_some_and(|name| self.layers.wire.contains(name))
    }
}
