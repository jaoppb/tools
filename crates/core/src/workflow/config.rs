//! The `[workflow]` block: parsing, preset merge and load-time validation.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;

use cel::Value;
use serde::Deserialize;
use toml::Spanned;

use crate::domain::{StatusName, Statuses, StatusesError};
use crate::workflow::error::LoadError;
use crate::workflow::expr::Expr;
use crate::workflow::params;
use crate::workflow::schema::{CURRENT, ELEMENT, ROOTS, VERSION};
use crate::workflow::template::Template;

const COSMO: &str = include_str!("presets/cosmo.toml");
const TOOLS: &str = include_str!("presets/tools.toml");

/// The preset `name`, parsed; `None` for an unknown preset.
fn preset(name: &str) -> Option<Result<File, toml::de::Error>> {
    let text = match name {
        "builtin:cosmo" => COSMO,
        "builtin:tools" => TOOLS,
        _ => return None,
    };
    Some(toml::from_str(text))
}

/// The local params of a `[workflow]` table that are a scalar where its preset
/// has a list they fit once wrapped, for `tools config check|migrate`. Empty
/// without `extends` or for an unknown preset; a preset that does not parse is
/// reported by [`WorkflowConfig::compile`] when the file loads.
pub(crate) fn wrappable_params(workflow: &toml::Table) -> Vec<String> {
    let preset = workflow
        .get("extends")
        .and_then(toml::Value::as_str)
        .and_then(preset)
        .and_then(Result::ok);
    let (Some(preset), Some(local)) = (
        preset,
        workflow.get("params").and_then(toml::Value::as_table),
    ) else {
        return Vec::new();
    };
    local
        .iter()
        .filter(|(name, value)| {
            preset
                .workflow
                .params
                .get(*name)
                .is_some_and(|base| params::wraps(base.get_ref(), value))
        })
        .map(|(name, _)| name.clone())
        .collect()
}

#[derive(Debug, Default, Deserialize)]
struct File {
    #[serde(default)]
    workflow: WorkflowConfig,
}

/// The `[workflow]` block as written in `tools.toml`: typed and located, not
/// yet compiled. [`WorkflowConfig::compile`] validates it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowConfig {
    schema: Option<Spanned<i64>>,
    extends: Option<Spanned<String>>,
    #[serde(default)]
    statuses: Vec<RawStatus>,
    default: Option<Spanned<String>>,
    #[serde(default)]
    params: BTreeMap<String, Spanned<toml::Value>>,
    #[serde(default)]
    facts: BTreeMap<String, Spanned<String>>,
    #[serde(default)]
    status: Vec<RawRule>,
    #[serde(default)]
    audit: Vec<RawAudit>,
    ready: Option<ReadyConfig>,
}

/// The label a repository gives its design tasks when it is not `type:design`.
pub const DEFAULT_DESIGN_LABEL: &str = "type:design";

/// The `[workflow.ready]` block: how `tools issues ready` recognises a design task.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadyConfig {
    design_label: Option<String>,
}

impl WorkflowConfig {
    /// The label of design tasks, which `tools issues ready` lets start whatever their ancestors
    /// wait on: `[workflow.ready].design_label`, else `type:design`.
    #[must_use]
    pub fn design_label(&self) -> &str {
        self.ready
            .as_ref()
            .and_then(|ready| ready.design_label.as_deref())
            .unwrap_or(DEFAULT_DESIGN_LABEL)
    }
}

/// A `statuses` entry: a name, or a name with the board column it is read from and written to.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
enum RawStatus {
    Name(String),
    Aliased(AliasedStatus),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct AliasedStatus {
    name: String,
    column: String,
}

impl RawStatus {
    fn name(&self) -> &str {
        match self {
            Self::Name(name) => name,
            Self::Aliased(aliased) => &aliased.name,
        }
    }

    fn column(&self) -> Option<&str> {
        match self {
            Self::Name(_) => None,
            Self::Aliased(aliased) => Some(&aliased.column),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAudit {
    id: Spanned<String>,
    when: Spanned<String>,
    message: Spanned<String>,
    each: Option<Spanned<String>>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    id: Spanned<String>,
    when: Spanned<String>,
    set: Option<Spanned<String>>,
    labels: Option<RawLabels>,
}

/// The `labels = { add, remove }` action of a status rule.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLabels {
    #[serde(default)]
    add: Vec<Spanned<String>>,
    #[serde(default)]
    remove: Vec<Spanned<String>>,
}

/// A value with the byte range it was read from; `None` for a builtin preset.
#[derive(Debug, Clone)]
struct At<T> {
    value: T,
    span: Option<Range<usize>>,
}

impl<T: Clone> At<T> {
    fn of(spanned: &Spanned<T>, located: bool) -> Self {
        Self {
            value: spanned.get_ref().clone(),
            span: located.then(|| spanned.span()),
        }
    }
}

/// A block after the preset is resolved: rules, facts and params merged.
struct Block {
    extends: Option<At<String>>,
    schema: Option<At<i64>>,
    statuses: Vec<RawStatus>,
    default: Option<At<String>>,
    params: BTreeMap<String, At<toml::Value>>,
    facts: BTreeMap<String, At<String>>,
    rules: Vec<RuleDef>,
    audits: Vec<AuditDef>,
}

struct AuditDef {
    id: At<String>,
    when: At<String>,
    message: At<String>,
    each: Option<At<String>>,
}

struct RuleDef {
    id: At<String>,
    when: At<String>,
    set: Option<At<String>>,
    add: Vec<At<String>>,
    remove: Vec<At<String>>,
}

impl Block {
    fn new(raw: &WorkflowConfig, located: bool) -> Self {
        Self {
            extends: raw.extends.as_ref().map(|at| At::of(at, located)),
            schema: raw.schema.as_ref().map(|at| At::of(at, located)),
            statuses: raw.statuses.clone(),
            default: raw.default.as_ref().map(|at| At::of(at, located)),
            params: raw
                .params
                .iter()
                .map(|(name, at)| (name.clone(), At::of(at, located)))
                .collect(),
            facts: raw
                .facts
                .iter()
                .map(|(name, at)| (name.clone(), At::of(at, located)))
                .collect(),
            rules: raw
                .status
                .iter()
                .map(|rule| RuleDef {
                    id: At::of(&rule.id, located),
                    when: At::of(&rule.when, located),
                    set: rule.set.as_ref().map(|set| At::of(set, located)),
                    add: rule
                        .labels
                        .iter()
                        .flat_map(|labels| &labels.add)
                        .map(|label| At::of(label, located))
                        .collect(),
                    remove: rule
                        .labels
                        .iter()
                        .flat_map(|labels| &labels.remove)
                        .map(|label| At::of(label, located))
                        .collect(),
                })
                .collect(),
            audits: raw
                .audit
                .iter()
                .map(|rule| AuditDef {
                    id: At::of(&rule.id, located),
                    when: At::of(&rule.when, located),
                    message: At::of(&rule.message, located),
                    each: rule.each.as_ref().map(|each| At::of(each, located)),
                })
                .collect(),
        }
    }

    /// Local rules first, builtin rules appended unless shadowed by `id`.
    /// Facts and params merge local-over-preset.
    fn merge(self, preset: Self) -> Self {
        let shadowed: BTreeSet<String> = self.rules.iter().map(|r| r.id.value.clone()).collect();
        let mut rules = self.rules;
        rules.extend(
            preset
                .rules
                .into_iter()
                .filter(|rule| !shadowed.contains(&rule.id.value)),
        );
        let shadowed: BTreeSet<String> = self.audits.iter().map(|r| r.id.value.clone()).collect();
        let mut audits = self.audits;
        audits.extend(
            preset
                .audits
                .into_iter()
                .filter(|rule| !shadowed.contains(&rule.id.value)),
        );
        Self {
            extends: None,
            schema: self.schema.or(preset.schema),
            statuses: if self.statuses.is_empty() {
                preset.statuses
            } else {
                self.statuses
            },
            default: self.default.or(preset.default),
            params: preset.params.into_iter().chain(self.params).collect(),
            facts: preset.facts.into_iter().chain(self.facts).collect(),
            rules,
            audits,
        }
    }
}

/// Turns byte ranges of the source into line and column.
#[derive(Clone, Copy)]
struct Locator<'a>(Option<&'a str>);

impl Locator<'_> {
    fn locate(self, span: Option<&Range<usize>>, error: LoadError) -> LoadError {
        let (Some(source), Some(span)) = (self.0, span) else {
            return error;
        };
        let before = &source[..span.start.min(source.len())];
        let line = before.matches('\n').count() + 1;
        let column = before
            .rsplit('\n')
            .next()
            .map_or(0, |row| row.chars().count())
            + 1;
        LoadError::At {
            line,
            column,
            error: Box::new(error),
        }
    }
}

/// The id of a status or audit rule, as written in `id = "..."`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RuleId(String);

impl RuleId {
    /// The id as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

impl PartialEq<str> for RuleId {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

/// What a rule does to the card when it fires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Set {
    /// `@current`: no change.
    Current,
    /// Move to this declared status.
    Status(StatusName),
}

impl fmt::Display for Set {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Current => out.write_str(CURRENT),
            Self::Status(status) => status.fmt(out),
        }
    }
}

/// The labels a rule adds and removes, every name declared in `[github.labels]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LabelAction {
    pub(crate) add: Vec<String>,
    pub(crate) remove: Vec<String>,
}

impl LabelAction {
    const fn is_empty(&self) -> bool {
        self.add.is_empty() && self.remove.is_empty()
    }
}

/// One compiled status rule: a status to set, labels to change, or both.
#[derive(Debug)]
pub(crate) struct Rule {
    pub(crate) id: RuleId,
    pub(crate) when: Expr,
    pub(crate) set: Option<Set>,
    pub(crate) labels: Option<LabelAction>,
}

/// One compiled audit rule.
#[derive(Debug)]
pub(crate) struct AuditRule {
    pub(crate) id: RuleId,
    pub(crate) when: Expr,
    pub(crate) message: Template,
    /// Evaluate the rule once per element of this list, bound as `it`.
    pub(crate) each: Option<Expr>,
}

/// A validated workflow: every expression compiled, every status declared.
#[derive(Debug)]
pub struct Workflow {
    pub(crate) statuses: Statuses,
    pub(crate) params: Value,
    /// Derived facts in dependency order.
    pub(crate) facts: Vec<(String, Expr)>,
    pub(crate) rules: Vec<Rule>,
    pub(crate) audits: Vec<AuditRule>,
}

impl WorkflowConfig {
    /// Validates the block and compiles it, merging `extends` first.
    ///
    /// `source` is the TOML text the block was read from; with it, errors carry
    /// the line and column of the offending value.
    ///
    /// # Errors
    ///
    /// A [`LoadError`] naming the first problem found.
    pub fn compile(&self, source: Option<&str>) -> Result<Workflow, LoadError> {
        self.compile_with_labels(source, None)
    }

    /// Like [`WorkflowConfig::compile`], and when `declared` is given, fails
    /// for a rule that names a label outside it (the names of
    /// `[github.labels].items`).
    ///
    /// # Errors
    ///
    /// A [`LoadError`] naming the first problem found.
    pub fn compile_with_labels(
        &self,
        source: Option<&str>,
        declared: Option<&BTreeSet<String>>,
    ) -> Result<Workflow, LoadError> {
        let at = Locator(source);
        let local = Block::new(self, true);
        check_schema(&local, at)?;
        let block = match &local.extends {
            None => local,
            Some(extends) => {
                let file = preset(&extends.value).ok_or_else(|| {
                    at.locate(
                        extends.span.as_ref(),
                        LoadError::Preset(extends.value.clone()),
                    )
                })??;
                let base = Block::new(&file.workflow, false);
                check_schema(&base, Locator(None))?;
                check_params(&local, &base, at)?;
                local.merge(base)
            }
        };
        build(block, declared, at)
    }
}

impl Workflow {
    /// Loads the `[workflow]` block of a stand-alone `toml` string. Public so
    /// a block can be checked without a whole `tools.toml` around it.
    ///
    /// # Errors
    ///
    /// A [`LoadError`] naming the first problem found.
    pub fn from_toml(toml: &str) -> Result<Self, LoadError> {
        let file: File = ::toml::from_str(toml)?;
        file.workflow.compile(Some(toml))
    }

    /// The declared statuses.
    #[must_use]
    pub const fn statuses(&self) -> &Statuses {
        &self.statuses
    }

    /// The Project fields some expression reads as `issue.fields.<Name>`: facts, status rule
    /// conditions, audit conditions, `each` lists and message holes.
    #[must_use]
    pub fn field_reads(&self) -> BTreeSet<String> {
        let facts = self.facts.iter().map(|(_, expr)| expr);
        let rules = self.rules.iter().map(|rule| &rule.when);
        let audits = self.audits.iter().flat_map(|rule| {
            std::iter::once(&rule.when)
                .chain(rule.each.as_ref())
                .chain(rule.message.holes())
        });
        facts
            .chain(rules)
            .chain(audits)
            .flat_map(|expr| expr.fields().iter().cloned())
            .collect()
    }

    /// The ids of the status rules, in evaluation order.
    #[must_use]
    pub fn rule_ids(&self) -> Vec<&str> {
        self.rules.iter().map(|rule| rule.id.as_str()).collect()
    }

    /// The ids of the audit rules, in report order.
    #[must_use]
    pub fn audit_ids(&self) -> Vec<&str> {
        self.audits.iter().map(|rule| rule.id.as_str()).collect()
    }
}

/// The ids of the audit rules a builtin preset ships, empty for an unknown
/// preset; for `tools config migrate`, which shadows the disabled ones.
pub(crate) fn preset_audit_ids(name: &str) -> Vec<String> {
    preset(name)
        .and_then(Result::ok)
        .map(|file| {
            file.workflow
                .audit
                .iter()
                .map(|rule| rule.id.get_ref().clone())
                .collect()
        })
        .unwrap_or_default()
}

/// The status names a builtin preset declares, empty for an unknown preset; for `tools config
/// migrate`, which writes them out when a file needs column aliases.
pub(crate) fn preset_status_names(name: &str) -> Vec<String> {
    preset(name)
        .and_then(Result::ok)
        .map(|file| {
            file.workflow
                .statuses
                .iter()
                .map(|status| status.name().to_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn check_schema(block: &Block, at: Locator<'_>) -> Result<(), LoadError> {
    match &block.schema {
        Some(schema) if schema.value != VERSION => {
            Err(at.locate(schema.span.as_ref(), LoadError::Schema(schema.value)))
        }
        _ => Ok(()),
    }
}

/// Every local param the preset also ships keeps the preset's TOML shape.
fn check_params(local: &Block, preset: &Block, at: Locator<'_>) -> Result<(), LoadError> {
    for (name, param) in &local.params {
        let Some(base) = preset.params.get(name) else {
            continue;
        };
        if !params::fits(&base.value, &param.value) {
            return Err(at.locate(
                param.span.as_ref(),
                LoadError::ParamType {
                    name: name.clone(),
                    preset: params::describe(&base.value),
                    local: params::describe(&param.value),
                },
            ));
        }
    }
    Ok(())
}

fn build(
    block: Block,
    declared: Option<&BTreeSet<String>>,
    at: Locator<'_>,
) -> Result<Workflow, LoadError> {
    let default = match &block.default {
        Some(default) => default.clone(),
        None => At {
            value: block
                .statuses
                .first()
                .map(|status| status.name().to_owned())
                .unwrap_or_default(),
            span: None,
        },
    };
    let entries: Vec<(&str, Option<&str>)> = block
        .statuses
        .iter()
        .map(|status| (status.name(), status.column()))
        .collect();
    let statuses =
        Statuses::with_columns(&entries, &default.value).map_err(|error| match error {
            StatusesError::Empty => LoadError::NoStatuses,
            StatusesError::Blank => LoadError::BlankStatus,
            StatusesError::BlankColumn(status) => LoadError::BlankColumn(status),
            StatusesError::DuplicateColumn(column) => LoadError::DuplicateColumn(column),
            StatusesError::ColumnIsStatus { column, status } => {
                LoadError::ColumnIsStatus { column, status }
            }
            StatusesError::UndeclaredDefault(name) => {
                at.locate(default.span.as_ref(), LoadError::UndeclaredDefault(name))
            }
        })?;
    let mut seen = BTreeSet::new();
    for rule in &block.rules {
        if !seen.insert(rule.id.value.as_str()) {
            return Err(at.locate(
                rule.id.span.as_ref(),
                LoadError::DuplicateRule(rule.id.value.clone()),
            ));
        }
    }
    let mut seen = BTreeSet::new();
    for rule in &block.audits {
        if !seen.insert(rule.id.value.as_str()) {
            return Err(at.locate(
                rule.id.span.as_ref(),
                LoadError::DuplicateRule(rule.id.value.clone()),
            ));
        }
    }
    if let Some((name, fact)) = block
        .facts
        .iter()
        .find(|(name, _)| ROOTS.contains(&name.as_str()) || name.as_str() == ELEMENT)
    {
        return Err(at.locate(fact.span.as_ref(), LoadError::ReservedFact(name.clone())));
    }
    let known: BTreeSet<String> = ROOTS
        .iter()
        .map(|root| (*root).to_owned())
        .chain(block.facts.keys().cloned())
        .collect();
    let facts = order_facts(&block.facts, &known, at)?;
    let rules = block
        .rules
        .iter()
        .map(|rule| {
            let origin = format!("rule {:?}", rule.id.value);
            let when = Expr::compile(&origin, &rule.when.value, &known)
                .map_err(|error| at.locate(rule.when.span.as_ref(), error))?;
            let set = rule
                .set
                .as_ref()
                .map(|set| {
                    if set.value == CURRENT {
                        return Ok(Set::Current);
                    }
                    statuses.parse(&set.value).map(Set::Status).map_err(|_| {
                        at.locate(
                            set.span.as_ref(),
                            LoadError::UndeclaredStatus {
                                rule: rule.id.value.clone(),
                                status: set.value.clone(),
                            },
                        )
                    })
                })
                .transpose()?;
            let labels = rule_labels(rule, declared, at)?;
            if set.is_none() && labels.is_none() {
                return Err(at.locate(
                    rule.id.span.as_ref(),
                    LoadError::NoAction(rule.id.value.clone()),
                ));
            }
            Ok(Rule {
                id: RuleId(rule.id.value.clone()),
                when,
                set,
                labels,
            })
        })
        .collect::<Result<Vec<_>, LoadError>>()?;
    let audits = block
        .audits
        .iter()
        .map(|rule| audit_rule(rule, &known, at))
        .collect::<Result<Vec<_>, LoadError>>()?;
    Ok(Workflow {
        statuses,
        params: params_value(&block.params, at)?,
        facts,
        rules,
        audits,
    })
}

/// The label action of a rule, `None` when it names no label. Each name must be
/// declared (when `declared` is known) and not be both added and removed.
fn rule_labels(
    rule: &RuleDef,
    declared: Option<&BTreeSet<String>>,
    at: Locator<'_>,
) -> Result<Option<LabelAction>, LoadError> {
    let check = |label: &At<String>| match declared {
        Some(names) if !names.contains(&label.value) => Err(at.locate(
            label.span.as_ref(),
            LoadError::UndeclaredLabel {
                rule: rule.id.value.clone(),
                label: label.value.clone(),
            },
        )),
        _ => Ok(()),
    };
    for label in rule.add.iter().chain(&rule.remove) {
        check(label)?;
    }
    if let Some(label) = rule
        .add
        .iter()
        .find(|added| rule.remove.iter().any(|gone| gone.value == added.value))
    {
        return Err(at.locate(
            label.span.as_ref(),
            LoadError::LabelBothWays {
                rule: rule.id.value.clone(),
                label: label.value.clone(),
            },
        ));
    }
    let names = |labels: &[At<String>]| labels.iter().map(|label| label.value.clone()).collect();
    let action = LabelAction {
        add: names(&rule.add),
        remove: names(&rule.remove),
    };
    Ok((!action.is_empty()).then_some(action))
}

/// Compiles one audit rule. `when` and the message see `it` only when the
/// rule has `each`.
fn audit_rule(
    rule: &AuditDef,
    known: &BTreeSet<String>,
    at: Locator<'_>,
) -> Result<AuditRule, LoadError> {
    let origin = format!("audit {:?}", rule.id.value);
    let each = rule
        .each
        .as_ref()
        .map(|each| {
            Expr::compile(&origin, &each.value, known)
                .map_err(|error| at.locate(each.span.as_ref(), error))
        })
        .transpose()?;
    let mut scope = known.clone();
    if each.is_some() {
        scope.insert(ELEMENT.to_owned());
    }
    let when = Expr::compile(&origin, &rule.when.value, &scope)
        .map_err(|error| at.locate(rule.when.span.as_ref(), error))?;
    let message = Template::compile(&origin, &rule.message.value, &scope)
        .map_err(|error| at.locate(rule.message.span.as_ref(), error))?;
    Ok(AuditRule {
        id: RuleId(rule.id.value.clone()),
        when,
        message,
        each,
    })
}

/// Compiles the facts and sorts them so each comes after the facts it reads.
fn order_facts(
    sources: &BTreeMap<String, At<String>>,
    known: &BTreeSet<String>,
    at: Locator<'_>,
) -> Result<Vec<(String, Expr)>, LoadError> {
    let mut compiled = BTreeMap::new();
    for (name, source) in sources {
        let expr = Expr::compile(&format!("fact {name:?}"), &source.value, known)
            .map_err(|error| at.locate(source.span.as_ref(), error))?;
        compiled.insert(name.clone(), expr);
    }
    let mut ordered: Vec<String> = Vec::new();
    let mut done = BTreeSet::new();
    let mut visiting = BTreeSet::new();
    for name in compiled.keys() {
        visit(name, &compiled, &mut visiting, &mut done, &mut ordered).map_err(
            |error| match error {
                LoadError::FactCycle(fact) => {
                    let span = sources.get(&fact).and_then(|source| source.span.clone());
                    at.locate(span.as_ref(), LoadError::FactCycle(fact))
                }
                other => other,
            },
        )?;
    }
    Ok(ordered
        .into_iter()
        .filter_map(|name| compiled.remove(&name).map(|expr| (name, expr)))
        .collect())
}

fn visit(
    name: &str,
    compiled: &BTreeMap<String, Expr>,
    visiting: &mut BTreeSet<String>,
    done: &mut BTreeSet<String>,
    ordered: &mut Vec<String>,
) -> Result<(), LoadError> {
    if done.contains(name) {
        return Ok(());
    }
    if !visiting.insert(name.to_owned()) {
        return Err(LoadError::FactCycle(name.to_owned()));
    }
    if let Some(expr) = compiled.get(name) {
        for read in expr
            .reads()
            .iter()
            .filter(|read| compiled.contains_key(*read))
        {
            visit(read, compiled, visiting, done, ordered)?;
        }
    }
    visiting.remove(name);
    done.insert(name.to_owned());
    ordered.push(name.to_owned());
    Ok(())
}

fn params_value(
    params: &BTreeMap<String, At<toml::Value>>,
    at: Locator<'_>,
) -> Result<Value, LoadError> {
    let entries = params
        .iter()
        .map(|(name, param)| {
            params::to_cel(&param.value)
                .map(|value| (name.clone(), value))
                .ok_or_else(|| at.locate(param.span.as_ref(), LoadError::Param(name.clone())))
        })
        .collect::<Result<std::collections::HashMap<_, _>, _>>()?;
    Ok(entries.into())
}
