//! `[github.project]`: the Project number, and the settings `tools project settings` reconciles.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer};

use super::UnmanagedConfig;
use crate::domain::project::{
    Color, Direction, FieldKind, FieldSpec, IterationConfig, Layout, OptionSpec, ProjectPlanError,
    ProjectSpec, SortBy, ViewSpec, Visibility, WorkflowSpec,
};

/// The `visibility` of `[github.project]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum VisibilityConfig {
    Public,
    Private,
}

impl From<VisibilityConfig> for Visibility {
    fn from(visibility: VisibilityConfig) -> Self {
        match visibility {
            VisibilityConfig::Public => Self::Public,
            VisibilityConfig::Private => Self::Private,
        }
    }
}

/// The `[github.project]` table.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    /// Project number, if used.
    #[serde(default)]
    number: Option<u32>,
    /// Project title, if declared.
    #[serde(default)]
    title: Option<String>,
    /// Whether the Project is public or private, if declared.
    #[serde(default)]
    visibility: Option<VisibilityConfig>,
    /// What to do with undeclared custom fields and options (default `warn`).
    #[serde(default)]
    unmanaged: Option<UnmanagedConfig>,
    /// Custom fields to delete.
    #[serde(default)]
    deprecated: Vec<String>,
    /// Field renames, old name to declared name.
    #[serde(default)]
    renames: BTreeMap<String, String>,
    /// Declared fields.
    #[serde(default)]
    fields: Vec<FieldConfig>,
    /// Declared views.
    #[serde(default)]
    views: Vec<ViewConfig>,
    /// Declared built-in workflows.
    #[serde(default)]
    workflows: Vec<WorkflowConfig>,
}

impl ProjectConfig {
    /// The Project number.
    #[must_use]
    pub const fn number(&self) -> Option<u32> {
        self.number
    }

    /// Whether a key other than `number` is set.
    fn declares_settings(&self) -> bool {
        self.title.is_some()
            || self.visibility.is_some()
            || self.unmanaged.is_some()
            || !self.deprecated.is_empty()
            || !self.renames.is_empty()
            || !self.fields.is_empty()
            || !self.views.is_empty()
            || !self.workflows.is_empty()
    }

    /// The declared settings, `None` when the table declares nothing. Without a `number` the
    /// Project does not exist yet: `tools project settings create` makes it from them.
    ///
    /// # Errors
    ///
    /// [`ProjectPlanError::Validation`] when a value is malformed.
    pub fn spec(&self) -> Result<Option<ProjectSpec>, ProjectPlanError> {
        let number = self.number;
        if number.is_none() && !self.declares_settings() {
            return Ok(None);
        }
        let fields = self
            .fields
            .iter()
            .map(FieldConfig::spec)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(ProjectSpec {
            number,
            title: self.title.clone(),
            visibility: self.visibility.map(Visibility::from),
            unmanaged: self.unmanaged.unwrap_or(UnmanagedConfig::Warn).into(),
            deprecated: self.deprecated.clone(),
            renames: self.renames.clone(),
            fields,
            views: self.views.iter().map(ViewConfig::spec).collect(),
            workflows: self
                .workflows
                .iter()
                .map(|workflow| WorkflowSpec {
                    name: workflow.name.clone(),
                    enabled: workflow.enabled,
                })
                .collect(),
        }))
    }
}

/// The `kind` of a `[[github.project.fields]]` entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum KindConfig {
    Text,
    Number,
    Date,
    SingleSelect,
    MultiSelect,
    Iteration,
}

impl From<KindConfig> for FieldKind {
    fn from(kind: KindConfig) -> Self {
        match kind {
            KindConfig::Text => Self::Text,
            KindConfig::Number => Self::Number,
            KindConfig::Date => Self::Date,
            KindConfig::SingleSelect => Self::SingleSelect,
            KindConfig::MultiSelect => Self::MultiSelect,
            KindConfig::Iteration => Self::Iteration,
        }
    }
}

/// One `[[github.project.fields]]` entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldConfig {
    name: String,
    kind: KindConfig,
    #[serde(default)]
    options: Vec<OptionConfig>,
    #[serde(default)]
    renames: BTreeMap<String, String>,
    #[serde(default)]
    deprecated: Vec<String>,
    #[serde(default)]
    start_date: Option<String>,
    #[serde(default)]
    duration: Option<u32>,
}

impl FieldConfig {
    fn spec(&self) -> Result<FieldSpec, ProjectPlanError> {
        let iteration = match (&self.start_date, self.duration) {
            (None, None) => None,
            (Some(start_date), Some(duration)) => {
                if !is_date(start_date) {
                    return Err(ProjectPlanError::Validation(format!(
                        "field '{}': start_date '{start_date}' is not a YYYY-MM-DD date",
                        self.name
                    )));
                }
                Some(IterationConfig {
                    start_date: start_date.clone(),
                    duration,
                })
            }
            _ => {
                return Err(ProjectPlanError::Validation(format!(
                    "field '{}': start_date and duration are declared together",
                    self.name
                )));
            }
        };
        Ok(FieldSpec {
            name: self.name.clone(),
            kind: self.kind.into(),
            options: self.options.iter().map(OptionConfig::spec).collect(),
            renames: self.renames.clone(),
            deprecated: self.deprecated.clone(),
            iteration,
        })
    }
}

fn is_date(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// An option: a bare name or a table with a color and a description.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum OptionConfig {
    Name(String),
    Full(FullOptionConfig),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct FullOptionConfig {
    name: String,
    #[serde(default, deserialize_with = "color")]
    color: Option<Color>,
    #[serde(default)]
    description: Option<String>,
}

fn color<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Color>, D::Error> {
    let raw = String::deserialize(deserializer)?;
    Color::parse(&raw).map(Some).ok_or_else(|| {
        let names: Vec<String> = Color::ALL.iter().map(ToString::to_string).collect();
        serde::de::Error::custom(format!(
            "unknown color '{raw}', expected one of {}",
            names.join(", ")
        ))
    })
}

impl OptionConfig {
    fn spec(&self) -> OptionSpec {
        match self {
            Self::Name(name) => OptionSpec::named(name.clone()),
            Self::Full(full) => OptionSpec {
                name: full.name.clone(),
                color: full.color,
                description: full.description.clone(),
            },
        }
    }
}

/// The `layout` of a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum LayoutConfig {
    Board,
    Table,
    Roadmap,
}

/// One `[[github.project.views]]` entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewConfig {
    name: String,
    layout: LayoutConfig,
    #[serde(default)]
    filter: Option<String>,
    #[serde(default)]
    visible_fields: Option<Vec<String>>,
    /// `[["Priority", "desc"], ["Title", "asc"]]`.
    #[serde(default)]
    sort_by: Option<Vec<(String, DirectionConfig)>>,
    #[serde(default)]
    group_by: Option<String>,
    #[serde(default)]
    vertical_group_by: Option<String>,
}

/// A sort direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum DirectionConfig {
    Asc,
    Desc,
}

impl ViewConfig {
    fn spec(&self) -> ViewSpec {
        ViewSpec {
            name: self.name.clone(),
            layout: match self.layout {
                LayoutConfig::Board => Layout::Board,
                LayoutConfig::Table => Layout::Table,
                LayoutConfig::Roadmap => Layout::Roadmap,
            },
            filter: self.filter.clone(),
            visible_fields: self.visible_fields.clone(),
            sort_by: self.sort_by.as_ref().map(|criteria| {
                criteria
                    .iter()
                    .map(|(field, direction)| SortBy {
                        field: field.clone(),
                        direction: match direction {
                            DirectionConfig::Asc => Direction::Asc,
                            DirectionConfig::Desc => Direction::Desc,
                        },
                    })
                    .collect()
            }),
            group_by: self.group_by.clone(),
            vertical_group_by: self.vertical_group_by.clone(),
        }
    }
}

/// One `[[github.project.workflows]]` entry.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkflowConfig {
    name: String,
    enabled: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(toml: &str) -> Result<Option<ProjectSpec>, ProjectPlanError> {
        let config: ProjectConfig = toml::from_str(toml).expect("parses");
        config.spec()
    }

    #[test]
    fn reads_fields_options_views_and_workflows() {
        let spec = spec(
            r#"
            number = 10
            title = "Tools"
            unmanaged = "error"
            renames = { Points = "Effort" }

            [[fields]]
            name = "Status"
            kind = "single_select"
            options = ["Backlog", { name = "Done", color = "Green", description = "Shipped" }]
            renames = { Todo = "Backlog" }

            [[fields]]
            name = "Effort"
            kind = "number"

            [[fields]]
            name = "Sprint"
            kind = "iteration"
            start_date = "2026-01-05"
            duration = 14

            [[views]]
            name = "Board"
            layout = "board"
            filter = "is:open"
            visible_fields = ["Title", "Effort"]
            sort_by = [["Effort", "desc"]]
            group_by = "Status"
            vertical_group_by = "Status"

            [[workflows]]
            name = "Auto-add to project"
            enabled = true
            "#,
        )
        .expect("valid")
        .expect("declared");
        assert_eq!(spec.number, Some(10));
        assert_eq!(spec.title.as_deref(), Some("Tools"));
        assert_eq!(spec.unmanaged, crate::domain::repo::Unmanaged::Error);
        let status = spec.field("status").expect("declared");
        assert_eq!(status.options[1].color, Some(Color::Green));
        assert_eq!(status.renames["Todo"], "Backlog");
        assert_eq!(spec.fields[2].iteration.as_ref().expect("set").duration, 14);
        assert_eq!(spec.views[0].layout, Layout::Board);
        assert_eq!(
            spec.views[0].sort_by.as_deref(),
            Some(
                &[SortBy {
                    field: "Effort".into(),
                    direction: Direction::Desc
                }][..]
            )
        );
        assert_eq!(spec.views[0].vertical_group_by.as_deref(), Some("Status"));
        assert!(spec.workflows[0].enabled);
    }

    #[test]
    fn a_bare_number_declares_nothing_else_and_no_table_declares_nothing() {
        let spec = spec("number = 4").expect("valid").expect("declared");
        assert!(spec.fields.is_empty() && spec.title.is_none());
        assert_eq!(spec_of_default(), None);
    }

    fn spec_of_default() -> Option<ProjectSpec> {
        ProjectConfig::default().spec().expect("valid")
    }

    #[test]
    fn settings_without_a_number_describe_a_project_to_create() {
        let spec = spec("title = \"Tools\"\nvisibility = \"public\"")
            .expect("valid")
            .expect("declared");
        assert_eq!(spec.number, None);
        assert_eq!(spec.title.as_deref(), Some("Tools"));
        assert_eq!(spec.visibility, Some(Visibility::Public));
        let bad: Result<ProjectConfig, _> = toml::from_str("visibility = \"internal\"");
        assert!(bad.is_err());
    }

    #[test]
    fn malformed_values_are_rejected() {
        let bad_color: Result<ProjectConfig, _> = toml::from_str(
            "number = 1\n[[fields]]\nname = \"S\"\nkind = \"single_select\"\noptions = [{ name = \"A\", color = \"teal\" }]\n",
        );
        assert!(bad_color.is_err());
        let bad_kind: Result<ProjectConfig, _> =
            toml::from_str("number = 1\n[[fields]]\nname = \"S\"\nkind = \"checkbox\"\n");
        assert!(bad_kind.is_err());
        let unknown: Result<ProjectConfig, _> = toml::from_str("number = 1\nprune = true\n");
        assert!(unknown.is_err());
        assert!(
            spec("number = 1\n[[fields]]\nname = \"I\"\nkind = \"iteration\"\nduration = 7\n")
                .is_err()
        );
        assert!(
            spec("number = 1\n[[fields]]\nname = \"I\"\nkind = \"iteration\"\nstart_date = \"5 Jan\"\nduration = 7\n")
                .is_err()
        );
    }
}
