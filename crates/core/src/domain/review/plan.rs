//! The plan pillar: a snapshot of what an issue plans, and the semantic difference of two snapshots.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// The list fields of an issue, in the order a diff reports them.
const LIST_FIELDS: [&str; 5] = [
    "non_goals",
    "acceptance_criteria",
    "grill_decisions",
    "dependencies",
    "touched_files",
];

/// Lowercases `text` and collapses every run of whitespace to one space.
#[must_use]
pub fn normalise(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// What one issue plans. Lists are sets of normalised strings; `scope` is one normalised text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanIssue {
    /// The issue number, as written.
    pub id: String,
    /// The normalised description.
    pub scope: String,
    /// What the issue will not do.
    pub non_goals: BTreeSet<String>,
    /// What must hold when the issue is done.
    pub acceptance_criteria: BTreeSet<String>,
    /// The decisions confirmed in the grill.
    pub grill_decisions: BTreeSet<String>,
    /// The issues this one depends on (`#N`, or `owner/repo#N`).
    pub dependencies: BTreeSet<String>,
    /// The paths the issue is expected to touch.
    pub touched_files: BTreeSet<String>,
}

impl PlanIssue {
    fn list(&self, field: &str) -> &BTreeSet<String> {
        match field {
            "non_goals" => &self.non_goals,
            "acceptance_criteria" => &self.acceptance_criteria,
            "grill_decisions" => &self.grill_decisions,
            "dependencies" => &self.dependencies,
            _ => &self.touched_files,
        }
    }
}

/// The issues of a plan, by id.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanSnapshot {
    issues: BTreeMap<String, PlanIssue>,
}

impl PlanSnapshot {
    /// A snapshot of `issues`; a later issue with the same id replaces an earlier one.
    #[must_use]
    pub fn new(issues: impl IntoIterator<Item = PlanIssue>) -> Self {
        Self {
            issues: issues
                .into_iter()
                .map(|issue| (issue.id.clone(), issue))
                .collect(),
        }
    }

    /// The issues, ordered by id.
    pub fn issues(&self) -> impl Iterator<Item = &PlanIssue> {
        self.issues.values()
    }

    /// The `issue -> dependency` edges of the plan.
    #[must_use]
    pub fn edges(&self) -> BTreeSet<(String, String)> {
        self.issues
            .values()
            .flat_map(|issue| {
                issue
                    .dependencies
                    .iter()
                    .map(|dependency| (issue.id.clone(), bare(dependency).to_owned()))
            })
            .collect()
    }

    /// The dependency cycles, each starting at its smallest id and listed once.
    #[must_use]
    pub fn cycles(&self) -> Vec<Vec<String>> {
        let mut graph: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (from, to) in self.edges() {
            graph.entry(from).or_default().push(to);
        }
        let mut found = BTreeSet::new();
        let mut done = BTreeSet::new();
        for start in graph.keys() {
            walk(start, &graph, &mut Vec::new(), &mut done, &mut found);
        }
        found.into_iter().collect()
    }
}

fn bare(dependency: &str) -> &str {
    dependency.strip_prefix('#').unwrap_or(dependency)
}

fn walk(
    node: &str,
    graph: &BTreeMap<String, Vec<String>>,
    path: &mut Vec<String>,
    done: &mut BTreeSet<String>,
    found: &mut BTreeSet<Vec<String>>,
) {
    if let Some(at) = path.iter().position(|seen| seen == node) {
        let mut cycle = path[at..].to_vec();
        let smallest = cycle
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.cmp(b.1))
            .map_or(0, |(index, _)| index);
        cycle.rotate_left(smallest);
        found.insert(cycle);
        return;
    }
    if !done.insert(node.to_owned()) {
        return;
    }
    path.push(node.to_owned());
    for next in graph.get(node).into_iter().flatten() {
        walk(next, graph, path, done, found);
    }
    path.pop();
}

/// One field of one issue that changed, with the entries that came and went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldChange {
    /// The field name: `scope`, `non_goals`, `acceptance_criteria`, ...
    pub field: &'static str,
    /// Entries only in the new snapshot (for `scope`, the new text).
    pub added: Vec<String>,
    /// Entries only in the old snapshot (for `scope`, the old text).
    pub removed: Vec<String>,
}

/// What happened to one issue between two snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueChange {
    /// Only the new snapshot has the issue.
    Added,
    /// Only the old snapshot has the issue.
    Removed,
    /// Both have it, and these fields differ.
    Changed(Vec<FieldChange>),
}

/// The semantic difference of two plan snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanDiff {
    /// The issues that changed, by id.
    pub issues: Vec<(String, IssueChange)>,
    /// `issue -> dependency` edges only the new snapshot has.
    pub edges_added: Vec<(String, String)>,
    /// `issue -> dependency` edges only the old snapshot has.
    pub edges_removed: Vec<(String, String)>,
    /// The dependency cycles of the new snapshot.
    pub cycles: Vec<Vec<String>>,
}

impl PlanDiff {
    /// Compares `old` with `new`.
    #[must_use]
    pub fn between(old: &PlanSnapshot, new: &PlanSnapshot) -> Self {
        let ids: BTreeSet<&String> = old.issues.keys().chain(new.issues.keys()).collect();
        let issues = ids
            .into_iter()
            .filter_map(|id| {
                let change = match (old.issues.get(id), new.issues.get(id)) {
                    (None, Some(_)) => IssueChange::Added,
                    (Some(_), None) => IssueChange::Removed,
                    (Some(before), Some(after)) => {
                        let fields = field_changes(before, after);
                        if fields.is_empty() {
                            return None;
                        }
                        IssueChange::Changed(fields)
                    }
                    (None, None) => return None,
                };
                Some((id.clone(), change))
            })
            .collect();
        let (before, after) = (old.edges(), new.edges());
        Self {
            issues,
            edges_added: after.difference(&before).cloned().collect(),
            edges_removed: before.difference(&after).cloned().collect(),
            cycles: new.cycles(),
        }
    }

    /// Whether the plans differ at all, or the new one has a cycle.
    #[must_use]
    pub fn is_changed(&self) -> bool {
        !(self.issues.is_empty()
            && self.edges_added.is_empty()
            && self.edges_removed.is_empty()
            && self.cycles.is_empty())
    }
}

fn field_changes(before: &PlanIssue, after: &PlanIssue) -> Vec<FieldChange> {
    let mut changes = Vec::new();
    if before.scope != after.scope {
        changes.push(FieldChange {
            field: "scope",
            added: vec![after.scope.clone()],
            removed: vec![before.scope.clone()],
        });
    }
    for field in LIST_FIELDS {
        let (old, new) = (before.list(field), after.list(field));
        if old != new {
            changes.push(FieldChange {
                field,
                added: new.difference(old).cloned().collect(),
                removed: old.difference(new).cloned().collect(),
            });
        }
    }
    changes
}

impl fmt::Display for PlanDiff {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (id, change) in &self.issues {
            match change {
                IssueChange::Added => writeln!(formatter, "#{id} added")?,
                IssueChange::Removed => writeln!(formatter, "#{id} removed")?,
                IssueChange::Changed(fields) => {
                    for field in fields {
                        write!(formatter, "#{id} {}:", field.field)?;
                        for entry in &field.added {
                            write!(formatter, " +{entry}")?;
                        }
                        for entry in &field.removed {
                            write!(formatter, " -{entry}")?;
                        }
                        writeln!(formatter)?;
                    }
                }
            }
        }
        for (from, to) in &self.edges_added {
            writeln!(formatter, "edge #{from} -> #{to} added")?;
        }
        for (from, to) in &self.edges_removed {
            writeln!(formatter, "edge #{from} -> #{to} removed")?;
        }
        for cycle in &self.cycles {
            let path: Vec<String> = cycle
                .iter()
                .chain(cycle.first())
                .map(|id| format!("#{id}"))
                .collect();
            writeln!(formatter, "cycle: {}", path.join(" -> "))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(id: &str, dependencies: &[&str]) -> PlanIssue {
        PlanIssue {
            id: id.to_owned(),
            dependencies: dependencies.iter().map(|d| format!("#{d}")).collect(),
            ..PlanIssue::default()
        }
    }

    #[test]
    fn normalise_collapses_whitespace_and_case() {
        assert_eq!(normalise("  A \n b\tC "), "a b c");
    }

    #[test]
    fn an_added_and_a_removed_edge_are_reported() {
        let old = PlanSnapshot::new([issue("1", &["2"]), issue("2", &[]), issue("3", &[])]);
        let new = PlanSnapshot::new([issue("1", &["3"]), issue("2", &[]), issue("3", &[])]);
        let diff = PlanDiff::between(&old, &new);
        assert_eq!(diff.edges_added, [("1".to_owned(), "3".to_owned())]);
        assert_eq!(diff.edges_removed, [("1".to_owned(), "2".to_owned())]);
        assert!(diff.is_changed());
    }

    #[test]
    fn a_cycle_is_reported_once_from_its_smallest_id() {
        let new = PlanSnapshot::new([issue("2", &["3"]), issue("3", &["1"]), issue("1", &["2"])]);
        let diff = PlanDiff::between(&new, &new);
        assert_eq!(diff.cycles, [["1", "2", "3"].map(str::to_owned).to_vec()]);
        assert!(diff.to_string().contains("cycle: #1 -> #2 -> #3 -> #1"));
    }

    #[test]
    fn identical_acyclic_plans_do_not_differ() {
        let plan = PlanSnapshot::new([issue("1", &["2"]), issue("2", &[])]);
        assert!(!PlanDiff::between(&plan, &plan).is_changed());
    }

    #[test]
    fn issues_added_and_removed_are_reported() {
        let old = PlanSnapshot::new([issue("1", &[])]);
        let new = PlanSnapshot::new([issue("2", &[])]);
        let diff = PlanDiff::between(&old, &new);
        assert_eq!(
            diff.issues,
            [
                ("1".to_owned(), IssueChange::Removed),
                ("2".to_owned(), IssueChange::Added)
            ]
        );
    }
}
