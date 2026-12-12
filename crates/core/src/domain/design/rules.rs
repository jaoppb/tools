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
    ];
    if let Some(dir) = &design.lint.atoms_dir {
        rules.push(Rule {
            id: ATOMS_LOCATION,
            severity: severity(ATOMS_LOCATION, Severity::Warning),
            summary: "an atomic component declared outside the atoms directory",
            params: vec![("atoms_dir", Param::Text(dir.clone()))],
        });
    }
    Catalogue { version: 1, rules }
}

fn allowed_colors(tokens: Option<&TokenSet>) -> Vec<String> {
    let colors: BTreeSet<String> = tokens
        .into_iter()
        .flat_map(|set| set.groups.iter())
        .flat_map(|group| group.tokens.iter())
        .filter_map(|token| match &token.value {
            Value::Themed(values) => Some(values.values()),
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
