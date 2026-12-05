//! Views and built-in workflows. GitHub can create a view but neither update nor delete one, and
//! has no write API for workflows: a missing view is created, every other difference is a manual
//! step.

use std::fmt;

use crate::domain::project::{ProjectField, ProjectPlanError, STATUS_FIELD};

/// The layout of a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// A board of columns.
    Board,
    /// A table.
    Table,
    /// A roadmap.
    Roadmap,
}

impl Layout {
    /// The `tools.toml` spelling: `board`, `table`, `roadmap`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Board => "board",
            Self::Table => "table",
            Self::Roadmap => "roadmap",
        }
    }
}

impl fmt::Display for Layout {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A sort direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Ascending.
    Asc,
    /// Descending.
    Desc,
}

impl Direction {
    /// `asc` or `desc`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Asc => "asc",
            Self::Desc => "desc",
        }
    }
}

/// One sort criterion: a field and a direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SortBy {
    /// Field name.
    pub field: String,
    /// Direction.
    pub direction: Direction,
}

impl fmt::Display for SortBy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.field, self.direction.as_str())
    }
}

/// A declared view. Every optional part is compared only when declared; fields are named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewSpec {
    /// View name.
    pub name: String,
    /// Layout.
    pub layout: Layout,
    /// The filter.
    pub filter: Option<String>,
    /// The visible fields, in order (table and board).
    pub visible_fields: Option<Vec<String>>,
    /// The sort criteria, in order.
    pub sort_by: Option<Vec<SortBy>>,
    /// The field rows are grouped by.
    pub group_by: Option<String>,
    /// The field a board's columns come from; a created board defaults to `Status`.
    pub vertical_group_by: Option<String>,
}

impl ViewSpec {
    /// A view of `layout` with nothing else declared.
    #[must_use]
    pub fn new(name: impl Into<String>, layout: Layout) -> Self {
        Self {
            name: name.into(),
            layout,
            filter: None,
            visible_fields: None,
            sort_by: None,
            group_by: None,
            vertical_group_by: None,
        }
    }

    /// The field names the view uses.
    pub fn field_names(&self) -> impl Iterator<Item = &str> {
        self.visible_fields
            .iter()
            .flatten()
            .map(String::as_str)
            .chain(
                self.sort_by
                    .iter()
                    .flatten()
                    .map(|sort| sort.field.as_str()),
            )
            .chain(self.group_by.as_deref())
            .chain(self.vertical_group_by.as_deref())
    }

    /// The view as created: a board without a declared column field is grouped by `Status`.
    #[must_use]
    pub fn for_creation(&self) -> Self {
        let mut view = self.clone();
        if view.layout == Layout::Board && view.vertical_group_by.is_none() {
            view.vertical_group_by = Some(STATUS_FIELD.to_owned());
        }
        view
    }

    pub(super) fn validate(&self) -> Result<(), ProjectPlanError> {
        let name = &self.name;
        if self.layout == Layout::Roadmap && self.visible_fields.is_some() {
            return Err(ProjectPlanError::Validation(format!(
                "view '{name}': a roadmap has no visible_fields"
            )));
        }
        if self.layout != Layout::Board && self.vertical_group_by.is_some() {
            return Err(ProjectPlanError::Validation(format!(
                "view '{name}': only a board has vertical_group_by"
            )));
        }
        Ok(())
    }
}

/// A view on GitHub, its fields by name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProjectView {
    /// View name.
    pub name: String,
    /// Layout, `None` for one this tool does not know.
    pub layout: Option<Layout>,
    /// Filter, empty when none.
    pub filter: String,
    /// Visible fields, in order.
    pub visible_fields: Vec<String>,
    /// Sort criteria, in order.
    pub sort_by: Vec<SortBy>,
    /// Row grouping fields.
    pub group_by: Vec<String>,
    /// Column grouping fields.
    pub vertical_group_by: Vec<String>,
}

/// A declared built-in workflow (auto-add, item closed, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowSpec {
    /// Workflow name, as GitHub shows it.
    pub name: String,
    /// Whether it must be enabled.
    pub enabled: bool,
}

/// A built-in workflow on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectWorkflow {
    /// Workflow name.
    pub name: String,
    /// Whether it is enabled.
    pub enabled: bool,
}

/// Drift `sync` cannot fix: the step is printed for a person to take in the Project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManualDiff {
    /// A view differs from its declaration in one part.
    View {
        /// View name.
        name: String,
        /// The part: `layout`, `filter`, `visible fields`, `sort`, `group by`, `column field`.
        part: &'static str,
        /// The part on GitHub, as shown.
        current: String,
        /// The declared part, as shown.
        desired: String,
    },
    /// A declared workflow does not exist.
    MissingWorkflow(String),
    /// A workflow is enabled where it must be disabled, or the other way round.
    Workflow {
        /// Workflow name.
        name: String,
        /// Whether it must be enabled.
        enabled: bool,
    },
}

impl fmt::Display for ManualDiff {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::View {
                name,
                part,
                current,
                desired,
            } => write!(
                formatter,
                "manual: view '{name}': change {part} '{current}' -> '{desired}' (GitHub cannot update a view)"
            ),
            Self::MissingWorkflow(name) => write!(
                formatter,
                "manual: workflow '{name}' does not exist on the Project"
            ),
            Self::Workflow { name, enabled } => write!(
                formatter,
                "manual: {} workflow '{name}'",
                if *enabled { "enable" } else { "disable" }
            ),
        }
    }
}

/// A view `sync` creates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewCreate(pub ViewSpec);

impl fmt::Display for ViewCreate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let view = &self.0;
        let mut parts = vec![format!("{} layout", view.layout)];
        if let Some(filter) = &view.filter {
            parts.push(format!("filter '{filter}'"));
        }
        if let Some(fields) = &view.visible_fields {
            parts.push(format!("fields {}", fields.join(", ")));
        }
        if let Some(sort) = &view.sort_by {
            parts.push(format!("sorted by {}", join(sort)));
        }
        if let Some(group) = &view.group_by {
            parts.push(format!("grouped by {group}"));
        }
        if let Some(column) = &view.vertical_group_by {
            parts.push(format!("columns from {column}"));
        }
        write!(
            formatter,
            "create view '{}' ({})",
            view.name,
            parts.join(", ")
        )
    }
}

fn join<T: ToString>(items: &[T]) -> String {
    items
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn same_names(left: &[String], right: &[String]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(one, other)| one.eq_ignore_ascii_case(other))
}

/// Compares the declared views with the Project's: a missing one is created, every declared part
/// that differs on an existing one is a manual step; undeclared views are ignored.
///
/// # Errors
///
/// [`ProjectPlanError::Validation`] when a view names a field that is neither on the Project nor
/// declared.
pub(super) fn diff_views(
    current: &[ProjectView],
    desired: &[ViewSpec],
    fields: &[ProjectField],
    declared: &[String],
) -> Result<(Vec<ViewCreate>, Vec<ManualDiff>), ProjectPlanError> {
    let mut creates = Vec::new();
    let mut manual = Vec::new();
    for view in desired {
        if let Some(unknown) = view.field_names().find(|name| {
            !fields
                .iter()
                .any(|field| field.name.eq_ignore_ascii_case(name))
                && !declared
                    .iter()
                    .any(|field| field.eq_ignore_ascii_case(name))
        }) {
            return Err(ProjectPlanError::Validation(format!(
                "view '{}' names field '{unknown}', which is neither on the Project nor declared",
                view.name
            )));
        }
        let Some(found) = current.iter().find(|have| have.name == view.name) else {
            creates.push(ViewCreate(view.for_creation()));
            continue;
        };
        let mut differ = |part: &'static str, current: String, desired: String| {
            manual.push(ManualDiff::View {
                name: view.name.clone(),
                part,
                current,
                desired,
            });
        };
        if found.layout != Some(view.layout) {
            differ(
                "layout",
                found.layout.map_or("unknown", Layout::as_str).to_owned(),
                view.layout.to_string(),
            );
        }
        if let Some(filter) = &view.filter
            && filter.trim() != found.filter.trim()
        {
            differ("filter", found.filter.clone(), filter.clone());
        }
        if let Some(fields) = &view.visible_fields
            && !same_names(fields, &found.visible_fields)
        {
            differ(
                "visible fields",
                found.visible_fields.join(", "),
                fields.join(", "),
            );
        }
        if let Some(sort) = &view.sort_by {
            let same = sort.len() == found.sort_by.len()
                && sort.iter().zip(&found.sort_by).all(|(want, have)| {
                    want.field.eq_ignore_ascii_case(&have.field) && want.direction == have.direction
                });
            if !same {
                differ("sort", join(&found.sort_by), join(sort));
            }
        }
        if let Some(group) = &view.group_by
            && !same_names(std::slice::from_ref(group), &found.group_by)
        {
            differ("group by", found.group_by.join(", "), group.clone());
        }
        if let Some(column) = &view.vertical_group_by
            && !same_names(std::slice::from_ref(column), &found.vertical_group_by)
        {
            differ(
                "column field",
                found.vertical_group_by.join(", "),
                column.clone(),
            );
        }
    }
    Ok((creates, manual))
}

/// Compares the declared workflows with the Project's; undeclared workflows are ignored.
pub(super) fn diff_workflows(
    current: &[ProjectWorkflow],
    desired: &[WorkflowSpec],
) -> Vec<ManualDiff> {
    desired
        .iter()
        .filter_map(|workflow| {
            match current
                .iter()
                .find(|have| have.name.eq_ignore_ascii_case(&workflow.name))
            {
                None => Some(ManualDiff::MissingWorkflow(workflow.name.clone())),
                Some(found) if found.enabled != workflow.enabled => Some(ManualDiff::Workflow {
                    name: workflow.name.clone(),
                    enabled: workflow.enabled,
                }),
                Some(_) => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::FieldKind;

    fn fields() -> Vec<ProjectField> {
        vec![
            ProjectField::builtin("T", "Title", "TITLE"),
            ProjectField::new("S", "Status", FieldKind::SingleSelect),
        ]
    }

    fn lines(current: &[ProjectView], desired: &[ViewSpec]) -> Vec<String> {
        let (creates, manual) =
            diff_views(current, desired, &fields(), &["Priority".to_owned()]).expect("valid");
        creates
            .iter()
            .map(ToString::to_string)
            .chain(manual.iter().map(ToString::to_string))
            .collect()
    }

    #[test]
    fn a_missing_view_is_created_and_a_board_defaults_its_columns_to_status() {
        let mut table = ViewSpec::new("Triage", Layout::Table);
        table.sort_by = Some(vec![SortBy {
            field: "Priority".into(),
            direction: Direction::Desc,
        }]);
        assert_eq!(
            lines(&[], &[ViewSpec::new("Board", Layout::Board), table]),
            [
                "create view 'Board' (board layout, columns from Status)",
                "create view 'Triage' (table layout, sorted by Priority desc)",
            ]
        );
    }

    #[test]
    fn an_existing_view_compares_each_declared_part() {
        let current = vec![ProjectView {
            name: "Board".into(),
            layout: Some(Layout::Table),
            filter: "is:open".into(),
            visible_fields: vec!["Title".into()],
            ..ProjectView::default()
        }];
        let mut desired = ViewSpec::new("Board", Layout::Board);
        desired.filter = Some("is:open label:bug".into());
        desired.visible_fields = Some(vec!["Title".into(), "Status".into()]);
        desired.vertical_group_by = Some("Status".into());
        assert_eq!(
            lines(&current, &[desired]),
            [
                "manual: view 'Board': change layout 'table' -> 'board' (GitHub cannot update a view)",
                "manual: view 'Board': change filter 'is:open' -> 'is:open label:bug' (GitHub cannot update a view)",
                "manual: view 'Board': change visible fields 'Title' -> 'Title, Status' (GitHub cannot update a view)",
                "manual: view 'Board': change column field '' -> 'Status' (GitHub cannot update a view)",
            ]
        );
    }

    #[test]
    fn undeclared_parts_are_not_compared() {
        let current = vec![ProjectView {
            name: "Board".into(),
            layout: Some(Layout::Board),
            filter: "anything".into(),
            vertical_group_by: vec!["Status".into()],
            ..ProjectView::default()
        }];
        assert!(lines(&current, &[ViewSpec::new("Board", Layout::Board)]).is_empty());
    }

    #[test]
    fn a_view_naming_an_unknown_field_is_invalid() {
        let mut view = ViewSpec::new("Board", Layout::Board);
        view.group_by = Some("Nope".into());
        let failure = diff_views(&[], &[view], &fields(), &[]).expect_err("unknown field");
        assert!(failure.to_string().contains("'Nope'"));
    }

    #[test]
    fn layout_specific_keys_are_checked() {
        let mut roadmap = ViewSpec::new("R", Layout::Roadmap);
        roadmap.visible_fields = Some(vec!["Title".into()]);
        assert!(roadmap.validate().is_err());
        let mut table = ViewSpec::new("T", Layout::Table);
        table.vertical_group_by = Some("Status".into());
        assert!(table.validate().is_err());
    }

    #[test]
    fn workflows_compare_their_enabled_state() {
        let current = vec![ProjectWorkflow {
            name: "Auto-add to project".into(),
            enabled: false,
        }];
        let desired = vec![
            WorkflowSpec {
                name: "Auto-add to project".into(),
                enabled: true,
            },
            WorkflowSpec {
                name: "Nope".into(),
                enabled: true,
            },
        ];
        let lines: Vec<String> = diff_workflows(&current, &desired)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            lines,
            [
                "manual: enable workflow 'Auto-add to project'",
                "manual: workflow 'Nope' does not exist on the Project",
            ]
        );
    }
}
