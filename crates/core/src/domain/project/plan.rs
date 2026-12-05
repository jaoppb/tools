//! The Project as read from GitHub and the plan that reconciles it with the declaration.

use std::fmt;

use crate::domain::Repo;
use crate::domain::project::field::reconcile_fields;
use crate::domain::project::view::{diff_views, diff_workflows};
use crate::domain::project::{
    FieldDiff, ManualDiff, ProjectField, ProjectPlanError, ProjectSpec, ProjectView,
    ProjectWorkflow, ViewCreate,
};

/// The Project settings on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectState {
    /// Project node id.
    pub id: String,
    /// Project number.
    pub number: u32,
    /// Title.
    pub title: String,
    /// Whether anyone can see the Project.
    pub public: bool,
    /// Every field, built-in ones included.
    pub fields: Vec<ProjectField>,
    /// Views.
    pub views: Vec<ProjectView>,
    /// Built-in workflows.
    pub workflows: Vec<ProjectWorkflow>,
    /// Linked repositories.
    pub repositories: Vec<Repo>,
}

impl ProjectState {
    /// A Project with only an id, a number and a title.
    #[must_use]
    pub fn new(id: impl Into<String>, number: u32, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            number,
            title: title.into(),
            public: false,
            fields: Vec::new(),
            views: Vec::new(),
            workflows: Vec::new(),
            repositories: Vec::new(),
        }
    }

    /// The plan that brings this Project to `spec`, with `targets` the repositories it must be
    /// linked to.
    ///
    /// # Errors
    ///
    /// [`ProjectPlanError`] on an invalid declaration or a rename collision on GitHub.
    pub fn plan(
        &self,
        spec: &ProjectSpec,
        targets: &[Repo],
    ) -> Result<ProjectPlan, ProjectPlanError> {
        spec.validate()?;
        let title = spec
            .title
            .as_ref()
            .filter(|title| **title != self.title)
            .map(|title| TitleDiff {
                current: self.title.clone(),
                desired: title.clone(),
            });
        let visibility = spec
            .visibility
            .filter(|visibility| visibility.is_public() != self.public)
            .map(|desired| VisibilityDiff {
                current: Visibility::of(self.public),
                desired,
            });
        let mut links: Vec<LinkDiff> = targets
            .iter()
            .filter(|repo| {
                !self
                    .repositories
                    .iter()
                    .any(|linked| same_repo(linked, repo))
            })
            .map(|repo| LinkDiff::Link(repo.clone()))
            .collect();
        links.extend(
            self.repositories
                .iter()
                .filter(|linked| !targets.iter().any(|repo| same_repo(linked, repo)))
                .map(|linked| LinkDiff::Extra(linked.clone())),
        );
        let fields = reconcile_fields(
            &self.fields,
            &spec.fields,
            &spec.deprecated,
            &spec.renames,
            spec.unmanaged,
        )?;
        let declared: Vec<String> = spec.fields.iter().map(|field| field.name.clone()).collect();
        let (views, mut manual) = diff_views(&self.views, &spec.views, &self.fields, &declared)?;
        manual.extend(diff_workflows(&self.workflows, &spec.workflows));
        Ok(ProjectPlan {
            number: self.number,
            title,
            visibility,
            links,
            fields,
            views,
            manual,
        })
    }
}

fn same_repo(left: &Repo, right: &Repo) -> bool {
    left.owner().eq_ignore_ascii_case(right.owner())
        && left.name().eq_ignore_ascii_case(right.name())
}

/// The title differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleDiff {
    /// Title on GitHub.
    pub current: String,
    /// Declared title.
    pub desired: String,
}

/// Who can see a Project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    /// Anyone can see it.
    Public,
    /// Only people with access can.
    Private,
}

impl Visibility {
    /// The visibility of a Project whose `public` flag is this.
    #[must_use]
    pub const fn of(public: bool) -> Self {
        if public { Self::Public } else { Self::Private }
    }

    /// Whether this is [`Visibility::Public`].
    #[must_use]
    pub const fn is_public(self) -> bool {
        matches!(self, Self::Public)
    }
}

impl fmt::Display for Visibility {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Public => "public",
            Self::Private => "private",
        })
    }
}

/// The visibility differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibilityDiff {
    /// Visibility on GitHub.
    pub current: Visibility,
    /// Declared visibility.
    pub desired: Visibility,
}

/// A difference in the repositories linked to the Project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkDiff {
    /// A target repository is not linked: `sync` links it.
    Link(Repo),
    /// A linked repository is not a target: reported, never unlinked.
    Extra(Repo),
}

impl fmt::Display for LinkDiff {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Link(repo) => {
                write!(
                    formatter,
                    "link repository {}/{}",
                    repo.owner(),
                    repo.name()
                )
            }
            Self::Extra(repo) => write!(
                formatter,
                "repository {}/{} is linked but not a target (warning; never unlinked)",
                repo.owner(),
                repo.name()
            ),
        }
    }
}

/// What reconciling a Project with its declaration takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectPlan {
    number: u32,
    title: Option<TitleDiff>,
    visibility: Option<VisibilityDiff>,
    links: Vec<LinkDiff>,
    fields: Vec<FieldDiff>,
    views: Vec<ViewCreate>,
    manual: Vec<ManualDiff>,
}

impl ProjectPlan {
    /// The title change, if any.
    #[must_use]
    pub const fn title(&self) -> Option<&TitleDiff> {
        self.title.as_ref()
    }

    /// The visibility change, if any.
    #[must_use]
    pub const fn visibility(&self) -> Option<&VisibilityDiff> {
        self.visibility.as_ref()
    }

    /// Link differences.
    #[must_use]
    pub fn links(&self) -> &[LinkDiff] {
        &self.links
    }

    /// Field differences.
    #[must_use]
    pub fn fields(&self) -> &[FieldDiff] {
        &self.fields
    }

    /// Views to create.
    #[must_use]
    pub fn views(&self) -> &[ViewCreate] {
        &self.views
    }

    /// View and workflow differences, which need a person.
    #[must_use]
    pub fn manual(&self) -> &[ManualDiff] {
        &self.manual
    }

    /// Whether anything is reported.
    #[must_use]
    pub fn has_diffs(&self) -> bool {
        self.title.is_some()
            || self.visibility.is_some()
            || !self.links.is_empty()
            || !self.fields.is_empty()
            || !self.views.is_empty()
            || !self.manual.is_empty()
    }

    /// Whether `sync` has something to write.
    #[must_use]
    pub fn has_actionable_drift(&self) -> bool {
        self.title.is_some()
            || self.visibility.is_some()
            || self
                .links
                .iter()
                .any(|link| matches!(link, LinkDiff::Link(_)))
            || self.fields.iter().any(FieldDiff::is_actionable)
            || !self.views.is_empty()
    }

    /// Whether drift remains that only a person can fix (views, workflows, a field's kind).
    #[must_use]
    pub fn has_manual_drift(&self) -> bool {
        !self.manual.is_empty() || self.fields.iter().any(FieldDiff::is_manual)
    }

    /// Whether an undeclared field or option whose policy is `error` was found.
    #[must_use]
    pub fn has_unmanaged_errors(&self) -> bool {
        self.fields.iter().any(FieldDiff::is_unmanaged_error)
    }

    /// Whether the run fails after `sync` applied what it could.
    #[must_use]
    pub fn fails_after_sync(&self) -> bool {
        self.has_manual_drift() || self.has_unmanaged_errors()
    }
}

impl fmt::Display for ProjectPlan {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.title.is_some() || self.visibility.is_some() {
            writeln!(formatter, "Project #{}:", self.number)?;
        }
        if let Some(title) = &self.title {
            writeln!(
                formatter,
                "  • update title '{}' -> '{}'",
                title.current, title.desired
            )?;
        }
        if let Some(visibility) = &self.visibility {
            writeln!(
                formatter,
                "  • make the Project {} (now {})",
                visibility.desired, visibility.current
            )?;
        }
        if !self.links.is_empty() {
            writeln!(formatter, "Repositories:")?;
            for link in &self.links {
                writeln!(formatter, "  • {link}")?;
            }
        }
        if !self.fields.is_empty() {
            writeln!(formatter, "Fields:")?;
            for field in &self.fields {
                writeln!(formatter, "  • {field}")?;
            }
        }
        if !self.views.is_empty() || !self.manual.is_empty() {
            writeln!(formatter, "Views and workflows:")?;
            for view in &self.views {
                writeln!(formatter, "  • {view}")?;
            }
            for diff in &self.manual {
                writeln!(formatter, "  • {diff}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::{FieldKind, FieldSpec, Layout, OptionSpec, ProjectView, ViewSpec};

    fn state() -> ProjectState {
        let mut state = ProjectState::new("PVT_1", 10, "Tools");
        state.repositories = vec![Repo::new("jaoppb", "tools"), Repo::new("jaoppb", "old")];
        state.fields = vec![
            ProjectField::builtin("T", "Title", "TITLE"),
            ProjectField::new("S", "Status", FieldKind::SingleSelect),
        ];
        state
    }

    #[test]
    fn a_project_matching_its_declaration_has_no_diffs_but_extras() {
        let mut spec = ProjectSpec::new(10);
        spec.title = Some("Tools".into());
        let plan = state()
            .plan(&spec, &[Repo::new("jaoppb", "tools")])
            .expect("plans");
        assert!(!plan.has_actionable_drift());
        assert!(!plan.fails_after_sync());
        assert_eq!(
            plan.to_string(),
            "Repositories:\n  • repository jaoppb/old is linked but not a target (warning; never unlinked)\n"
        );
    }

    #[test]
    fn a_declared_visibility_that_differs_is_planned_and_an_undeclared_one_is_kept() {
        let mut spec = ProjectSpec::new(10);
        let targets = [Repo::new("jaoppb", "tools")];
        assert!(
            state()
                .plan(&spec, &targets)
                .expect("plans")
                .visibility()
                .is_none()
        );
        spec.visibility = Some(Visibility::Public);
        let plan = state().plan(&spec, &targets).expect("plans");
        assert!(plan.has_actionable_drift());
        assert!(
            plan.to_string()
                .starts_with("Project #10:\n  • make the Project public (now private)\n")
        );
        let mut public = state();
        public.public = true;
        assert!(
            public
                .plan(&spec, &targets)
                .expect("plans")
                .visibility()
                .is_none()
        );
        spec.visibility = Some(Visibility::Private);
        assert!(
            public
                .plan(&spec, &targets)
                .expect("plans")
                .visibility()
                .is_some()
        );
    }

    #[test]
    fn title_links_fields_and_views_are_planned() {
        let mut spec = ProjectSpec::new(10);
        spec.title = Some("Tools v2".into());
        spec.fields = vec![
            FieldSpec::new("Status", FieldKind::SingleSelect)
                .with_options(vec![OptionSpec::named("Backlog")]),
        ];
        spec.views = vec![ViewSpec::new("Board", Layout::Board)];
        let mut current = state();
        current.views.push(ProjectView {
            name: "Board".into(),
            layout: Some(Layout::Table),
            ..ProjectView::default()
        });
        let plan = current
            .plan(
                &spec,
                &[Repo::new("jaoppb", "tools"), Repo::new("jaoppb", "app")],
            )
            .expect("plans");
        assert!(plan.has_actionable_drift());
        assert!(plan.fails_after_sync());
        assert_eq!(
            plan.to_string(),
            "Project #10:\n  • update title 'Tools' -> 'Tools v2'\nRepositories:\n  • link repository jaoppb/app\n  • repository jaoppb/old is linked but not a target (warning; never unlinked)\nFields:\n  • field 'Status': add option 'Backlog'\nViews and workflows:\n  • manual: view 'Board': change layout 'table' -> 'board' (GitHub cannot update a view)\n"
        );
    }
}
