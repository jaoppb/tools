//! Views and built-in workflows: GitHub has no write API for them, so they are only compared.

use std::fmt;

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

/// A declared view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewSpec {
    /// View name.
    pub name: String,
    /// Layout.
    pub layout: Layout,
    /// The filter, compared only when declared.
    pub filter: Option<String>,
}

/// A view on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectView {
    /// View name.
    pub name: String,
    /// Layout, `None` for one this tool does not know.
    pub layout: Option<Layout>,
    /// Filter, empty when none.
    pub filter: String,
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

/// Drift `sync` cannot fix: the step is printed for a person to take in the Project settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManualDiff {
    /// A declared view does not exist.
    MissingView(ViewSpec),
    /// A view has another layout.
    Layout {
        /// View name.
        name: String,
        /// Layout on GitHub, `None` when unknown.
        current: Option<Layout>,
        /// Declared layout.
        desired: Layout,
    },
    /// A view has another filter.
    Filter {
        /// View name.
        name: String,
        /// Filter on GitHub.
        current: String,
        /// Declared filter.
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
            Self::MissingView(view) => {
                write!(
                    formatter,
                    "manual: create view '{}' ({} layout",
                    view.name, view.layout
                )?;
                if let Some(filter) = &view.filter {
                    write!(formatter, ", filter '{filter}'")?;
                }
                write!(formatter, ")")
            }
            Self::Layout {
                name,
                current,
                desired,
            } => write!(
                formatter,
                "manual: view '{name}': change layout {} -> {desired}",
                current.map_or("unknown", Layout::as_str)
            ),
            Self::Filter {
                name,
                current,
                desired,
            } => write!(
                formatter,
                "manual: view '{name}': change filter '{current}' -> '{desired}'"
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

/// Compares the declared views with the Project's; undeclared views are ignored.
pub(super) fn diff_views(current: &[ProjectView], desired: &[ViewSpec]) -> Vec<ManualDiff> {
    let mut diffs = Vec::new();
    for view in desired {
        let Some(found) = current.iter().find(|have| have.name == view.name) else {
            diffs.push(ManualDiff::MissingView(view.clone()));
            continue;
        };
        if found.layout != Some(view.layout) {
            diffs.push(ManualDiff::Layout {
                name: view.name.clone(),
                current: found.layout,
                desired: view.layout,
            });
        }
        if let Some(filter) = &view.filter
            && filter.trim() != found.filter.trim()
        {
            diffs.push(ManualDiff::Filter {
                name: view.name.clone(),
                current: found.filter.clone(),
                desired: filter.clone(),
            });
        }
    }
    diffs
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

    #[test]
    fn views_compare_layout_and_a_declared_filter() {
        let current = vec![ProjectView {
            name: "Board".into(),
            layout: Some(Layout::Table),
            filter: "is:open".into(),
        }];
        let desired = vec![
            ViewSpec {
                name: "Board".into(),
                layout: Layout::Board,
                filter: Some("is:open label:bug".into()),
            },
            ViewSpec {
                name: "Roadmap".into(),
                layout: Layout::Roadmap,
                filter: None,
            },
        ];
        let lines: Vec<String> = diff_views(&current, &desired)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            lines,
            [
                "manual: view 'Board': change layout table -> board",
                "manual: view 'Board': change filter 'is:open' -> 'is:open label:bug'",
                "manual: create view 'Roadmap' (roadmap layout)",
            ]
        );
    }

    #[test]
    fn an_undeclared_filter_is_not_compared() {
        let current = vec![ProjectView {
            name: "Board".into(),
            layout: Some(Layout::Board),
            filter: "anything".into(),
        }];
        let desired = vec![ViewSpec {
            name: "Board".into(),
            layout: Layout::Board,
            filter: None,
        }];
        assert!(diff_views(&current, &desired).is_empty());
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
