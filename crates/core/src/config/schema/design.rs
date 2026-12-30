//! The `[design]` table of `tools.toml`: the token file, the themes, the documents that must
//! describe the tokens, the platforms, and the parameters of the lint rules.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::domain::design::{
    ComposeOptions, Constraint, Design, DesignError, ExtraGroup, Extract, ExtractThemes, Extractor,
    GroupKind, Lint, Output, OutputKind, Platform, Severity, Surfaces, compose,
};
use crate::workflow::Expr;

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
    /// `[[design.constraints]]`.
    #[serde(default)]
    constraints: Vec<ConstraintConfig>,
    /// `[design.severity]`: a finding id and `error` or `warning`.
    #[serde(default)]
    severity: BTreeMap<String, SeverityConfig>,
}

/// `[[design.constraints]]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConstraintConfig {
    assert: String,
    message: String,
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
    #[serde(default)]
    lint_files: Vec<String>,
    #[serde(default)]
    extract: Option<ExtractConfig>,
    #[serde(default)]
    outputs: Vec<OutputConfig>,
}

/// `[[design.platforms.<name>.outputs]]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct OutputConfig {
    path: String,
    #[serde(default)]
    template: Option<String>,
    #[serde(default)]
    emitter: Option<String>,
    #[serde(default)]
    package: Option<String>,
    #[serde(default)]
    typography_name: Option<String>,
    #[serde(default)]
    color_schemes: BTreeMap<String, String>,
}

/// `[design.platforms.<name>.extract]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtractConfig {
    extractor: String,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    pattern: Option<String>,
    #[serde(default)]
    themes: BTreeMap<String, ThemeSourceConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum ThemeSourceConfig {
    Selector(String),
    Files(Vec<String>),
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
        let mut seen_output_paths = BTreeSet::new();
        let platforms = config
            .platforms
            .into_iter()
            .map(|(name, platform)| {
                let extract = platform
                    .extract
                    .map(|extract| validate_extract(&name, extract))
                    .transpose()?;
                let outputs = validate_outputs(&name, platform.outputs, &mut seen_output_paths)?;
                Ok((
                    name,
                    Platform {
                        css_files: platform.css_files,
                        rust_files: platform.rust_files,
                        lint_files: platform.lint_files,
                        extract,
                        outputs,
                    },
                ))
            })
            .collect::<Result<BTreeMap<_, _>, DesignError>>()?;
        let constraints = config
            .constraints
            .into_iter()
            .enumerate()
            .map(|(index, constraint)| validate_constraint(index, constraint))
            .collect::<Result<Vec<_>, DesignError>>()?;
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
            platforms,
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
            constraints,
            severities: severities(config.severity),
        })
    }
}

fn validate_constraint(
    index: usize,
    constraint: ConstraintConfig,
) -> Result<Constraint, DesignError> {
    let invalid = |reason: String| DesignError::InvalidConstraint { index, reason };
    if constraint.assert.trim().is_empty() {
        return Err(invalid("`assert` must not be empty".to_owned()));
    }
    if constraint.message.trim().is_empty() {
        return Err(invalid("`message` must not be empty".to_owned()));
    }
    let origin = format!("constraint {index}");
    Expr::compile_constraint(&origin, &constraint.assert)
        .map_err(|err| invalid(err.to_string()))?;
    Ok(Constraint {
        assert: constraint.assert,
        message: constraint.message,
    })
}

fn validate_outputs(
    platform: &str,
    outputs: Vec<OutputConfig>,
    seen_paths: &mut BTreeSet<String>,
) -> Result<Vec<Output>, DesignError> {
    let invalid = |reason: &str| DesignError::InvalidOutput {
        platform: platform.to_owned(),
        reason: reason.to_owned(),
    };
    outputs
        .into_iter()
        .map(|output| {
            if output.path.trim().is_empty() {
                return Err(invalid("`path` must not be empty"));
            }
            if !seen_paths.insert(output.path.clone()) {
                return Err(DesignError::DuplicateOutputPath { path: output.path });
            }
            let kind = match (output.template, output.emitter) {
                (Some(_), Some(_)) => {
                    return Err(invalid(
                        "`template` and `emitter` are mutually exclusive; set only one",
                    ));
                }
                (None, None) => {
                    return Err(invalid("either `template` or `emitter` must be set"));
                }
                (Some(template), None) => {
                    if template.trim().is_empty() {
                        return Err(invalid("`template` must not be empty"));
                    }
                    if output.package.is_some()
                        || output.typography_name.is_some()
                        || !output.color_schemes.is_empty()
                    {
                        return Err(invalid(
                            "`package`, `typography_name`, and `color_schemes` are only valid with `emitter = \"compose\"`",
                        ));
                    }
                    OutputKind::Template(template)
                }
                (None, Some(emitter)) => {
                    if emitter.trim().is_empty() {
                        return Err(invalid("`emitter` must not be empty"));
                    }
                    if emitter != "compose" {
                        return Err(DesignError::UnknownEmitter {
                            platform: platform.to_owned(),
                            emitter,
                        });
                    }
                    let Some(package) = output.package.filter(|p| !p.trim().is_empty()) else {
                        return Err(invalid("`package` is required when `emitter = \"compose\"`"));
                    };
                    if !compose::is_kotlin_package(&package) {
                        return Err(invalid(&format!(
                            "`package` `{package}` is not a valid Kotlin package name"
                        )));
                    }
                    let typography_name = output
                        .typography_name
                        .unwrap_or_else(|| "AppTypography".to_owned());
                    if !compose::is_kotlin_identifier(&typography_name) {
                        return Err(invalid(&format!(
                            "`typography_name` `{typography_name}` is not a valid Kotlin identifier"
                        )));
                    }
                    for (theme, var_name) in &output.color_schemes {
                        if theme.trim().is_empty() {
                            return Err(invalid("`color_schemes` theme key must not be empty"));
                        }
                        if !compose::is_kotlin_identifier(var_name) {
                            return Err(invalid(&format!(
                                "`color_schemes.{theme}` `{var_name}` is not a valid Kotlin identifier"
                            )));
                        }
                    }
                    OutputKind::Compose(ComposeOptions {
                        package,
                        typography_name,
                        color_schemes: output.color_schemes,
                    })
                }
            };
            Ok(Output {
                path: output.path,
                kind,
            })
        })
        .collect()
}

fn validate_extract(platform: &str, config: ExtractConfig) -> Result<Extract, DesignError> {
    let invalid = |reason: &str| DesignError::InvalidExtract {
        platform: platform.to_owned(),
        reason: reason.to_owned(),
    };
    match config.extractor.as_str() {
        "css-custom-properties" => {
            if config.pattern.is_some() {
                return Err(invalid(
                    "`pattern` is forbidden when extractor is `css-custom-properties`",
                ));
            }
            if config.files.is_empty() {
                return Err(invalid(
                    "`files` must be non-empty when extractor is `css-custom-properties`",
                ));
            }
            if config.themes.is_empty() {
                return Err(invalid(
                    "`themes` must map each compared theme to a non-empty CSS selector",
                ));
            }
            let mut selectors = BTreeMap::new();
            for (theme, source) in config.themes {
                let ThemeSourceConfig::Selector(selector) = source else {
                    return Err(invalid(
                        "`themes` entries must be selector strings for `css-custom-properties`",
                    ));
                };
                if selector.trim().is_empty() {
                    return Err(invalid(&format!(
                        "selector for theme `{theme}` must not be empty"
                    )));
                }
                selectors.insert(theme, selector);
            }
            Ok(Extract {
                extractor: Extractor::CssCustomProperties,
                files: config.files,
                pattern: None,
                themes: ExtractThemes::Selectors(selectors),
            })
        }
        "pattern" => {
            let Some(pattern) = config.pattern.filter(|p| !p.is_empty()) else {
                return Err(invalid("`pattern` is required when extractor is `pattern`"));
            };
            let regex =
                regex::Regex::new(&pattern).map_err(|error| DesignError::InvalidPattern {
                    platform: platform.to_owned(),
                    reason: error.to_string(),
                })?;
            let has_name = regex.capture_names().flatten().any(|name| name == "name");
            let has_value = regex.capture_names().flatten().any(|name| name == "value");
            if !has_name || !has_value {
                return Err(invalid(
                    "`pattern` must define `name` and `value` named capture groups",
                ));
            }
            let has_theme = regex.capture_names().flatten().any(|name| name == "theme");
            let themes = if has_theme {
                if config.files.is_empty() {
                    return Err(invalid(
                        "`files` must be non-empty when `pattern` defines a `theme` capture group",
                    ));
                }
                if !config.themes.is_empty() {
                    return Err(invalid(
                        "`themes` must be omitted or empty when `pattern` defines a `theme` capture group",
                    ));
                }
                ExtractThemes::Capture
            } else {
                if !config.files.is_empty() {
                    return Err(invalid(
                        "`files` must be empty when `pattern` uses per-theme file lists in `themes`",
                    ));
                }
                if config.themes.is_empty() {
                    return Err(invalid(
                        "`themes` must map each compared theme to a non-empty file list when `pattern` has no `theme` capture group",
                    ));
                }
                let mut files_by_theme = BTreeMap::new();
                for (theme, source) in config.themes {
                    let ThemeSourceConfig::Files(paths) = source else {
                        return Err(invalid("`themes` entries must be file lists for `pattern`"));
                    };
                    if paths.is_empty() {
                        return Err(invalid(&format!(
                            "file list for theme `{theme}` must not be empty"
                        )));
                    }
                    files_by_theme.insert(theme, paths);
                }
                ExtractThemes::Files(files_by_theme)
            };
            Ok(Extract {
                extractor: Extractor::Pattern,
                files: config.files,
                pattern: Some(pattern),
                themes,
            })
        }
        other => Err(DesignError::UnknownExtractor {
            platform: platform.to_owned(),
            extractor: other.to_owned(),
        }),
    }
}
