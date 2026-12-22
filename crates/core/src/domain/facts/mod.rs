//! What triage sets on an issue: labels, milestone, Priority and Effort.

use std::fmt;

/// A GitHub label, such as `type:feat`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label(String);

impl Label {
    /// The label with this text.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self(text.to_owned())
    }

    /// The label text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn is(&self, text: &str) -> bool {
        self.0 == text
    }
}

/// The labels of one issue.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Labels(Vec<Label>);

impl Labels {
    /// The labels of an issue.
    #[must_use]
    pub const fn new(labels: Vec<Label>) -> Self {
        Self(labels)
    }

    /// Creates labels from string names.
    #[must_use]
    pub fn from_names(names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self(names.into_iter().map(|n| Label(n.into())).collect())
    }

    /// The slice of labels.
    #[must_use]
    pub fn as_slice(&self) -> &[Label] {
        &self.0
    }

    /// An iterator over label name strings.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(Label::as_str)
    }

    /// Whether the issue is an epic.
    #[must_use]
    pub fn is_epic(&self) -> bool {
        self.0.iter().any(|label| label.is("epic"))
    }
}

/// The release an issue belongs to, such as `v1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Milestone(String);

impl Milestone {
    /// The milestone with this title.
    #[must_use]
    pub fn new(title: &str) -> Self {
        Self(title.to_owned())
    }
}

impl fmt::Display for Milestone {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The Priority option of an issue, such as `P1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Priority(String);

impl Priority {
    /// The Priority with this option name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self(name.to_owned())
    }
}

impl fmt::Display for Priority {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The Effort of an issue, in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effort(u8);

impl Effort {
    /// An effort of `points`.
    #[must_use]
    pub const fn new(points: u8) -> Self {
        Self(points)
    }
}

/// The logins of the users an issue is assigned to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Assignees(Vec<String>);

impl Assignees {
    /// These logins.
    #[must_use]
    pub const fn new(logins: Vec<String>) -> Self {
        Self(logins)
    }

    /// The logins.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
}

/// The names of the branches linked to an issue through GitHub's development
/// links.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LinkedBranches(Vec<String>);

impl LinkedBranches {
    /// These branch names.
    #[must_use]
    pub const fn new(names: Vec<String>) -> Self {
        Self(names)
    }

    /// The branch names.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
}

/// Everything triage sets on an issue, and who works on it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    assignees: Assignees,
    linked_branches: LinkedBranches,
    labels: Labels,
    milestone: Option<Milestone>,
    priority: Option<Priority>,
    effort: Option<Effort>,
}

impl Facts {
    /// Facts with these labels and nothing else set.
    #[must_use]
    pub const fn new(labels: Labels) -> Self {
        Self {
            assignees: Assignees(Vec::new()),
            linked_branches: LinkedBranches(Vec::new()),
            labels,
            milestone: None,
            priority: None,
            effort: None,
        }
    }

    /// These facts with a milestone.
    #[must_use]
    pub fn with_milestone(self, milestone: Milestone) -> Self {
        Self {
            milestone: Some(milestone),
            ..self
        }
    }

    /// These facts with a Priority.
    #[must_use]
    pub fn with_priority(self, priority: Priority) -> Self {
        Self {
            priority: Some(priority),
            ..self
        }
    }

    /// These facts with an Effort.
    #[must_use]
    pub fn with_effort(self, effort: Effort) -> Self {
        Self {
            effort: Some(effort),
            ..self
        }
    }

    /// These facts with these assignees.
    #[must_use]
    pub fn with_assignees(self, assignees: Assignees) -> Self {
        Self { assignees, ..self }
    }

    /// These facts with these linked branches.
    #[must_use]
    pub fn with_linked_branches(self, linked_branches: LinkedBranches) -> Self {
        Self {
            linked_branches,
            ..self
        }
    }

    /// The assignees.
    #[must_use]
    pub const fn assignees(&self) -> &Assignees {
        &self.assignees
    }

    /// The branches linked to the issue.
    #[must_use]
    pub const fn linked_branches(&self) -> &LinkedBranches {
        &self.linked_branches
    }

    /// Whether the issue is an epic.
    #[must_use]
    pub fn is_epic(&self) -> bool {
        self.labels.is_epic()
    }

    /// These facts with exactly these labels.
    #[must_use]
    pub fn with_labels(self, labels: Labels) -> Self {
        Self { labels, ..self }
    }

    /// The labels.
    #[must_use]
    pub const fn labels(&self) -> &Labels {
        &self.labels
    }

    /// The milestone title, if set.
    #[must_use]
    pub fn milestone_title(&self) -> Option<String> {
        self.milestone.as_ref().map(ToString::to_string)
    }

    /// The Priority option name, if set.
    #[must_use]
    pub fn priority_name(&self) -> Option<String> {
        self.priority.as_ref().map(ToString::to_string)
    }

    /// The Effort in points, if set.
    #[must_use]
    pub fn effort_points(&self) -> Option<u8> {
        self.effort.map(|effort| effort.0)
    }
}
