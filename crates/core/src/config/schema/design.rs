//! The `[design]` table of `tools.toml`: the token file, the themes, the documents that must
//! describe the tokens, the platforms, and the parameters of the lint rules.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::domain::design::{
    Design, DesignError, ExtraGroup, GroupKind, Lint, Platform, Severity, Surfaces,
};

/// `[design]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignConfig {
    /// The DTCG token file.
    tokens: String,
    /// The themes every color token has a value for.
    themes: Vec<String>,
    /// Documents that must mention every token and gap.
    #[serde(default)]
    docs: Vec<String>,
    /// The product context file that must exist.
    #[serde(default)]
    product: Option<String>,
    /// Whether a token's design name must equal its key.
    #[serde(default = "yes")]
    name_matches_key: bool,
    /// Whether the token file must list a gap.
    #[serde(default = "yes")]
    require_gaps: bool,
    /// `[design.surfaces]`.
    #[serde(default)]
    surfaces: Option<SurfacesConfig>,
    /// `[design.groups.<name>]`.
    #[serde(default)]
    groups: BTreeMap<String, GroupConfig>,
    /// `[design.platforms.<name>]`.
    #[serde(default)]
    platforms: BTreeMap<String, PlatformConfig>,
    /// `[design.lint]`.
    #[serde(default)]
    lint: LintConfig,
    /// `[design.rules]`.
    #[serde(default)]
    rules: RulesConfig,
    /// `[design.adapters]`.
    #[serde(default)]
    adapters: AdaptersConfig,
    /// `[design.severity]`: a finding id and `error` or `warning`.
    #[serde(default)]
    severity: BTreeMap<String, SeverityConfig>,
}

const fn yes() -> bool {
    true
}

/// `[design.surfaces]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct SurfacesConfig {
    dir: String,
    #[serde(default)]
    required: Vec<String>,
    #[serde(default)]
    sections: Vec<String>,
    #[serde(default = "default_tokens_section")]
    tokens_section: String,
    #[serde(default = "default_not_designed")]
    not_designed: String,
}

fn default_tokens_section() -> String {
    "Tokens used".to_owned()
}

fn default_not_designed() -> String {
    "Not designed".to_owned()
}

/// `[design.groups.<name>]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupConfig {
    kind: GroupKindConfig,
    #[serde(default)]
    modes: Vec<String>,
    #[serde(default)]
    collection: Option<String>,
    #[serde(default)]
    required: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum GroupKindConfig {
    Color,
    Number,
}

/// `[design.platforms.<name>]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlatformConfig {
    #[serde(default)]
    css_files: Vec<String>,
    #[serde(default)]
    rust_files: Vec<String>,
}

/// `[design.lint]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct LintConfig {
    #[serde(default = "default_tap_target_min")]
    tap_target_min: u32,
    #[serde(default)]
    atoms_dir: Option<String>,
    #[serde(default)]
    theme_layer: Vec<String>,
    #[serde(default)]
    typography_layer: Vec<String>,
    #[serde(default = "default_body_font_min")]
    body_font_min: u32,
    #[serde(default)]
    severity: BTreeMap<String, SeverityConfig>,
}

/// `[design.rules]`: the opt-in rule groups.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesConfig {
    /// Preset names; the only one is `anti-patterns`.
    #[serde(default)]
    presets: Vec<String>,
}

const fn default_body_font_min() -> u32 {
    16
}

impl Default for LintConfig {
    fn default() -> Self {
        Self {
            tap_target_min: default_tap_target_min(),
            atoms_dir: None,
            theme_layer: Vec::new(),
            typography_layer: Vec::new(),
            body_font_min: default_body_font_min(),
            severity: BTreeMap::new(),
        }
    }
}

const fn default_tap_target_min() -> u32 {
    44
}

/// `[design.adapters]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct AdaptersConfig {
    #[serde(default)]
    rules_copies: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum SeverityConfig {
    Error,
    Warning,
}

impl From<SeverityConfig> for Severity {
    fn from(config: SeverityConfig) -> Self {
        match config {
            SeverityConfig::Error => Self::Error,
            SeverityConfig::Warning => Self::Warning,
        }
    }
}

fn severities(map: BTreeMap<String, SeverityConfig>) -> BTreeMap<String, Severity> {
    map.into_iter()
        .map(|(id, level)| (id, level.into()))
        .collect()
}

impl TryFrom<DesignConfig> for Design {
    type Error = DesignError;

    fn try_from(config: DesignConfig) -> Result<Self, DesignError> {
        if config.tokens.trim().is_empty() {
            return Err(DesignError::Empty("tokens"));
        }
        if config.themes.is_empty() {
            return Err(DesignError::Empty("themes"));
        }
        let builtin = ["color", "typography", "radius", "spacing", "effects"];
        let groups = config
            .groups
            .into_iter()
            .map(|(name, group)| {
                if builtin.contains(&name.as_str()) {
                    return Err(DesignError::BuiltinGroup(name));
                }
                Ok(ExtraGroup {
                    name,
                    kind: match group.kind {
                        GroupKindConfig::Color => GroupKind::Color,
                        GroupKindConfig::Number => GroupKind::Number,
                    },
                    modes: group.modes,
                    collection: group.collection,
                    required: group.required,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut anti_patterns = false;
        for preset in &config.rules.presets {
            match preset.as_str() {
                "anti-patterns" => anti_patterns = true,
                other => return Err(DesignError::UnknownPreset(other.to_owned())),
            }
        }
        Ok(Self {
            tokens: config.tokens,
            themes: config.themes,
            docs: config.docs,
            product: config.product,
            surfaces: config.surfaces.map(|surfaces| Surfaces {
                dir: surfaces.dir,
                required: surfaces.required,
                sections: surfaces.sections,
                tokens_section: surfaces.tokens_section,
                not_designed: surfaces.not_designed,
            }),
            groups,
            platforms: config
                .platforms
                .into_iter()
                .map(|(name, platform)| {
                    (
                        name,
                        Platform {
                            css_files: platform.css_files,
                            rust_files: platform.rust_files,
                        },
                    )
                })
                .collect(),
            name_matches_key: config.name_matches_key,
            require_gaps: config.require_gaps,
            lint: Lint {
                tap_target_min: config.lint.tap_target_min,
                atoms_dir: config.lint.atoms_dir,
                theme_layer: config.lint.theme_layer,
                typography_layer: config.lint.typography_layer,
                body_font_min: config.lint.body_font_min,
                anti_patterns,
                severities: severities(config.lint.severity),
            },
            rules_copies: config.adapters.rules_copies,
            severities: severities(config.severity),
        })
    }
}
