//! The audit of a set of issues: the `[[workflow.audit]]` rules that fired,
//! the issues that froze, and the trace of each issue.

use std::fmt;

use cel::Value;

use crate::domain::IssueNumber;
use crate::workflow::config::RuleId;
use crate::workflow::engine::Violation;
use crate::workflow::explain::{RuleResult, show};

/// One audit rule as evaluated for one issue, or for one element of its
/// `each`.
#[derive(Debug, Clone)]
pub(crate) struct AuditTrace {
    pub(crate) id: RuleId,
    /// How the trace names the element of `each`, if the rule has one.
    pub(crate) element: Option<String>,
    pub(crate) when: String,
    pub(crate) message: String,
    pub(crate) result: RuleResult,
    /// The message, when the rule fired.
    pub(crate) rendered: Option<String>,
}

/// One rule an issue breaks, with its rendered message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The issue.
    pub number: IssueNumber,
    /// The audit rule.
    pub rule: RuleId,
    /// The rendered message.
    pub message: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{} {}: {}", self.number, self.rule, self.message)
    }
}

/// The trace of one issue's audit. `Display` is the `issues check --explain`
/// text.
#[derive(Debug, Clone)]
pub struct AuditExplain {
    pub(crate) number: IssueNumber,
    pub(crate) facts: Vec<(String, Value)>,
    pub(crate) rules: Vec<AuditTrace>,
    pub(crate) violation: Option<Violation>,
}

impl AuditExplain {
    /// The results of the rule with this id, one per evaluation.
    #[must_use]
    pub fn results_of(&self, id: &str) -> Vec<&RuleResult> {
        self.rules
            .iter()
            .filter(|rule| rule.id == *id)
            .map(|rule| &rule.result)
            .collect()
    }
}

impl fmt::Display for AuditExplain {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(out, "{}: audit", self.number)?;
        if let Some(violation) = &self.violation {
            writeln!(out, "frozen: {violation}")?;
        }
        writeln!(out, "facts:")?;
        for (name, value) in &self.facts {
            writeln!(out, "  {name} = {}", show(value))?;
        }
        writeln!(out, "audit:")?;
        for rule in &self.rules {
            let mark = match &rule.result {
                RuleResult::Fired => "FIRED      ",
                RuleResult::NotMatched => "no         ",
                RuleResult::Error(_) => "ERROR      ",
                RuleResult::NotReached => "not reached",
            };
            let element = rule
                .element
                .as_ref()
                .map(|element| format!("[{element}]"))
                .unwrap_or_default();
            write!(out, "  [{mark}] {}{element}: {}", rule.id, rule.when)?;
            match (&rule.result, &rule.rendered) {
                (RuleResult::Error(message), _) => write!(out, " ({message})")?,
                (_, Some(rendered)) => write!(out, " => {rendered}")?,
                _ => write!(out, " => {}", rule.message)?,
            }
            writeln!(out)?;
        }
        Ok(())
    }
}

/// The audit of one issue.
#[derive(Debug, Clone)]
pub struct IssueAudit {
    explain: AuditExplain,
}

impl IssueAudit {
    pub(crate) const fn new(explain: AuditExplain) -> Self {
        Self { explain }
    }

    /// The issue.
    #[must_use]
    pub const fn number(&self) -> &IssueNumber {
        &self.explain.number
    }

    /// Why the issue could not be audited, if it froze. A frozen issue has no
    /// findings.
    #[must_use]
    pub const fn frozen(&self) -> Option<&Violation> {
        self.explain.violation.as_ref()
    }

    /// The rules the issue breaks, in rule order and then `each` order.
    #[must_use]
    pub fn findings(&self) -> Vec<Finding> {
        if self.frozen().is_some() {
            return Vec::new();
        }
        self.explain
            .rules
            .iter()
            .filter_map(|rule| {
                rule.rendered.as_ref().map(|message| Finding {
                    number: self.explain.number.clone(),
                    rule: rule.id.clone(),
                    message: message.clone(),
                })
            })
            .collect()
    }

    /// The full trace.
    #[must_use]
    pub const fn explain(&self) -> &AuditExplain {
        &self.explain
    }
}

/// The audit of every issue, in the order the issues were given.
#[derive(Debug, Clone, Default)]
pub struct Audit(Vec<IssueAudit>);

impl Audit {
    pub(crate) const fn new(issues: Vec<IssueAudit>) -> Self {
        Self(issues)
    }

    /// Every issue's audit.
    pub fn iter(&self) -> impl Iterator<Item = &IssueAudit> {
        self.0.iter()
    }
}
