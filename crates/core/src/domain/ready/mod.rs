//! Which issues may start now: open leaves with no open blocker, their own or an ancestor's.
//!
//! A task may start only when it has no open blocker and none of its ancestors (its story, its
//! epic) has one. A design task is the exception: it does not inherit its ancestors' blockers.
//! A blocker the token cannot read counts as open.
//!
//! Like the rest of `domain`, it imports only `std`.

use std::collections::BTreeSet;
use std::fmt;

use crate::domain::audit::{IssueTree, TreeIssue};
use crate::domain::issue::IssueNumber;

/// Why an issue may not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// The issue is closed.
    Closed,
    /// The issue is not a leaf: these sub-issues are still open.
    OpenSubIssues(Vec<IssueNumber>),
    /// An open blocker, carried by the issue itself or by an ancestor.
    Blocker {
        /// The open blocker.
        blocker: IssueNumber,
        /// The issue the blocker is on.
        carrier: IssueNumber,
    },
    /// Blockers the token cannot read, counted as open.
    Unreadable {
        /// How many.
        count: usize,
        /// The issue they are on.
        carrier: IssueNumber,
    },
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => write!(formatter, "it is closed"),
            Self::OpenSubIssues(open) => {
                let names: Vec<String> = open.iter().map(ToString::to_string).collect();
                write!(
                    formatter,
                    "it has {} open sub-issue(s): {}",
                    open.len(),
                    names.join(", ")
                )
            }
            Self::Blocker { blocker, carrier } => {
                write!(formatter, "{blocker} is open and blocks {carrier}")
            }
            Self::Unreadable { count, carrier } => write!(
                formatter,
                "{carrier} has {count} blocker(s) the token cannot read (counted as open)"
            ),
        }
    }
}

/// The answer for one issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The issue may start.
    Ready,
    /// The issue may not start, for these reasons.
    Held(Vec<Reason>),
}

/// Why the question could not be answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadyError {
    /// The issue asked about is not in the tree.
    Unknown(IssueNumber),
    /// An ancestor lies outside the repositories read, so its blockers are unknown.
    AncestorOutsideTree {
        /// The issue whose ancestry was followed.
        issue: IssueNumber,
        /// The ancestor that was not read.
        ancestor: IssueNumber,
    },
}

impl fmt::Display for ReadyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(issue) => write!(formatter, "{issue} is not an issue of the repository"),
            Self::AncestorOutsideTree { issue, ancestor } => write!(
                formatter,
                "{issue} sits under {ancestor}, which is outside the repositories read: its blockers are unknown. Add its repository with --repo"
            ),
        }
    }
}

impl std::error::Error for ReadyError {}

/// The tree seen through the startable-task rule.
#[derive(Debug)]
pub struct Readiness<'a> {
    tree: &'a IssueTree,
    design_label: &'a str,
}

impl<'a> Readiness<'a> {
    /// The rule over this tree, where issues labelled `design_label` are design tasks.
    #[must_use]
    pub const fn new(tree: &'a IssueTree, design_label: &'a str) -> Self {
        Self { tree, design_label }
    }

    /// Whether `issue` may start, or why not.
    ///
    /// # Errors
    ///
    /// [`ReadyError::AncestorOutsideTree`] when an ancestor the rule needs was not read.
    pub fn verdict(&self, issue: &TreeIssue) -> Result<Verdict, ReadyError> {
        let mut reasons = Vec::new();
        if issue.is_closed() {
            reasons.push(Reason::Closed);
        }
        let open: Vec<IssueNumber> = self
            .tree
            .iter()
            .filter(|child| !child.is_closed() && child.parent() == Some(issue.number()))
            .map(|child| child.number().clone())
            .collect();
        if !open.is_empty() {
            reasons.push(Reason::OpenSubIssues(open));
        }
        reasons.extend(blocks_of(issue));
        if !self.is_design(issue) {
            for ancestor in self.ancestors(issue)? {
                reasons.extend(blocks_of(ancestor));
            }
        }
        if reasons.is_empty() {
            Ok(Verdict::Ready)
        } else {
            Ok(Verdict::Held(reasons))
        }
    }

    /// The verdict for the issue numbered `number`.
    ///
    /// # Errors
    ///
    /// [`ReadyError::Unknown`] when it is not in the tree, or the error of [`Self::verdict`].
    pub fn verdict_of(&self, number: &IssueNumber) -> Result<Verdict, ReadyError> {
        let issue = self
            .tree
            .find(number)
            .ok_or_else(|| ReadyError::Unknown(number.clone()))?;
        self.verdict(issue)
    }

    /// The issues of the milestone `title` that may start now, in tree order.
    ///
    /// # Errors
    ///
    /// The first error of [`Self::verdict`] among the milestone's open issues.
    pub fn ready_in(&self, title: &str) -> Result<Vec<&'a TreeIssue>, ReadyError> {
        let mut ready = Vec::new();
        for issue in self.tree.iter() {
            let in_milestone = issue
                .milestone()
                .is_some_and(|milestone| milestone.to_string() == title);
            if in_milestone && !issue.is_closed() && self.verdict(issue)? == Verdict::Ready {
                ready.push(issue);
            }
        }
        Ok(ready)
    }

    fn is_design(&self, issue: &TreeIssue) -> bool {
        issue.labels().names().any(|name| name == self.design_label)
    }

    /// The parent, the grandparent and so on. A parent cycle ends the walk.
    fn ancestors(&self, issue: &TreeIssue) -> Result<Vec<&'a TreeIssue>, ReadyError> {
        let mut seen = BTreeSet::from([issue.number().clone()]);
        let mut found = Vec::new();
        let mut current = issue.parent().cloned();
        while let Some(number) = current {
            if !seen.insert(number.clone()) {
                break;
            }
            let ancestor =
                self.tree
                    .find(&number)
                    .ok_or_else(|| ReadyError::AncestorOutsideTree {
                        issue: issue.number().clone(),
                        ancestor: number.clone(),
                    })?;
            current = ancestor.parent().cloned();
            found.push(ancestor);
        }
        Ok(found)
    }
}

/// The open and unreadable blockers `carrier` itself holds.
fn blocks_of(carrier: &TreeIssue) -> Vec<Reason> {
    let mut reasons: Vec<Reason> = carrier
        .open_blockers()
        .map(|blocker| Reason::Blocker {
            blocker: blocker.clone(),
            carrier: carrier.number().clone(),
        })
        .collect();
    if carrier.blockers_unreadable() > 0 {
        reasons.push(Reason::Unreadable {
            count: carrier.blockers_unreadable(),
            carrier: carrier.number().clone(),
        });
    }
    reasons
}
