//! Evaluates declared `[[design.constraints]]` CEL expressions over numeric design tokens.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::panic::AssertUnwindSafe;

use cel::{Context, Value as CelValue};

use super::{CheckError, tokens};
use crate::domain::design::{Design, Finding, Severity, Token, TokenSet, Value};
use crate::workflow::{Expr, contain};

const VIOLATED_ID: &str = "design/constraint-violated";
const UNKNOWN_TOKEN_ID: &str = "design/constraint-unknown-token";

/// Evaluates all `[[design.constraints]]` against `tokens`, appending findings or returning
/// [`CheckError`] (exit 2) if an expression fails to compile, returns a non-boolean, or errors/panics
/// during evaluation.
pub(crate) fn check(
    design: &Design,
    token_set: &TokenSet,
    findings: &mut Vec<Finding>,
) -> Result<(), CheckError> {
    if design.constraints.is_empty() {
        return Ok(());
    }
    let by_key: BTreeMap<&str, &Token> = token_set
        .groups
        .iter()
        .flat_map(|group| group.tokens.iter())
        .map(|token| (token.key.as_str(), token))
        .collect();

    for (index, constraint) in design.constraints.iter().enumerate() {
        let origin = format!("constraint {index}");
        let expr =
            Expr::compile_constraint(&origin, &constraint.assert).map_err(|err| CheckError {
                findings: std::mem::take(findings),
                message: err.to_string(),
            })?;
        let keys = expr.token_keys();
        let Some(design_values) = resolve_design(index, keys, &by_key, design, findings) else {
            continue;
        };

        evaluate(
            index,
            &expr,
            &design_values,
            &constraint.message,
            None,
            design,
            findings,
        )?;

        for platform in design.platforms.keys() {
            if has_missing_platform(keys, &by_key, platform) {
                continue;
            }
            for theme in differs_themes(keys, &by_key, platform) {
                let values = resolve_platform_theme(keys, &by_key, &design_values, platform, theme);
                evaluate(
                    index,
                    &expr,
                    &values,
                    &constraint.message,
                    Some((platform.as_str(), theme)),
                    design,
                    findings,
                )?;
            }
        }
    }
    Ok(())
}

fn resolve_design<'a>(
    index: usize,
    keys: &'a BTreeSet<String>,
    by_key: &BTreeMap<&str, &Token>,
    design: &Design,
    findings: &mut Vec<Finding>,
) -> Option<BTreeMap<&'a str, f64>> {
    let severity = severity_of(design, UNKNOWN_TOKEN_ID);
    let mut values = BTreeMap::new();
    let mut ok = true;
    for key in keys {
        match by_key.get(key.as_str()) {
            None => {
                ok = false;
                findings.push(Finding {
                    id: UNKNOWN_TOKEN_ID,
                    severity,
                    file: design.tokens.clone(),
                    line: 1,
                    message: format!("constraint {index} references unknown token `{key}`"),
                    hint: "define the token in the token file or fix the key in [[design.constraints]]"
                        .to_owned(),
                });
            }
            Some(token) => match numeric_value(&token.value) {
                Some(number) => {
                    values.insert(key.as_str(), number);
                }
                None => {
                    ok = false;
                    findings.push(Finding {
                        id: UNKNOWN_TOKEN_ID,
                        severity,
                        file: design.tokens.clone(),
                        line: token.line,
                        message: format!("constraint {index} references non-numeric token `{key}`"),
                        hint: "constraints can only reference numeric tokens".to_owned(),
                    });
                }
            },
        }
    }
    ok.then_some(values)
}

fn numeric_value(value: &Value) -> Option<f64> {
    match value {
        Value::Number(Some(number), _) => Some(*number),
        Value::Number(None, _) | Value::Map(_) | Value::Other => None,
    }
}

fn has_missing_platform(
    keys: &BTreeSet<String>,
    by_key: &BTreeMap<&str, &Token>,
    platform: &str,
) -> bool {
    keys.iter().any(|key| {
        by_key
            .get(key.as_str())
            .and_then(|token| token.platforms.get(platform))
            .is_some_and(|mapping| mapping.status.as_deref() == Some("missing"))
    })
}

fn differs_themes<'a>(
    keys: &BTreeSet<String>,
    by_key: &'a BTreeMap<&str, &Token>,
    platform: &str,
) -> BTreeSet<&'a str> {
    let mut themes = BTreeSet::new();
    for key in keys {
        let Some(mapping) = by_key
            .get(key.as_str())
            .and_then(|token| token.platforms.get(platform))
        else {
            continue;
        };
        if mapping.status.as_deref() != Some("differs") {
            continue;
        }
        for (theme, code) in &mapping.code {
            if code.as_deref().and_then(tokens::leading_number).is_some() {
                themes.insert(theme.as_str());
            }
        }
    }
    themes
}

fn resolve_platform_theme<'a>(
    keys: &'a BTreeSet<String>,
    by_key: &BTreeMap<&str, &Token>,
    design_values: &BTreeMap<&'a str, f64>,
    platform: &str,
    theme: &str,
) -> BTreeMap<&'a str, f64> {
    keys.iter()
        .map(|key| {
            let override_val = by_key
                .get(key.as_str())
                .and_then(|token| token.platforms.get(platform))
                .filter(|mapping| mapping.status.as_deref() == Some("differs"))
                .and_then(|mapping| mapping.code.get(theme))
                .and_then(|code| code.as_deref())
                .and_then(tokens::leading_number);
            (
                key.as_str(),
                override_val.unwrap_or(design_values[key.as_str()]),
            )
        })
        .collect()
}

fn evaluate(
    index: usize,
    expr: &Expr,
    values: &BTreeMap<&str, f64>,
    message: &str,
    scope: Option<(&str, &str)>,
    design: &Design,
    findings: &mut Vec<Finding>,
) -> Result<(), CheckError> {
    let mut context = Context::default();
    let tokens_map: HashMap<String, CelValue> = values
        .iter()
        .map(|(k, v)| ((*k).to_owned(), CelValue::Float(*v)))
        .collect();
    context.add_variable_from_value("tokens", tokens_map);

    let outcome = contain(AssertUnwindSafe(|| expr.program().execute(&context)));
    match outcome {
        Ok(Ok(CelValue::Bool(true))) => Ok(()),
        Ok(Ok(CelValue::Bool(false))) => {
            let full_message = match scope {
                Some((platform, theme)) => {
                    format!("{message} (platform `{platform}`, theme `{theme}`)")
                }
                None => message.to_owned(),
            };
            findings.push(Finding {
                id: VIOLATED_ID,
                severity: severity_of(design, VIOLATED_ID),
                file: design.tokens.clone(),
                line: 1,
                message: full_message,
                hint: format!(
                    "fix the token values or update constraint: {}",
                    expr.source()
                ),
            });
            Ok(())
        }
        Ok(Ok(other)) => Err(CheckError {
            findings: std::mem::take(findings),
            message: format!("constraint {index} must evaluate to a boolean, got {other:?}"),
        }),
        Ok(Err(error)) => Err(CheckError {
            findings: std::mem::take(findings),
            message: format!("constraint {index} failed: {error}"),
        }),
        Err(panic_msg) => Err(CheckError {
            findings: std::mem::take(findings),
            message: format!("constraint {index} panicked: {panic_msg}"),
        }),
    }
}

fn severity_of(design: &Design, id: &'static str) -> Severity {
    design
        .severities
        .get(id)
        .copied()
        .unwrap_or(Severity::Error)
}
