//! The resolved rule catalogue (`tools design rules`): the lint rules the adapters implement,
//! with the severity and parameters the configuration gives them.

use std::collections::BTreeSet;

use super::{Design, Finding, Severity, TokenSet, Value};

/// A rule parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Param {
    /// A whole number.
    Number(u32),
    /// A text.
    Text(String),
    /// A list of texts.
    List(Vec<String>),
}

/// One lint rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// The stable id the adapters report under.
    pub id: &'static str,
    /// What the adapters report it as.
    pub severity: Severity,
    /// What it flags.
    pub summary: &'static str,
    /// Its parameters, by name.
    pub params: Vec<(&'static str, Param)>,
}

/// The catalogue the adapters consume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalogue {
    /// Bumped when the shape of the catalogue changes.
    pub version: u32,
    /// The rules, in a fixed order.
    pub rules: Vec<Rule>,
}

/// The id of the rule that flags a color literal outside the theme layer.
pub const NO_RAW_COLOR: &str = "design/no-raw-color";
/// The id of the rule that flags an interactive target below the minimum size.
pub const TAP_TARGET_MIN: &str = "design/tap-target-min";
/// The id of the rule that flags an atomic component outside the atoms directory.
pub const ATOMS_LOCATION: &str = "design/atoms-location";

/// The id of the rule that flags a font literal outside the typography layer.
pub const NO_INLINE_TEXT_STYLE: &str = "design/no-inline-text-style";
/// The id of the rule that flags a click handler on a non-interactive element.
pub const MISSING_SEMANTICS: &str = "design/missing-semantics";
/// The id of the anti-pattern rule that flags gradient-filled text.
pub const NO_GRADIENT_TEXT: &str = "design/no-gradient-text";
/// The id of the anti-pattern rule that flags a thick one-sided accent border.
pub const NO_SIDE_STRIPE_BORDER: &str = "design/no-side-stripe-border";
/// The id of the anti-pattern rule that flags bounce and elastic easing.
pub const NO_BOUNCE_EASING: &str = "design/no-bounce-easing";
/// The id of the anti-pattern rule that flags pure black or white surfaces.
pub const NO_PURE_SURFACE: &str = "design/no-pure-surface";
/// The id of the anti-pattern rule that flags body text below the minimum size.
pub const MIN_BODY_FONT_SIZE: &str = "design/min-body-font-size";

/// Resolves the catalogue for `design`; the allowed colors come from the token values.
#[must_use]
pub fn catalogue(design: &Design, tokens: Option<&TokenSet>) -> Catalogue {
    let severity =
        |id: &str, default: Severity| design.lint.severities.get(id).copied().unwrap_or(default);
    let mut rules = vec![
        Rule {
            id: NO_RAW_COLOR,
            severity: severity(NO_RAW_COLOR, Severity::Error),
            summary: "a color literal that is not a design token value",
            params: vec![
                ("allowed_colors", Param::List(allowed_colors(tokens))),
                ("theme_layer", Param::List(design.lint.theme_layer.clone())),
            ],
        },
        Rule {
            id: TAP_TARGET_MIN,
            severity: severity(TAP_TARGET_MIN, Severity::Error),
            summary: "an interactive target smaller than the minimum",
            params: vec![("min", Param::Number(design.lint.tap_target_min))],
        },
        Rule {
            id: NO_INLINE_TEXT_STYLE,
            severity: severity(NO_INLINE_TEXT_STYLE, Severity::Error),
            summary: "a font-size, font-family or font-weight literal outside the typography layer",
            params: vec![(
                "typography_layer",
                Param::List(design.lint.typography_layer.clone()),
            )],
        },
        Rule {
            id: MISSING_SEMANTICS,
            severity: severity(MISSING_SEMANTICS, Severity::Error),
            summary: "a click handler on a non-interactive element with no role and no accessible name",
            params: vec![],
        },
    ];
    if let Some(dir) = &design.lint.atoms_dir {
        rules.push(Rule {
            id: ATOMS_LOCATION,
            severity: severity(ATOMS_LOCATION, Severity::Warning),
            summary: "a raw button, input, select or textarea outside the atoms directory",
            params: vec![("atoms_dir", Param::Text(dir.clone()))],
        });
    }
    if design.lint.anti_patterns {
        let warn = |id: &'static str, summary: &'static str, params| Rule {
            id,
            severity: severity(id, Severity::Warning),
            summary,
            params,
        };
        rules.extend([
            warn(NO_GRADIENT_TEXT, "text filled with a gradient", vec![]),
            warn(
                NO_SIDE_STRIPE_BORDER,
                "a colored border on one side of a card as decoration",
                vec![],
            ),
            warn(NO_BOUNCE_EASING, "bounce or elastic easing", vec![]),
            warn(
                NO_PURE_SURFACE,
                "a pure #000 or #fff surface instead of a token",
                vec![],
            ),
            warn(
                MIN_BODY_FONT_SIZE,
                "body text below the minimum size",
                vec![("min", Param::Number(design.lint.body_font_min))],
            ),
        ]);
    }
    Catalogue { version: 1, rules }
}

fn allowed_colors(tokens: Option<&TokenSet>) -> Vec<String> {
    let colors: BTreeSet<String> = tokens
        .into_iter()
        .flat_map(|set| set.groups.iter())
        .flat_map(|group| group.tokens.iter())
        .filter_map(|token| match &token.value {
            Value::Map(values) => Some(values.values()),
            _ => None,
        })
        .flatten()
        .filter(|value| super::check::is_hex(value))
        .cloned()
        .collect();
    colors.into_iter().collect()
}

/// A finding that the checked-in copy at `file` is not the current catalogue.
pub(super) fn stale_copy(file: &str, missing: bool, severity: Severity) -> Finding {
    Finding {
        id: "design/rules-copy-stale",
        severity,
        file: file.to_owned(),
        line: 1,
        message: if missing {
            "the checked-in copy of the rule catalogue does not exist".to_owned()
        } else {
            "the checked-in copy of the rule catalogue is stale".to_owned()
        },
        hint: format!("run `tools design rules --format json > {file}`"),
    }
}
