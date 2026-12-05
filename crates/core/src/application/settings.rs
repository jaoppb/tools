//! Checking and reconciling the settings of a Project with `[github.project]`.

use std::fmt;

use crate::domain::Repo;
use crate::domain::project::{
    FieldDiff, LinkDiff, ProjectPlan, ProjectPlanError, ProjectSpec, ProjectState, ViewSpec,
    Visibility,
};

/// Port for reading and writing the settings of one Project.
pub trait SettingsPort {
    /// Reads the Project settings.
    ///
    /// # Errors
    ///
    /// [`SettingsError::Read`] when the Project cannot be read.
    fn read(&self) -> Result<ProjectState, SettingsError>;

    /// Sets the Project title.
    ///
    /// # Errors
    ///
    /// [`SettingsError::Write`] when the write fails.
    fn set_title(&self, project: &ProjectState, title: &str) -> Result<(), SettingsError>;

    /// Makes the Project public or private.
    ///
    /// # Errors
    ///
    /// [`SettingsError::Write`] when the write fails.
    fn set_visibility(
        &self,
        project: &ProjectState,
        visibility: Visibility,
    ) -> Result<(), SettingsError>;

    /// Links `repo` to the Project.
    ///
    /// # Errors
    ///
    /// [`SettingsError::Write`] when the write fails.
    fn link(&self, project: &ProjectState, repo: &Repo) -> Result<(), SettingsError>;

    /// Creates, updates or deletes one field.
    ///
    /// # Errors
    ///
    /// [`SettingsError::Write`] when the write fails.
    fn apply_field(&self, project: &ProjectState, diff: &FieldDiff) -> Result<(), SettingsError>;

    /// Creates one view; `project` holds every field the view names.
    ///
    /// # Errors
    ///
    /// [`SettingsError::Write`] when the write fails.
    fn create_view(&self, project: &ProjectState, view: &ViewSpec) -> Result<(), SettingsError>;
}

/// Port for creating a Project.
pub trait CreatePort {
    /// The numbers of the owner's Projects titled exactly `title`.
    ///
    /// # Errors
    ///
    /// [`SettingsError::Read`] when the owner's Projects cannot be listed.
    fn numbers_titled(&self, title: &str) -> Result<Vec<u32>, SettingsError>;

    /// Creates an empty Project titled `title` and returns its number.
    ///
    /// # Errors
    ///
    /// [`SettingsError::Write`] when the Project cannot be created.
    fn create(&self, title: &str) -> Result<u32, SettingsError>;
}

/// Why a Project cannot be created from the declaration.
#[derive(Debug, thiserror::Error)]
pub enum CreateError {
    /// `[github.project]` declares no `title`.
    #[error("declare `title` in [github.project]: it names the Project to create")]
    MissingTitle,
    /// `[github.project]` already names a Project.
    #[error(
        "[github.project] already declares `number = {0}`: remove it to create another Project, or run `tools project settings sync` to reconcile that one"
    )]
    HasNumber(u32),
    /// The owner already has a Project with the title.
    #[error(
        "Project #{number} \"{title}\" already exists: set `number = {number}` in [github.project] and run `tools project settings sync`, or change the title"
    )]
    Exists {
        /// The title.
        title: String,
        /// The number of the Project that has it.
        number: u32,
    },
    /// Listing or creating failed.
    #[error(transparent)]
    Settings(#[from] SettingsError),
}

/// The title `spec` creates a Project with, after checking that it may.
///
/// # Errors
///
/// [`CreateError`] when `spec` declares a number, declares no title, or the owner already has a
/// Project with that title.
pub fn creatable_title<'a, P: CreatePort>(
    port: &P,
    spec: &'a ProjectSpec,
) -> Result<&'a str, CreateError> {
    if let Some(number) = spec.number {
        return Err(CreateError::HasNumber(number));
    }
    let title = spec
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .ok_or(CreateError::MissingTitle)?;
    if let Some(number) = port.numbers_titled(title)?.into_iter().min() {
        return Err(CreateError::Exists {
            title: title.to_owned(),
            number,
        });
    }
    Ok(title)
}

/// Creates the Project `spec` declares and returns its number.
///
/// # Errors
///
/// [`CreateError`] as [`creatable_title`] does, and when the creation fails.
pub fn create_project<P: CreatePort>(port: &P, spec: &ProjectSpec) -> Result<u32, CreateError> {
    let title = creatable_title(port, spec)?;
    Ok(port.create(title)?)
}

/// Whether a run writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsMode {
    /// Report drift, write nothing; fail on any.
    Check,
    /// Write what can be written, then fail while drift only a person can fix remains.
    Apply,
}

/// Why a settings run failed.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The Project could not be read.
    #[error("{0}")]
    Read(String),
    /// The declaration is invalid or collides with the Project.
    #[error(transparent)]
    Plan(#[from] ProjectPlanError),
    /// A write failed.
    #[error("{0}")]
    Write(String),
    /// Drift was found by `check`, or remains after `sync`.
    #[error("{0}")]
    Drift(Box<SettingsOutcome>),
}

/// What a run found and did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsOutcome {
    plan: ProjectPlan,
    mode: SettingsMode,
}

impl SettingsOutcome {
    /// The plan.
    #[must_use]
    pub const fn plan(&self) -> &ProjectPlan {
        &self.plan
    }

    /// The mode it ran in.
    #[must_use]
    pub const fn mode(&self) -> SettingsMode {
        self.mode
    }
}

impl fmt::Display for SettingsOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.plan.has_diffs() {
            return writeln!(formatter, "project settings are in sync");
        }
        write!(formatter, "{}", self.plan)?;
        match self.mode {
            SettingsMode::Check => {
                if self.plan.has_actionable_drift() || self.plan.has_manual_drift() {
                    writeln!(formatter, "drift detected (check failed)")
                } else if self.plan.has_unmanaged_errors() {
                    writeln!(formatter, "undeclared items detected (check failed)")
                } else {
                    writeln!(formatter, "undeclared items reported (warnings only)")
                }
            }
            SettingsMode::Apply => {
                if self.plan.has_actionable_drift() {
                    writeln!(formatter, "project settings updated")?;
                } else {
                    writeln!(formatter, "no changes applied")?;
                }
                if self.plan.has_manual_drift() {
                    writeln!(formatter, "manual steps remain (sync failed)")?;
                } else if self.plan.has_unmanaged_errors() {
                    writeln!(formatter, "undeclared items remain (sync failed)")?;
                }
                Ok(())
            }
        }
    }
}

/// Checks or reconciles one Project with its declaration.
#[derive(Debug)]
pub struct SettingsSync<P> {
    port: P,
    spec: ProjectSpec,
    targets: Vec<Repo>,
}

impl<P: SettingsPort> SettingsSync<P> {
    /// A run of `spec` through `port`, with `targets` the repositories that must be linked.
    #[must_use]
    pub const fn new(port: P, spec: ProjectSpec, targets: Vec<Repo>) -> Self {
        Self {
            port,
            spec,
            targets,
        }
    }

    /// Runs in `mode`.
    ///
    /// # Errors
    ///
    /// [`SettingsError`] when reading, planning or writing fails, and [`SettingsError::Drift`]
    /// when `check` finds drift or `sync` leaves drift a person must fix.
    pub fn run(&self, mode: SettingsMode) -> Result<SettingsOutcome, SettingsError> {
        let state = self.port.read()?;
        let plan = state.plan(&self.spec, &self.targets)?;
        let outcome = SettingsOutcome { plan, mode };
        let plan = &outcome.plan;
        match mode {
            SettingsMode::Check => {
                if plan.has_actionable_drift() || plan.fails_after_sync() {
                    return Err(SettingsError::Drift(Box::new(outcome)));
                }
            }
            SettingsMode::Apply => {
                self.apply(&state, plan)?;
                if plan.fails_after_sync() {
                    return Err(SettingsError::Drift(Box::new(outcome)));
                }
            }
        }
        Ok(outcome)
    }

    /// Title, then visibility, then links, then field creates and updates, then deletions, then views (on a fresh
    /// read when fields changed, so a view can name a field this run created).
    fn apply(&self, state: &ProjectState, plan: &ProjectPlan) -> Result<(), SettingsError> {
        if let Some(title) = plan.title() {
            self.port.set_title(state, &title.desired)?;
        }
        if let Some(visibility) = plan.visibility() {
            self.port.set_visibility(state, visibility.desired)?;
        }
        for link in plan.links() {
            if let LinkDiff::Link(repo) = link {
                self.port.link(state, repo)?;
            }
        }
        let (deletes, writes): (Vec<&FieldDiff>, Vec<&FieldDiff>) = plan
            .fields()
            .iter()
            .filter(|diff| diff.is_actionable())
            .partition(|diff| matches!(diff, FieldDiff::Delete { .. }));
        let changed = !writes.is_empty() || !deletes.is_empty();
        for diff in writes.into_iter().chain(deletes) {
            self.port.apply_field(state, diff)?;
        }
        if plan.views().is_empty() {
            return Ok(());
        }
        let fresh = if changed {
            self.port.read()?
        } else {
            state.clone()
        };
        for view in plan.views() {
            self.port.create_view(&fresh, &view.0)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::domain::project::{
        FieldKind, FieldSpec, Layout, OptionSpec, ProjectField, ProjectView, ViewSpec,
    };
    use crate::domain::repo::Unmanaged;

    struct Fake {
        state: ProjectState,
        writes: Mutex<Vec<String>>,
    }

    impl Fake {
        fn new(state: ProjectState) -> Self {
            Self {
                state,
                writes: Mutex::new(Vec::new()),
            }
        }

        fn writes(&self) -> Vec<String> {
            self.writes.lock().expect("unpoisoned").clone()
        }
    }

    impl SettingsPort for &Fake {
        fn read(&self) -> Result<ProjectState, SettingsError> {
            Ok(self.state.clone())
        }

        fn set_title(&self, _: &ProjectState, title: &str) -> Result<(), SettingsError> {
            self.writes
                .lock()
                .expect("unpoisoned")
                .push(format!("title {title}"));
            Ok(())
        }

        fn set_visibility(
            &self,
            _: &ProjectState,
            visibility: Visibility,
        ) -> Result<(), SettingsError> {
            self.writes
                .lock()
                .expect("unpoisoned")
                .push(format!("visibility {visibility}"));
            Ok(())
        }

        fn link(&self, _: &ProjectState, repo: &Repo) -> Result<(), SettingsError> {
            self.writes
                .lock()
                .expect("unpoisoned")
                .push(format!("link {}", repo.name()));
            Ok(())
        }

        fn apply_field(&self, _: &ProjectState, diff: &FieldDiff) -> Result<(), SettingsError> {
            self.writes
                .lock()
                .expect("unpoisoned")
                .push(diff.to_string());
            Ok(())
        }

        fn create_view(&self, _: &ProjectState, view: &ViewSpec) -> Result<(), SettingsError> {
            self.writes
                .lock()
                .expect("unpoisoned")
                .push(format!("view {}", view.name));
            Ok(())
        }
    }

    fn state() -> ProjectState {
        let mut state = ProjectState::new("PVT", 10, "Old");
        state.repositories = vec![Repo::new("o", "tools")];
        state.fields = vec![
            ProjectField::new("S", "Status", FieldKind::SingleSelect),
            ProjectField::new("X", "Gone", FieldKind::Text),
        ];
        state
    }

    fn spec() -> ProjectSpec {
        let mut spec = ProjectSpec::new(10);
        spec.title = Some("Tools".into());
        spec.deprecated = vec!["Gone".into()];
        spec.fields = vec![
            FieldSpec::new("Status", FieldKind::SingleSelect)
                .with_options(vec![OptionSpec::named("Todo")]),
            FieldSpec::new("Effort", FieldKind::Number),
        ];
        spec
    }

    struct Owner {
        existing: Vec<u32>,
    }

    impl CreatePort for Owner {
        fn numbers_titled(&self, _: &str) -> Result<Vec<u32>, SettingsError> {
            Ok(self.existing.clone())
        }

        fn create(&self, _: &str) -> Result<u32, SettingsError> {
            Ok(42)
        }
    }

    fn declared(number: Option<u32>, title: Option<&str>) -> ProjectSpec {
        let mut spec = ProjectSpec::new(0);
        spec.number = number;
        spec.title = title.map(str::to_owned);
        spec
    }

    #[test]
    fn a_project_is_created_only_from_a_title_and_no_number() {
        let owner = Owner { existing: vec![] };
        assert_eq!(
            create_project(&owner, &declared(None, Some("Tools"))).expect("creates"),
            42
        );
        assert!(matches!(
            create_project(&owner, &declared(None, None)),
            Err(CreateError::MissingTitle)
        ));
        assert!(matches!(
            create_project(&owner, &declared(None, Some("  "))),
            Err(CreateError::MissingTitle)
        ));
        assert!(matches!(
            create_project(&owner, &declared(Some(3), Some("Tools"))),
            Err(CreateError::HasNumber(3))
        ));
    }

    #[test]
    fn a_title_the_owner_already_has_is_refused_naming_its_number() {
        let owner = Owner {
            existing: vec![9, 4],
        };
        let failure = create_project(&owner, &declared(None, Some("Tools"))).expect_err("exists");
        assert!(matches!(failure, CreateError::Exists { number: 4, .. }));
        assert!(failure.to_string().contains("number = 4"));
    }

    #[test]
    fn sync_makes_the_project_public_before_the_rest() {
        let fake = Fake::new(state());
        let mut declared = spec();
        declared.visibility = Some(Visibility::Public);
        let sync = SettingsSync::new(&fake, declared, vec![Repo::new("o", "tools")]);
        let _ = sync.run(SettingsMode::Apply);
        let writes = fake.writes();
        assert_eq!(writes[1], "visibility public", "{writes:?}");
    }

    #[test]
    fn check_writes_nothing_and_fails_on_drift() {
        let fake = Fake::new(state());
        let sync = SettingsSync::new(&fake, spec(), vec![Repo::new("o", "tools")]);
        let Err(SettingsError::Drift(outcome)) = sync.run(SettingsMode::Check) else {
            panic!("drift expected");
        };
        assert!(
            outcome
                .to_string()
                .ends_with("drift detected (check failed)\n")
        );
        assert!(fake.writes().is_empty());
    }

    #[test]
    fn sync_writes_title_links_and_fields_with_deletions_last() {
        let fake = Fake::new(state());
        let sync = SettingsSync::new(
            &fake,
            spec(),
            vec![Repo::new("o", "tools"), Repo::new("o", "app")],
        );
        let outcome = sync
            .run(SettingsMode::Apply)
            .expect("nothing manual remains");
        assert_eq!(
            fake.writes(),
            [
                "title Tools",
                "link app",
                "field 'Status': add option 'Todo'",
                "create field 'Effort' (number)",
                "delete field 'Gone' (deprecated; clears its values on every card)",
            ]
        );
        assert!(outcome.to_string().ends_with("project settings updated\n"));
    }

    #[test]
    fn sync_applies_the_rest_then_fails_on_manual_steps() {
        let mut current = state();
        current.views.push(ProjectView {
            name: "Board".into(),
            layout: Some(Layout::Table),
            ..ProjectView::default()
        });
        let mut declared = spec();
        declared.views.push(ViewSpec::new("Board", Layout::Board));
        let fake = Fake::new(current);
        let sync = SettingsSync::new(&fake, declared, vec![Repo::new("o", "tools")]);
        let Err(SettingsError::Drift(outcome)) = sync.run(SettingsMode::Apply) else {
            panic!("manual drift fails the sync");
        };
        assert_eq!(fake.writes().len(), 4);
        let text = outcome.to_string();
        assert!(
            text.contains("manual: view 'Board': change layout 'table' -> 'board'"),
            "{text}"
        );
        assert!(
            text.ends_with("manual steps remain (sync failed)\n"),
            "{text}"
        );
    }

    #[test]
    fn sync_creates_a_missing_view_last_with_board_columns_from_status() {
        let mut declared = spec();
        declared.views.push(ViewSpec::new("Board", Layout::Board));
        let fake = Fake::new(state());
        let outcome = SettingsSync::new(&fake, declared, vec![Repo::new("o", "tools")])
            .run(SettingsMode::Apply)
            .expect("a created view leaves nothing manual");
        assert_eq!(fake.writes().last().map(String::as_str), Some("view Board"));
        assert_eq!(
            outcome.plan().views()[0].0.vertical_group_by.as_deref(),
            Some("Status")
        );
        assert!(
            outcome
                .to_string()
                .contains("create view 'Board' (board layout, columns from Status)")
        );
    }

    #[test]
    fn warnings_alone_pass_check() {
        let mut declared = ProjectSpec::new(10);
        declared.unmanaged = Unmanaged::Warn;
        let fake = Fake::new(state());
        let outcome = SettingsSync::new(&fake, declared, vec![Repo::new("o", "tools")])
            .run(SettingsMode::Check)
            .expect("warnings pass");
        assert!(
            outcome
                .to_string()
                .ends_with("undeclared items reported (warnings only)\n")
        );
    }

    #[test]
    fn a_project_in_sync_says_so() {
        let mut current = state();
        current.fields.truncate(1);
        current.title = "Tools".into();
        let mut declared = ProjectSpec::new(10);
        declared.title = Some("Tools".into());
        let fake = Fake::new(current);
        let outcome = SettingsSync::new(&fake, declared, vec![Repo::new("o", "tools")])
            .run(SettingsMode::Check)
            .expect("in sync");
        assert_eq!(outcome.to_string(), "project settings are in sync\n");
    }
}
