//! The settings of a GitHub Project v2 declared in `tools.toml`: its title, the repositories
//! linked to it, its custom fields with their options, and the read-only views and built-in
//! workflows; and the plan that reconciles a Project with them.
//!
//! A Project belongs to an owner, not to a repository, so there is one specification per run and
//! no per-repository overlay. This layer knows neither TOML nor the GitHub wire format.

mod field;
mod plan;
mod view;

pub use self::field::{
    Color, FieldDiff, FieldKind, FieldOption, FieldSpec, Iteration, IterationConfig, OptionChange,
    OptionSpec, OptionWrite, ProjectField,
};
pub use self::plan::{LinkDiff, ProjectPlan, ProjectState, TitleDiff, Visibility, VisibilityDiff};
pub use self::view::{
    Direction, Layout, ManualDiff, ProjectView, ProjectWorkflow, SortBy, ViewCreate, ViewSpec,
    WorkflowSpec,
};

use std::collections::BTreeMap;

use crate::domain::repo::{RepoPlanError, Unmanaged, validate_collection_spec};

/// The name of the field the workflow engine reads and writes the status of a card through.
pub const STATUS_FIELD: &str = "Status";

/// An error in the declared Project specification or in reconciling it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProjectPlanError {
    /// The specification is inconsistent (a duplicate, a bad rename, options on a field that has
    /// none).
    #[error("invalid [github.project]: {0}")]
    Validation(String),
    /// The Project on GitHub collides with a declared rename.
    #[error("[github.project] reconciliation collision: {0}")]
    Collision(String),
}

impl From<RepoPlanError> for ProjectPlanError {
    fn from(error: RepoPlanError) -> Self {
        match error {
            RepoPlanError::Collision(message) => Self::Collision(message),
            other => Self::Validation(match other {
                RepoPlanError::Validation(message) => message,
                rest => rest.to_string(),
            }),
        }
    }
}

/// The declared Project settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectSpec {
    /// The Project number; `None` until `tools project settings create` has written it.
    pub number: Option<u32>,
    /// The title it must have, when declared.
    pub title: Option<String>,
    /// Whether the Project is public or private, when declared.
    pub visibility: Option<Visibility>,
    /// What to do with undeclared custom fields and undeclared options of declared fields.
    pub unmanaged: Unmanaged,
    /// Custom fields to delete.
    pub deprecated: Vec<String>,
    /// Field renames, from the old name to the declared one.
    pub renames: BTreeMap<String, String>,
    /// The declared fields, in order.
    pub fields: Vec<FieldSpec>,
    /// The declared views (read-only on GitHub).
    pub views: Vec<ViewSpec>,
    /// The declared built-in workflows (read-only on GitHub).
    pub workflows: Vec<WorkflowSpec>,
}

impl ProjectSpec {
    /// A specification of Project `number` that declares nothing else.
    #[must_use]
    pub const fn new(number: u32) -> Self {
        Self {
            number: Some(number),
            title: None,
            visibility: None,
            unmanaged: Unmanaged::Warn,
            deprecated: Vec::new(),
            renames: BTreeMap::new(),
            fields: Vec::new(),
            views: Vec::new(),
            workflows: Vec::new(),
        }
    }

    /// The declared field named `name` (case-insensitive, like GitHub).
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&FieldSpec> {
        self.fields
            .iter()
            .find(|field| field.name.eq_ignore_ascii_case(name))
    }

    /// Checks the specification on its own: names, renames, deprecations and what each kind
    /// may carry.
    ///
    /// # Errors
    ///
    /// [`ProjectPlanError::Validation`] naming the first problem.
    pub fn validate(&self) -> Result<(), ProjectPlanError> {
        if self
            .title
            .as_deref()
            .is_some_and(|title| title.trim().is_empty())
        {
            return Err(ProjectPlanError::Validation(
                "the project title cannot be empty".into(),
            ));
        }
        validate_collection_spec(
            self.fields.iter().map(|field| field.name.as_str()),
            &self.deprecated,
            &self.renames,
        )?;
        for field in &self.fields {
            field.validate()?;
        }
        let mut views = std::collections::BTreeSet::new();
        for view in &self.views {
            view.validate()?;
            if !views.insert(view.name.as_str()) {
                return Err(ProjectPlanError::Validation(format!(
                    "view '{}' is declared twice",
                    view.name
                )));
            }
        }
        let mut workflows = std::collections::BTreeSet::new();
        for workflow in &self.workflows {
            if !workflows.insert(workflow.name.as_str()) {
                return Err(ProjectPlanError::Validation(format!(
                    "workflow '{}' is declared twice",
                    workflow.name
                )));
            }
        }
        Ok(())
    }
}
