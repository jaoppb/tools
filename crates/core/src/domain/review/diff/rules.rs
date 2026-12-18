//! The per-lens rules: when a lens runs on a diff, and what in a later delta invalidates it.
//! The expressions are CEL over `diff`, `delta` and `round`; the adapter compiles and runs them.

use std::fmt;

/// What a new lens with no `invalidated_by` uses: any change since the last round invalidates it
/// (the conservative re-run).
const ANY_CHANGE: &str = "delta.files.size() > 0";

const CODE_OR_TEST: &str = r#"["code", "test"]"#;

/// One lens rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LensRule {
    /// The lens name.
    pub name: String,
    /// Whether the lens is hard: it always blocks the trivial path.
    pub hard: bool,
    /// The CEL expression over `diff` that activates the lens.
    pub when: String,
    /// The CEL expression over `delta` that invalidates an earlier round of the lens.
    pub invalidated_by: String,
}

/// One baseline rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaselineRule {
    /// The baseline name.
    pub name: String,
    /// The CEL expression over `diff` that selects the baseline.
    pub when: String,
    /// The CEL expression over `delta` that makes the baseline run again.
    pub invalidated_by: String,
}

/// A partial rule from `tools.toml`: only the parts it gives replace the built-in ones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RuleOverride {
    /// A replacement `when`.
    pub when: Option<String>,
    /// A replacement `invalidated_by`.
    pub invalidated_by: Option<String>,
    /// A replacement `hard` (lenses only).
    pub hard: Option<bool>,
}

/// Everything `[review]` of `tools.toml` overrides.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Overrides {
    /// `[review.lenses.<name>]`.
    pub lenses: Vec<(String, RuleOverride)>,
    /// `[review.baselines.<name>]`.
    pub baselines: Vec<(String, RuleOverride)>,
    /// `[review.kinds]`: kind and its globs.
    pub kinds: Vec<(String, Vec<String>)>,
}

/// Why overrides do not make rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverrideError {
    /// A lens or baseline that is not built in has no `when`.
    MissingWhen(String),
    /// A baseline has `hard`.
    BaselineHard(String),
}

impl fmt::Display for OverrideError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingWhen(name) => {
                write!(
                    formatter,
                    "[review] `{name}` is new and needs a `when` expression"
                )
            }
            Self::BaselineHard(name) => {
                write!(
                    formatter,
                    "[review.baselines.{name}]: `hard` applies to lenses only"
                )
            }
        }
    }
}

impl std::error::Error for OverrideError {}

/// The rules of one classification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    /// The lenses, in report order.
    pub lenses: Vec<LensRule>,
    /// The baselines, in report order.
    pub baselines: Vec<BaselineRule>,
}

fn lens(name: &str, hard: bool, when: &str, invalidated_by: &str) -> LensRule {
    LensRule {
        name: name.to_owned(),
        hard,
        when: when.to_owned(),
        invalidated_by: invalidated_by.to_owned(),
    }
}

fn baseline(name: &str, when: &str, invalidated_by: &str) -> BaselineRule {
    BaselineRule {
        name: name.to_owned(),
        when: when.to_owned(),
        invalidated_by: invalidated_by.to_owned(),
    }
}

impl Rules {
    /// The built-in rules.
    #[must_use]
    pub fn builtin() -> Self {
        let data = r#"f.path.matches("(^|/)(migrations?|schema|db)/") || f.path.endsWith(".sql")"#;
        let devops = r#"f.kind in ["workflow", "script"] || f.path.matches("(^|/)(Dockerfile[^/]*|docker-compose[^/]*|justfile|Makefile)$") || f.path.endsWith(".nix")"#;
        Self {
            lenses: vec![
                lens(
                    "security",
                    true,
                    r#"diff.files.exists(f, f.kind in ["manifest", "workflow"]) || diff.signals.pub_signature > 0"#,
                    r#"delta.files.exists(f, f.kind in ["manifest", "workflow"]) || delta.signals.pub_signature > 0"#,
                ),
                lens(
                    "testing",
                    false,
                    &format!("diff.files.exists(f, f.kind in {CODE_OR_TEST})"),
                    &format!("delta.files.exists(f, f.kind in {CODE_OR_TEST})"),
                ),
                lens(
                    "data",
                    false,
                    &format!("diff.files.exists(f, {data})"),
                    &format!("delta.files.exists(f, {data})"),
                ),
                lens(
                    "devops",
                    false,
                    &format!("diff.files.exists(f, {devops})"),
                    &format!("delta.files.exists(f, {devops})"),
                ),
                lens(
                    "api-docs",
                    false,
                    r#"diff.signals.pub_signature > 0 || diff.signals.md_heading > 0 || diff.files.exists(f, f.kind == "docs")"#,
                    r#"delta.signals.pub_signature > 0 || delta.signals.md_heading > 0 || delta.files.exists(f, f.kind == "docs")"#,
                ),
                lens(
                    "api-contract",
                    false,
                    "diff.signals.pub_signature > 0 || diff.signals.config_key > 0",
                    "delta.signals.pub_signature > 0 || delta.signals.config_key > 0",
                ),
            ],
            baselines: vec![
                baseline(
                    "code-quality",
                    r#"diff.files.exists(f, f.kind != "docs")"#,
                    r#"delta.files.exists(f, !(f.kind in ["test", "docs"]) && (f.pub_signature + f.fn_signature + f.config_key > 0 || f.status != "modified" || (f.kind in ["code", "script"] && f.added + f.removed > 0)))"#,
                ),
                baseline(
                    "docs-quality",
                    r#"diff.files.exists(f, f.kind == "docs")"#,
                    r#"delta.signals.md_heading > 0 || delta.files.exists(f, f.kind == "docs" && f.status != "modified")"#,
                ),
            ],
        }
    }

    /// The built-in rules with `overrides` applied: a named rule changes the parts it gives, a
    /// new name adds a rule.
    ///
    /// # Errors
    ///
    /// An [`OverrideError`] for a new rule without `when`, or `hard` on a baseline.
    pub fn with(mut self, overrides: &Overrides) -> Result<Self, OverrideError> {
        for (name, change) in &overrides.lenses {
            if let Some(rule) = self.lenses.iter_mut().find(|rule| &rule.name == name) {
                if let Some(when) = &change.when {
                    rule.when.clone_from(when);
                }
                if let Some(invalidated_by) = &change.invalidated_by {
                    rule.invalidated_by.clone_from(invalidated_by);
                }
                if let Some(hard) = change.hard {
                    rule.hard = hard;
                }
            } else {
                let when = change
                    .when
                    .as_deref()
                    .ok_or_else(|| OverrideError::MissingWhen(name.clone()))?;
                self.lenses.push(lens(
                    name,
                    change.hard.unwrap_or(false),
                    when,
                    change.invalidated_by.as_deref().unwrap_or(ANY_CHANGE),
                ));
            }
        }
        for (name, change) in &overrides.baselines {
            if change.hard.is_some() {
                return Err(OverrideError::BaselineHard(name.clone()));
            }
            if let Some(rule) = self.baselines.iter_mut().find(|rule| &rule.name == name) {
                if let Some(when) = &change.when {
                    rule.when.clone_from(when);
                }
                if let Some(invalidated_by) = &change.invalidated_by {
                    rule.invalidated_by.clone_from(invalidated_by);
                }
            } else {
                let when = change
                    .when
                    .as_deref()
                    .ok_or_else(|| OverrideError::MissingWhen(name.clone()))?;
                self.baselines.push(baseline(
                    name,
                    when,
                    change.invalidated_by.as_deref().unwrap_or(ANY_CHANGE),
                ));
            }
        }
        Ok(self)
    }
}
