//! Project fields and their options: declaration, GitHub state and reconciliation.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use crate::domain::project::{ProjectPlanError, STATUS_FIELD};
use crate::domain::repo::{
    DeleteReason, ReconcileHandler, RepoPlanError, Severity, Unmanaged, reconcile_by_key,
    validate_collection_spec,
};

/// The color of a select option, as GitHub names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    /// `GRAY`, the color GitHub gives a new option.
    Gray,
    /// `BLUE`.
    Blue,
    /// `GREEN`.
    Green,
    /// `YELLOW`.
    Yellow,
    /// `ORANGE`.
    Orange,
    /// `RED`.
    Red,
    /// `PINK`.
    Pink,
    /// `PURPLE`.
    Purple,
}

impl Color {
    /// Every color, in GitHub's order.
    pub const ALL: [Self; 8] = [
        Self::Gray,
        Self::Blue,
        Self::Green,
        Self::Yellow,
        Self::Orange,
        Self::Red,
        Self::Pink,
        Self::Purple,
    ];

    /// The color spelled `raw`, in any case.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|color| color.as_str().eq_ignore_ascii_case(raw.trim()))
    }

    /// GitHub's spelling: `GRAY`, `BLUE`, ...
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gray => "GRAY",
            Self::Blue => "BLUE",
            Self::Green => "GREEN",
            Self::Yellow => "YELLOW",
            Self::Orange => "ORANGE",
            Self::Red => "RED",
            Self::Pink => "PINK",
            Self::Purple => "PURPLE",
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.as_str().to_ascii_lowercase())
    }
}

/// The kind of a custom field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// Free text.
    Text,
    /// A number.
    Number,
    /// A date.
    Date,
    /// One option of a list.
    SingleSelect,
    /// Several options of a list.
    MultiSelect,
    /// An iteration (sprint).
    Iteration,
}

impl FieldKind {
    /// Every kind.
    pub const ALL: [Self; 6] = [
        Self::Text,
        Self::Number,
        Self::Date,
        Self::SingleSelect,
        Self::MultiSelect,
        Self::Iteration,
    ];

    /// The `tools.toml` spelling: `text`, `number`, `date`, `single_select`, `multi_select`,
    /// `iteration`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Date => "date",
            Self::SingleSelect => "single_select",
            Self::MultiSelect => "multi_select",
            Self::Iteration => "iteration",
        }
    }

    /// Whether the kind carries options.
    #[must_use]
    pub const fn has_options(self) -> bool {
        matches!(self, Self::SingleSelect | Self::MultiSelect)
    }
}

impl fmt::Display for FieldKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A declared option: its name, and the color and description it must have when declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionSpec {
    /// Option name.
    pub name: String,
    /// The color, compared only when declared.
    pub color: Option<Color>,
    /// The description, compared only when declared.
    pub description: Option<String>,
}

impl OptionSpec {
    /// An option declared by name alone.
    #[must_use]
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            color: None,
            description: None,
        }
    }
}

/// The configuration of an iteration field: when the first iteration starts and how many days
/// each lasts. The iterations themselves are GitHub's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IterationConfig {
    /// Start date, `YYYY-MM-DD`.
    pub start_date: String,
    /// Length of an iteration in days.
    pub duration: u32,
}

/// A declared field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpec {
    /// Field name.
    pub name: String,
    /// Field kind.
    pub kind: FieldKind,
    /// Options in board order (select kinds only).
    pub options: Vec<OptionSpec>,
    /// Option renames, from the old name to the declared one.
    pub renames: BTreeMap<String, String>,
    /// Options to remove.
    pub deprecated: Vec<String>,
    /// Iteration configuration (iteration kind only), compared when declared.
    pub iteration: Option<IterationConfig>,
}

impl FieldSpec {
    /// A field of `kind` with nothing else declared.
    #[must_use]
    pub fn new(name: impl Into<String>, kind: FieldKind) -> Self {
        Self {
            name: name.into(),
            kind,
            options: Vec::new(),
            renames: BTreeMap::new(),
            deprecated: Vec::new(),
            iteration: None,
        }
    }

    /// The same field with these options.
    #[must_use]
    pub fn with_options(mut self, options: Vec<OptionSpec>) -> Self {
        self.options = options;
        self
    }

    /// Whether an option named `name` is declared (case-insensitive).
    #[must_use]
    pub fn has_option(&self, name: &str) -> bool {
        self.options
            .iter()
            .any(|option| option.name.eq_ignore_ascii_case(name))
    }

    pub(super) fn validate(&self) -> Result<(), ProjectPlanError> {
        let name = &self.name;
        if name.trim().is_empty() {
            return Err(ProjectPlanError::Validation(
                "a field name cannot be empty".into(),
            ));
        }
        let declares_options =
            !self.options.is_empty() || !self.renames.is_empty() || !self.deprecated.is_empty();
        if declares_options && !self.kind.has_options() {
            return Err(ProjectPlanError::Validation(format!(
                "field '{name}' is {}: only single_select and multi_select fields have options",
                self.kind
            )));
        }
        if self.iteration.is_some() && self.kind != FieldKind::Iteration {
            return Err(ProjectPlanError::Validation(format!(
                "field '{name}' is {}: only iteration fields have start_date and duration",
                self.kind
            )));
        }
        if let Some(iteration) = &self.iteration
            && iteration.duration == 0
        {
            return Err(ProjectPlanError::Validation(format!(
                "field '{name}': duration must be at least one day"
            )));
        }
        if name.eq_ignore_ascii_case(STATUS_FIELD) && self.kind != FieldKind::SingleSelect {
            return Err(ProjectPlanError::Validation(format!(
                "field '{STATUS_FIELD}' is the board's status field and must be single_select, not {}",
                self.kind
            )));
        }
        if self
            .options
            .iter()
            .any(|option| option.name.trim().is_empty())
        {
            return Err(ProjectPlanError::Validation(format!(
                "field '{name}': an option name cannot be empty"
            )));
        }
        validate_collection_spec(
            self.options.iter().map(|option| option.name.as_str()),
            &self.deprecated,
            &self.renames,
        )
        .map_err(|error| in_field(name, error))?;
        Ok(())
    }
}

fn in_field(field: &str, error: RepoPlanError) -> ProjectPlanError {
    match ProjectPlanError::from(error) {
        ProjectPlanError::Validation(message) => {
            ProjectPlanError::Validation(format!("field '{field}': {message}"))
        }
        ProjectPlanError::Collision(message) => {
            ProjectPlanError::Collision(format!("field '{field}': {message}"))
        }
    }
}

/// An option on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldOption {
    /// Option id; kept on every write so the cards keep their value.
    pub id: String,
    /// Option name.
    pub name: String,
    /// Option color.
    pub color: Color,
    /// Option description.
    pub description: String,
}

/// One iteration of an iteration field on GitHub, passed through unchanged when the configuration
/// is updated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Iteration {
    /// Iteration id.
    pub id: String,
    /// Title.
    pub title: String,
    /// Start date, `YYYY-MM-DD`.
    pub start_date: String,
    /// Length in days.
    pub duration: u32,
}

/// A field on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectField {
    /// Field id.
    pub id: String,
    /// The numeric field id the REST API names fields by, when read.
    pub database_id: Option<u64>,
    /// Field name.
    pub name: String,
    /// The custom kind, or the GitHub data type (`TITLE`, `ASSIGNEES`, ...) of a built-in field.
    pub kind: Result<FieldKind, String>,
    /// Options, in board order (select kinds).
    pub options: Vec<FieldOption>,
    /// Iteration configuration (iteration kind).
    pub iteration: Option<IterationConfig>,
    /// The iterations GitHub holds (iteration kind).
    pub iterations: Vec<Iteration>,
}

impl ProjectField {
    /// A field of `kind` with no options.
    #[must_use]
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: FieldKind) -> Self {
        Self {
            id: id.into(),
            database_id: None,
            name: name.into(),
            kind: Ok(kind),
            options: Vec::new(),
            iteration: None,
            iterations: Vec::new(),
        }
    }

    /// A built-in field whose GitHub data type is `data_type`.
    #[must_use]
    pub fn builtin(id: impl Into<String>, name: impl Into<String>, data_type: &str) -> Self {
        Self {
            kind: Err(data_type.to_owned()),
            ..Self::new(id, name, FieldKind::Text)
        }
    }

    /// The same field with these options.
    #[must_use]
    pub fn with_options(mut self, options: Vec<FieldOption>) -> Self {
        self.options = options;
        self
    }

    /// Whether GitHub owns the field: a built-in one, or the Status field. Such a field is never
    /// deleted nor reported as undeclared.
    #[must_use]
    pub fn is_builtin(&self) -> bool {
        self.kind.is_err() || self.name.eq_ignore_ascii_case(STATUS_FIELD)
    }

    fn kind_name(&self) -> String {
        match &self.kind {
            Ok(kind) => kind.to_string(),
            Err(data_type) => format!("built-in {}", data_type.to_ascii_lowercase()),
        }
    }
}

/// One option as written back: the whole list replaces the field's options, and an option that
/// keeps its `id` keeps its value on every card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionWrite {
    /// Existing option id, `None` for a new option.
    pub id: Option<String>,
    /// Name.
    pub name: String,
    /// Color.
    pub color: Color,
    /// Description.
    pub description: String,
}

/// A change to one option, as reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionChange {
    /// A declared option is missing.
    Add(String),
    /// An option is renamed.
    Rename {
        /// Current name.
        from: String,
        /// Declared name.
        to: String,
    },
    /// An option's color or description differs.
    Restyle(String),
    /// An option is removed, clearing it on every card.
    Remove {
        /// Option name.
        name: String,
        /// Why.
        reason: DeleteReason,
    },
    /// The options are not in the declared order.
    Reorder,
}

impl fmt::Display for OptionChange {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Add(name) => write!(formatter, "add option '{name}'"),
            Self::Rename { from, to } => write!(formatter, "rename option '{from}' -> '{to}'"),
            Self::Restyle(name) => write!(formatter, "update option '{name}'"),
            Self::Remove { name, reason } => write!(
                formatter,
                "remove option '{name}' ({reason}; clears it on every card)"
            ),
            Self::Reorder => write!(formatter, "reorder options"),
        }
    }
}

/// A difference between a declared field and the Project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldDiff {
    /// The field is missing: `sync` creates it.
    Create(FieldSpec),
    /// The field exists with other settings: `sync` updates it in one write.
    Update {
        /// Field id.
        id: String,
        /// Current name.
        current_name: String,
        /// The declaration.
        desired: FieldSpec,
        /// Option changes, as reported.
        changes: Vec<OptionChange>,
        /// The whole option list to write, `None` when the options do not change.
        options: Option<Vec<OptionWrite>>,
        /// The iteration configuration to write, with the iterations kept, `None` when it does
        /// not change.
        iteration: Option<(IterationConfig, Vec<Iteration>)>,
    },
    /// The field has another kind on GitHub, which cannot be changed: a manual step.
    KindMismatch {
        /// Field name.
        name: String,
        /// Kind on GitHub.
        current: String,
        /// Declared kind.
        desired: FieldKind,
    },
    /// The field is deleted (deprecated, or undeclared under `prune`).
    Delete {
        /// Field id.
        id: String,
        /// Field name.
        name: String,
        /// Why.
        reason: DeleteReason,
    },
    /// An undeclared custom field.
    Unmanaged {
        /// Field name.
        name: String,
        /// Warning or error.
        severity: Severity,
    },
    /// An undeclared option of a declared field.
    UnmanagedOption {
        /// Field name.
        field: String,
        /// Option name.
        option: String,
        /// Warning or error.
        severity: Severity,
    },
}

impl FieldDiff {
    /// Whether `sync` writes something for it.
    #[must_use]
    pub const fn is_actionable(&self) -> bool {
        matches!(
            self,
            Self::Create(_) | Self::Update { .. } | Self::Delete { .. }
        )
    }

    /// Whether it needs a manual step `sync` cannot take.
    #[must_use]
    pub const fn is_manual(&self) -> bool {
        matches!(self, Self::KindMismatch { .. })
    }

    /// Whether it is an undeclared item whose policy fails the run.
    #[must_use]
    pub const fn is_unmanaged_error(&self) -> bool {
        matches!(
            self,
            Self::Unmanaged {
                severity: Severity::Error,
                ..
            } | Self::UnmanagedOption {
                severity: Severity::Error,
                ..
            }
        )
    }
}

impl fmt::Display for FieldDiff {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Create(field) => {
                write!(formatter, "create field '{}' ({}", field.name, field.kind)?;
                if !field.options.is_empty() {
                    let names: Vec<&str> = field
                        .options
                        .iter()
                        .map(|option| option.name.as_str())
                        .collect();
                    write!(formatter, ": {}", names.join(", "))?;
                }
                write!(formatter, ")")
            }
            Self::Update {
                current_name,
                desired,
                changes,
                iteration,
                ..
            } => {
                let mut parts: Vec<String> = Vec::new();
                if current_name != &desired.name {
                    parts.push(format!("rename to '{}'", desired.name));
                }
                parts.extend(changes.iter().map(ToString::to_string));
                if let Some((config, _)) = iteration {
                    parts.push(format!(
                        "set iterations to start {} every {} days",
                        config.start_date, config.duration
                    ));
                }
                write!(formatter, "field '{current_name}': {}", parts.join("; "))
            }
            Self::KindMismatch {
                name,
                current,
                desired,
            } => write!(
                formatter,
                "manual: field '{name}' is {current} on GitHub but declared {desired}; GitHub cannot change a field's kind"
            ),
            Self::Delete { name, reason, .. } => write!(
                formatter,
                "delete field '{name}' ({reason}; clears its values on every card)"
            ),
            Self::Unmanaged { name, severity } => {
                write!(formatter, "undeclared field '{name}' ({severity})")
            }
            Self::UnmanagedOption {
                field,
                option,
                severity,
            } => write!(
                formatter,
                "field '{field}': undeclared option '{option}' ({severity})"
            ),
        }
    }
}

/// Reconciles the fields on GitHub with the declared ones.
///
/// # Errors
///
/// [`ProjectPlanError`] on an invalid declaration or a rename collision on GitHub.
pub(super) fn reconcile_fields(
    current: &[ProjectField],
    desired: &[FieldSpec],
    deprecated: &[String],
    renames: &BTreeMap<String, String>,
    unmanaged: Unmanaged,
) -> Result<Vec<FieldDiff>, ProjectPlanError> {
    let outcomes = reconcile_by_key(
        current,
        desired,
        deprecated,
        renames,
        unmanaged,
        FieldReconciler { unmanaged },
    )?;
    let mut diffs = Vec::new();
    for outcome in outcomes {
        diffs.extend(outcome?);
    }
    Ok(diffs)
}

type FieldOutcome = Result<Vec<FieldDiff>, ProjectPlanError>;

struct FieldReconciler {
    unmanaged: Unmanaged,
}

impl ReconcileHandler<ProjectField, FieldSpec, FieldOutcome> for FieldReconciler {
    fn key_current<'a>(&self, item: &'a ProjectField) -> &'a str {
        &item.name
    }

    fn key_desired<'a>(&self, item: &'a FieldSpec) -> &'a str {
        &item.name
    }

    fn diff(&self, current: &ProjectField, desired: &FieldSpec) -> Option<FieldOutcome> {
        let outcome = field_diff(current, desired, self.unmanaged);
        match &outcome {
            Ok(diffs) if diffs.is_empty() => None,
            _ => Some(outcome),
        }
    }

    fn create(&self, desired: &FieldSpec) -> FieldOutcome {
        Ok(vec![FieldDiff::Create(desired.clone())])
    }

    fn delete(&self, current: &ProjectField, reason: DeleteReason) -> FieldOutcome {
        if current.is_builtin() {
            return match reason {
                DeleteReason::Deprecated => Err(ProjectPlanError::Validation(format!(
                    "field '{}' is GitHub's own and cannot be deprecated",
                    current.name
                ))),
                DeleteReason::Unmanaged => Ok(Vec::new()),
            };
        }
        Ok(vec![FieldDiff::Delete {
            id: current.id.clone(),
            name: current.name.clone(),
            reason,
        }])
    }

    fn unmanaged(&self, current: &ProjectField, severity: Severity) -> FieldOutcome {
        if current.is_builtin() {
            return Ok(Vec::new());
        }
        Ok(vec![FieldDiff::Unmanaged {
            name: current.name.clone(),
            severity,
        }])
    }
}

fn field_diff(current: &ProjectField, desired: &FieldSpec, unmanaged: Unmanaged) -> FieldOutcome {
    if current.kind != Ok(desired.kind) {
        return Ok(vec![FieldDiff::KindMismatch {
            name: current.name.clone(),
            current: current.kind_name(),
            desired: desired.kind,
        }]);
    }
    let mut diffs = Vec::new();
    let (changes, options) = if desired.kind.has_options() {
        let plan = plan_options(current, desired, unmanaged)?;
        diffs.extend(plan.reports);
        (plan.changes, plan.write)
    } else {
        (Vec::new(), None)
    };
    let iteration = match (&desired.iteration, &current.iteration) {
        (Some(wanted), have) if have.as_ref() != Some(wanted) => {
            Some((wanted.clone(), current.iterations.clone()))
        }
        _ => None,
    };
    if current.name != desired.name || options.is_some() || iteration.is_some() {
        diffs.insert(
            0,
            FieldDiff::Update {
                id: current.id.clone(),
                current_name: current.name.clone(),
                desired: desired.clone(),
                changes,
                options,
                iteration,
            },
        );
    }
    Ok(diffs)
}

struct OptionsPlan {
    changes: Vec<OptionChange>,
    write: Option<Vec<OptionWrite>>,
    reports: Vec<FieldDiff>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OptionDiff {
    Create(String),
    Update {
        from: String,
        to: String,
        restyle: bool,
    },
    Delete {
        name: String,
        reason: DeleteReason,
    },
    Unmanaged {
        name: String,
        severity: Severity,
    },
}

struct OptionReconciler;

impl ReconcileHandler<FieldOption, OptionSpec, OptionDiff> for OptionReconciler {
    fn key_current<'a>(&self, item: &'a FieldOption) -> &'a str {
        &item.name
    }

    fn key_desired<'a>(&self, item: &'a OptionSpec) -> &'a str {
        &item.name
    }

    fn diff(&self, current: &FieldOption, desired: &OptionSpec) -> Option<OptionDiff> {
        let renamed = current.name != desired.name;
        let restyle = desired.color.is_some_and(|color| color != current.color)
            || desired
                .description
                .as_ref()
                .is_some_and(|description| description != &current.description);
        (renamed || restyle).then(|| OptionDiff::Update {
            from: current.name.clone(),
            to: desired.name.clone(),
            restyle,
        })
    }

    fn create(&self, desired: &OptionSpec) -> OptionDiff {
        OptionDiff::Create(desired.name.clone())
    }

    fn delete(&self, current: &FieldOption, reason: DeleteReason) -> OptionDiff {
        OptionDiff::Delete {
            name: current.name.clone(),
            reason,
        }
    }

    fn unmanaged(&self, current: &FieldOption, severity: Severity) -> OptionDiff {
        OptionDiff::Unmanaged {
            name: current.name.clone(),
            severity,
        }
    }
}

/// The option changes of a select field and the whole list to write: the declared options in
/// order (an existing one keeps its id and, where undeclared, its color and description), then
/// the undeclared options that stay, in their current order.
fn plan_options(
    current: &ProjectField,
    desired: &FieldSpec,
    unmanaged: Unmanaged,
) -> Result<OptionsPlan, ProjectPlanError> {
    let diffs = reconcile_by_key(
        &current.options,
        &desired.options,
        &desired.deprecated,
        &desired.renames,
        unmanaged,
        OptionReconciler,
    )
    .map_err(|error| in_field(&desired.name, error))?;

    let mut changes = Vec::new();
    let mut reports = Vec::new();
    let mut removed: HashSet<String> = HashSet::new();
    for diff in diffs {
        match diff {
            OptionDiff::Create(name) => changes.push(OptionChange::Add(name)),
            OptionDiff::Update { from, to, restyle } => {
                if from != to {
                    changes.push(OptionChange::Rename {
                        from,
                        to: to.clone(),
                    });
                }
                if restyle {
                    changes.push(OptionChange::Restyle(to));
                }
            }
            OptionDiff::Delete { name, reason } => {
                removed.insert(name.to_ascii_lowercase());
                changes.push(OptionChange::Remove { name, reason });
            }
            OptionDiff::Unmanaged { name, severity } => reports.push(FieldDiff::UnmanagedOption {
                field: desired.name.clone(),
                option: name,
                severity,
            }),
        }
    }

    let mut matched: HashSet<String> = HashSet::new();
    let mut write: Vec<OptionWrite> = Vec::new();
    for option in &desired.options {
        let existing = find_option(&current.options, &option.name).or_else(|| {
            desired
                .renames
                .iter()
                .filter(|(_, target)| target.eq_ignore_ascii_case(&option.name))
                .find_map(|(source, _)| find_option(&current.options, source))
        });
        match existing {
            Some(found) => {
                matched.insert(found.id.clone());
                write.push(OptionWrite {
                    id: Some(found.id.clone()),
                    name: option.name.clone(),
                    color: option.color.unwrap_or(found.color),
                    description: option
                        .description
                        .clone()
                        .unwrap_or_else(|| found.description.clone()),
                });
            }
            None => write.push(OptionWrite {
                id: None,
                name: option.name.clone(),
                color: option.color.unwrap_or(Color::Gray),
                description: option.description.clone().unwrap_or_default(),
            }),
        }
    }
    for option in &current.options {
        if !matched.contains(&option.id) && !removed.contains(&option.name.to_ascii_lowercase()) {
            write.push(OptionWrite {
                id: Some(option.id.clone()),
                name: option.name.clone(),
                color: option.color,
                description: option.description.clone(),
            });
        }
    }

    let kept: Vec<&str> = current
        .options
        .iter()
        .filter(|option| !removed.contains(&option.name.to_ascii_lowercase()))
        .map(|option| option.id.as_str())
        .collect();
    let written: Vec<&str> = write
        .iter()
        .filter_map(|option| option.id.as_deref())
        .collect();
    if kept != written {
        changes.push(OptionChange::Reorder);
    }

    let write = (!changes.is_empty()).then_some(write);
    Ok(OptionsPlan {
        changes,
        write,
        reports,
    })
}

fn find_option<'a>(options: &'a [FieldOption], name: &str) -> Option<&'a FieldOption> {
    options
        .iter()
        .find(|option| option.name.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(id: &str, name: &str) -> FieldOption {
        FieldOption {
            id: id.into(),
            name: name.into(),
            color: Color::Gray,
            description: String::new(),
        }
    }

    fn status(options: &[(&str, &str)]) -> ProjectField {
        ProjectField::new("F_status", "Status", FieldKind::SingleSelect)
            .with_options(options.iter().map(|(id, name)| option(id, name)).collect())
    }

    fn declared(names: &[&str]) -> FieldSpec {
        FieldSpec::new("Status", FieldKind::SingleSelect)
            .with_options(names.iter().map(|name| OptionSpec::named(*name)).collect())
    }

    fn diffs(current: ProjectField, desired: FieldSpec, unmanaged: Unmanaged) -> Vec<FieldDiff> {
        reconcile_fields(&[current], &[desired], &[], &BTreeMap::new(), unmanaged)
            .expect("reconciles")
    }

    #[test]
    fn matching_options_in_order_is_no_drift() {
        let current = status(&[("a", "Todo"), ("b", "Done")]);
        assert!(diffs(current, declared(&["Todo", "Done"]), Unmanaged::Warn).is_empty());
    }

    #[test]
    fn a_missing_option_is_added_and_existing_ids_are_kept() {
        let current = status(&[("a", "Todo"), ("b", "Done")]);
        let found = diffs(
            current,
            declared(&["Todo", "Doing", "Done"]),
            Unmanaged::Warn,
        );
        let [
            FieldDiff::Update {
                changes, options, ..
            },
        ] = found.as_slice()
        else {
            panic!("one update, got {found:?}");
        };
        assert!(changes.contains(&OptionChange::Add("Doing".into())));
        let ids: Vec<Option<&str>> = options
            .as_ref()
            .expect("written")
            .iter()
            .map(|option| option.id.as_deref())
            .collect();
        assert_eq!(ids, [Some("a"), None, Some("b")]);
    }

    #[test]
    fn a_renamed_option_keeps_its_id() {
        let current = status(&[("a", "Todo"), ("b", "Done")]);
        let mut desired = declared(&["Backlog", "Done"]);
        desired.renames.insert("Todo".into(), "Backlog".into());
        let found = diffs(current, desired, Unmanaged::Warn);
        let [
            FieldDiff::Update {
                changes, options, ..
            },
        ] = found.as_slice()
        else {
            panic!("one update, got {found:?}");
        };
        assert_eq!(
            changes,
            &[OptionChange::Rename {
                from: "Todo".into(),
                to: "Backlog".into()
            }]
        );
        let written = options.as_ref().expect("written");
        assert_eq!(written[0].id.as_deref(), Some("a"));
        assert_eq!(written[0].name, "Backlog");
    }

    #[test]
    fn an_undeclared_option_is_reported_kept_and_moved_after_the_declared_ones() {
        let current = status(&[("t", "Triage"), ("a", "Todo"), ("b", "Done")]);
        let found = diffs(current, declared(&["Todo", "Done"]), Unmanaged::Warn);
        assert!(found.contains(&FieldDiff::UnmanagedOption {
            field: "Status".into(),
            option: "Triage".into(),
            severity: Severity::Warn,
        }));
        let Some(FieldDiff::Update {
            changes, options, ..
        }) = found.first()
        else {
            panic!("a reorder update first, got {found:?}");
        };
        assert_eq!(changes, &[OptionChange::Reorder]);
        let names: Vec<&str> = options
            .as_ref()
            .expect("written")
            .iter()
            .map(|option| option.name.as_str())
            .collect();
        assert_eq!(names, ["Todo", "Done", "Triage"]);
    }

    #[test]
    fn an_undeclared_option_already_last_is_only_reported() {
        let current = status(&[("a", "Todo"), ("b", "Done"), ("t", "Triage")]);
        let found = diffs(current, declared(&["Todo", "Done"]), Unmanaged::Error);
        assert_eq!(found.len(), 1);
        assert!(found[0].is_unmanaged_error());
        assert!(!found[0].is_actionable());
    }

    #[test]
    fn prune_and_deprecated_remove_options() {
        let current = status(&[("a", "Todo"), ("x", "Old"), ("b", "Done")]);
        let found = diffs(
            current.clone(),
            declared(&["Todo", "Done"]),
            Unmanaged::Prune,
        );
        let Some(FieldDiff::Update {
            changes, options, ..
        }) = found.first()
        else {
            panic!("an update, got {found:?}");
        };
        assert_eq!(
            changes,
            &[OptionChange::Remove {
                name: "Old".into(),
                reason: DeleteReason::Unmanaged
            }]
        );
        assert_eq!(options.as_ref().expect("written").len(), 2);

        let mut desired = declared(&["Todo", "Done"]);
        desired.deprecated.push("Old".into());
        let found = diffs(current, desired, Unmanaged::Warn);
        assert!(
            found[0]
                .to_string()
                .contains("remove option 'Old' (deprecated")
        );
    }

    #[test]
    fn a_declared_color_or_description_is_compared_and_an_undeclared_one_kept() {
        let mut current = status(&[("a", "Todo")]);
        current.options[0].color = Color::Blue;
        current.options[0].description = "kept".into();
        assert!(diffs(current.clone(), declared(&["Todo"]), Unmanaged::Warn).is_empty());

        let mut desired = declared(&["Todo"]);
        desired.options[0].color = Some(Color::Red);
        let found = diffs(current, desired, Unmanaged::Warn);
        let [FieldDiff::Update { options, .. }] = found.as_slice() else {
            panic!("one update, got {found:?}");
        };
        let written = &options.as_ref().expect("written")[0];
        assert_eq!(written.color, Color::Red);
        assert_eq!(written.description, "kept");
    }

    #[test]
    fn a_kind_mismatch_is_manual() {
        let current = ProjectField::new("F", "Effort", FieldKind::Text);
        let found = diffs(
            current,
            FieldSpec::new("Effort", FieldKind::Number),
            Unmanaged::Prune,
        );
        assert!(found[0].is_manual());
        assert_eq!(
            found[0].to_string(),
            "manual: field 'Effort' is text on GitHub but declared number; GitHub cannot change a field's kind"
        );
    }

    #[test]
    fn missing_fields_are_created_and_builtins_are_never_unmanaged_or_pruned() {
        let current = vec![
            ProjectField::builtin("T", "Title", "TITLE"),
            status(&[("a", "Todo")]),
            ProjectField::new("X", "Extra", FieldKind::Text),
        ];
        let found = reconcile_fields(
            &current,
            &[FieldSpec::new("Effort", FieldKind::Number)],
            &[],
            &BTreeMap::new(),
            Unmanaged::Prune,
        )
        .expect("reconciles");
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].to_string(), "create field 'Effort' (number)");
        assert_eq!(
            found[1].to_string(),
            "delete field 'Extra' (unmanaged; clears its values on every card)"
        );
    }

    #[test]
    fn deprecating_a_builtin_field_is_an_error() {
        let failure = reconcile_fields(
            &[ProjectField::builtin("T", "Title", "TITLE")],
            &[],
            &["Title".into()],
            &BTreeMap::new(),
            Unmanaged::Warn,
        )
        .expect_err("cannot delete Title");
        assert!(failure.to_string().contains("GitHub's own"));
    }

    #[test]
    fn a_renamed_field_is_updated_in_place() {
        let current = ProjectField::new("F", "Points", FieldKind::Number);
        let mut renames = BTreeMap::new();
        renames.insert("Points".to_owned(), "Effort".to_owned());
        let found = reconcile_fields(
            &[current],
            &[FieldSpec::new("Effort", FieldKind::Number)],
            &[],
            &renames,
            Unmanaged::Warn,
        )
        .expect("reconciles");
        assert_eq!(found[0].to_string(), "field 'Points': rename to 'Effort'");
    }

    #[test]
    fn iteration_configuration_is_compared_only_when_declared() {
        let mut current = ProjectField::new("I", "Sprint", FieldKind::Iteration);
        current.iteration = Some(IterationConfig {
            start_date: "2026-01-05".into(),
            duration: 14,
        });
        assert!(
            diffs(
                current.clone(),
                FieldSpec::new("Sprint", FieldKind::Iteration),
                Unmanaged::Warn
            )
            .is_empty()
        );
        let mut desired = FieldSpec::new("Sprint", FieldKind::Iteration);
        desired.iteration = Some(IterationConfig {
            start_date: "2026-01-05".into(),
            duration: 7,
        });
        let found = diffs(current, desired, Unmanaged::Warn);
        assert_eq!(
            found[0].to_string(),
            "field 'Sprint': set iterations to start 2026-01-05 every 7 days"
        );
    }

    #[test]
    fn options_on_a_field_without_options_are_invalid() {
        let field =
            FieldSpec::new("Effort", FieldKind::Number).with_options(vec![OptionSpec::named("1")]);
        assert!(field.validate().is_err());
        assert!(
            FieldSpec::new("Status", FieldKind::Text)
                .validate()
                .is_err()
        );
    }
}
