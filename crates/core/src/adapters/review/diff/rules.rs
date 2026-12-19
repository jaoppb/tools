//! Compiles the lens rules as CEL and runs them over the facts of a range.

use std::collections::{BTreeSet, HashMap};
use std::panic::AssertUnwindSafe;

use cel::{Context, Value};

use crate::domain::review::diff::{Facts, FileChange, Rules, Signals};
use crate::workflow::{Expr, contain};

use super::DiffError;

/// A compiled rule expression and the rule's name.
pub struct Compiled {
    /// The lens or baseline.
    pub name: String,
    /// Whether it is a hard lens.
    pub hard: bool,
    /// The rule's source, for the report.
    pub when_source: String,
    /// The rule's `invalidated_by` source, for the report.
    pub invalidated_source: String,
    when: Expr,
    invalidated_by: Expr,
}

/// Every rule, compiled.
pub struct Engine {
    /// The lenses, in report order.
    pub lenses: Vec<Compiled>,
    /// The baselines, in report order.
    pub baselines: Vec<Compiled>,
}

impl Engine {
    /// Compiles `rules`; an expression that does not parse or reads an unknown name is an error.
    ///
    /// # Errors
    ///
    /// [`DiffError::Rule`] naming the rule and what is wrong.
    pub fn compile(rules: &Rules) -> Result<Self, DiffError> {
        let known: BTreeSet<String> = ["diff", "delta", "round"].map(str::to_owned).into();
        let compile = |origin: String, source: &str| {
            Expr::compile(&origin, source, &known)
                .map_err(|error| DiffError::Rule(error.to_string()))
        };
        let mut lenses = Vec::new();
        for rule in &rules.lenses {
            lenses.push(Compiled {
                name: rule.name.clone(),
                hard: rule.hard,
                when_source: rule.when.clone(),
                invalidated_source: rule.invalidated_by.clone(),
                when: compile(format!("lens.{}.when", rule.name), &rule.when)?,
                invalidated_by: compile(
                    format!("lens.{}.invalidated_by", rule.name),
                    &rule.invalidated_by,
                )?,
            });
        }
        let mut baselines = Vec::new();
        for rule in &rules.baselines {
            baselines.push(Compiled {
                name: rule.name.clone(),
                hard: false,
                when_source: rule.when.clone(),
                invalidated_source: rule.invalidated_by.clone(),
                when: compile(format!("baseline.{}.when", rule.name), &rule.when)?,
                invalidated_by: compile(
                    format!("baseline.{}.invalidated_by", rule.name),
                    &rule.invalidated_by,
                )?,
            });
        }
        Ok(Self { lenses, baselines })
    }
}

impl Compiled {
    /// Whether the rule selects the lens or baseline for `diff`.
    ///
    /// # Errors
    ///
    /// [`DiffError::Rule`] when the expression fails or is not a boolean.
    pub fn applies(&self, rule: &str, diff: &Facts, round: i64) -> Result<bool, DiffError> {
        run(&self.when, rule, diff, &Facts::default(), round)
    }

    /// Whether `delta` invalidates the lens or baseline.
    ///
    /// # Errors
    ///
    /// As [`Self::applies`].
    pub fn invalidated(
        &self,
        rule: &str,
        diff: &Facts,
        delta: &Facts,
        round: i64,
    ) -> Result<bool, DiffError> {
        run(&self.invalidated_by, rule, diff, delta, round)
    }
}

fn run(
    expr: &Expr,
    rule: &str,
    diff: &Facts,
    delta: &Facts,
    round: i64,
) -> Result<bool, DiffError> {
    let mut context = Context::default();
    context.add_function("max", cel::functions::max).ok();
    context.add_function("min", cel::functions::min).ok();
    context.add_variable_from_value("diff", facts_value(diff));
    context.add_variable_from_value("delta", facts_value(delta));
    context.add_variable_from_value("round", Value::Int(round));
    let failed = |message: String| DiffError::Rule(format!("{rule}: {message}"));
    match contain(AssertUnwindSafe(|| expr.program().execute(&context))) {
        Ok(Ok(Value::Bool(flag))) => Ok(flag),
        Ok(Ok(other)) => Err(failed(format!(
            "`{}` is not a boolean: {other:?}",
            expr.source()
        ))),
        Ok(Err(error)) => Err(failed(error.to_string())),
        Err(message) => Err(failed(message)),
    }
}

fn int(number: u64) -> Value {
    Value::Int(i64::try_from(number).unwrap_or(i64::MAX))
}

fn signals_map(signals: &Signals) -> HashMap<String, Value> {
    HashMap::from(
        [
            ("pub_signature", signals.pub_signature()),
            ("pub_signature_added", signals.pub_signature_added),
            ("pub_signature_removed", signals.pub_signature_removed),
            ("fn_signature", signals.fn_signature()),
            ("fn_signature_added", signals.fn_signature_added),
            ("fn_signature_removed", signals.fn_signature_removed),
            ("md_heading", signals.md_heading()),
            ("md_heading_added", signals.md_heading_added),
            ("md_heading_removed", signals.md_heading_removed),
            ("config_key", signals.config_key()),
            ("config_key_added", signals.config_key_added),
            ("config_key_removed", signals.config_key_removed),
            ("log_call", signals.log_call()),
            ("log_call_added", signals.log_call_added),
            ("log_call_removed", signals.log_call_removed),
            ("meta_tag", signals.meta_tag()),
            ("meta_tag_added", signals.meta_tag_added),
            ("meta_tag_removed", signals.meta_tag_removed),
            ("async_io", signals.async_io()),
            ("async_io_added", signals.async_io_added),
            ("async_io_removed", signals.async_io_removed),
        ]
        .map(|(name, count)| (name.to_owned(), int(count))),
    )
}

fn file_value(file: &FileChange) -> Value {
    let mut map = signals_map(&file.signals);
    map.insert("path".to_owned(), Value::from(file.path.as_str()));
    map.insert(
        "old_path".to_owned(),
        Value::from(file.old_path.clone().unwrap_or_default()),
    );
    map.insert("status".to_owned(), Value::from(file.status.as_str()));
    map.insert("kind".to_owned(), Value::from(file.kind.as_str()));
    map.insert("added".to_owned(), int(file.added));
    map.insert("removed".to_owned(), int(file.removed));
    Value::from(map)
}

fn facts_value(facts: &Facts) -> Value {
    let files: Vec<Value> = facts.files.iter().map(file_value).collect();
    let lines: HashMap<String, Value> = HashMap::from([
        ("added".to_owned(), int(facts.added())),
        ("removed".to_owned(), int(facts.removed())),
        ("total".to_owned(), int(facts.added() + facts.removed())),
    ]);
    HashMap::from([
        ("files".to_owned(), Value::from(files)),
        ("lines".to_owned(), Value::from(lines)),
        (
            "signals".to_owned(),
            Value::from(signals_map(&facts.signals())),
        ),
    ])
    .into()
}
