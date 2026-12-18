//! The round ledger (`review-ledger/v1`): the findings of every lens, their dispositions, the
//! computed round verdict and the per-lens delta brief.

use std::collections::BTreeMap;
use std::fmt;

use super::findings::{Disposition, Finding, LineStatus, Parsed, Verdict};
use super::shift::{FileChange, Mapped};

/// The default limit of review rounds.
pub const DEFAULT_MAX_ROUNDS: u32 = 5;

/// One recorded reviewer round of one lens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Round {
    /// The round number, from 1.
    pub n: u32,
    /// The lens that reviewed.
    pub lens: String,
    /// The commit that was reviewed, when the caller said.
    pub sha: Option<String>,
    /// The reviewer's own verdict.
    pub verdict: Verdict,
    /// The ids of the findings this round added.
    pub added_ids: Vec<String>,
}

/// The state of a review across rounds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ledger {
    /// The ref the review is against.
    pub base: String,
    /// The commit the previous round reviewed; what `diff classify --ledger` reads.
    pub prev_round_sha: Option<String>,
    /// The lenses that count towards the verdict; what `diff classify --ledger` reads.
    pub active_lenses: Vec<String>,
    /// The round limit.
    pub max_rounds: u32,
    /// The rounds, in the order they were recorded.
    pub rounds: Vec<Round>,
    /// Every finding of every lens.
    pub findings: Vec<Finding>,
}

/// Why a ledger operation was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    /// The round is below 1.
    BadRound,
    /// That lens already has that round.
    RoundExists {
        /// The lens.
        lens: String,
        /// The round.
        round: u32,
    },
    /// A `fixed-check` names an id the lens does not have.
    UnknownFixedCheck(String),
    /// A `fixed-check` names a finding that is rejected or deferred.
    NotFixable(String, Disposition),
    /// No finding has that id.
    NotFound(String),
    /// Several lenses have a finding with that id.
    Ambiguous(String, Vec<String>),
    /// Only an open finding can change.
    NotOpen(String, Disposition),
    /// The target disposition is `open`.
    ToOpen,
    /// A rejection or deferral without a reason.
    ReasonRequired(Disposition),
    /// A blocker or material finding cannot be deferred.
    CannotDefer(String),
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRound => f.write_str("the round must be 1 or more"),
            Self::RoundExists { lens, round } => {
                write!(f, "lens `{lens}` already has round {round}")
            }
            Self::UnknownFixedCheck(id) => {
                write!(f, "`fixed-check: {id}` names no finding of this lens")
            }
            Self::NotFixable(id, now) => {
                write!(
                    f,
                    "`fixed-check: {id}`: the finding is already {}",
                    now.as_str()
                )
            }
            Self::NotFound(id) => write!(f, "no finding `{id}`"),
            Self::Ambiguous(id, lenses) => write!(
                f,
                "finding `{id}` exists in several lenses ({}); pass --lens",
                lenses.join(", ")
            ),
            Self::NotOpen(id, now) => {
                write!(
                    f,
                    "finding `{id}` is {}, only an open finding can change",
                    now.as_str()
                )
            }
            Self::ToOpen => f.write_str("a finding cannot go back to `open`"),
            Self::ReasonRequired(to) => {
                write!(f, "`{}` needs a non-empty reason", to.as_str())
            }
            Self::CannotDefer(id) => {
                write!(
                    f,
                    "finding `{id}` is a blocker or material finding: fix or reject it, never defer"
                )
            }
        }
    }
}

impl std::error::Error for LedgerError {}

/// What `add` did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Added {
    /// New findings.
    pub added: Vec<String>,
    /// Findings the lens already had: kept as they are, never reopened.
    pub recurred: Vec<String>,
    /// Open findings the reviewer confirmed fixed.
    pub fixed: Vec<String>,
}

/// What a delta did to the open findings.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shifted {
    /// Findings whose line moved.
    pub moved: usize,
    /// Findings whose line was rewritten or removed.
    pub changed: usize,
}

/// The per-lens delta brief: this lens's findings and nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brief<'a> {
    /// The lens.
    pub lens: String,
    /// The last round recorded for the lens; 0 when it has none.
    pub round: u32,
    /// The open findings, in full.
    pub open: Vec<&'a Finding>,
    /// The rejected, deferred and fixed findings, to be summarised in one line each.
    pub settled: Vec<&'a Finding>,
}

/// The computed verdict of the round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundVerdict {
    /// Whether no active lens has an open blocker or material finding.
    pub approve: bool,
    /// The highest recorded round.
    pub round: u32,
    /// The round limit.
    pub max_rounds: u32,
    /// Whether `round` reached the limit.
    pub max_rounds_reached: bool,
    /// The ids of the blocking findings, per active lens.
    pub blocking: BTreeMap<String, Vec<String>>,
}

impl Ledger {
    /// An empty ledger against `base`.
    #[must_use]
    pub fn new(base: &str, lenses: Vec<String>, max_rounds: u32) -> Self {
        let mut active_lenses = Vec::new();
        for lens in lenses {
            if !active_lenses.contains(&lens) {
                active_lenses.push(lens);
            }
        }
        Self {
            base: base.to_owned(),
            prev_round_sha: None,
            active_lenses,
            max_rounds,
            rounds: Vec::new(),
            findings: Vec::new(),
        }
    }

    /// Records a reviewer's round. `ids` are the ids of `parsed.findings`, in order. Nothing
    /// changes when this fails.
    ///
    /// # Errors
    ///
    /// A [`LedgerError`] for a repeated round or a bad `fixed-check`.
    pub fn add(
        &mut self,
        lens: &str,
        round: u32,
        sha: Option<&str>,
        parsed: Parsed,
        ids: Vec<String>,
    ) -> Result<Added, LedgerError> {
        if round == 0 {
            return Err(LedgerError::BadRound);
        }
        if self.rounds.iter().any(|r| r.lens == lens && r.n == round) {
            return Err(LedgerError::RoundExists {
                lens: lens.to_owned(),
                round,
            });
        }
        let mut fixes = Vec::new();
        for id in &parsed.fixed_checks {
            let position = self
                .findings
                .iter()
                .position(|f| f.lens == lens && &f.id == id)
                .ok_or_else(|| LedgerError::UnknownFixedCheck(id.clone()))?;
            match self.findings[position].disposition {
                Disposition::Open => {
                    if !fixes.contains(&position) {
                        fixes.push(position);
                    }
                }
                Disposition::Fixed => {}
                other => return Err(LedgerError::NotFixable(id.clone(), other)),
            }
        }
        let mut outcome = Added::default();
        for position in fixes {
            let finding = &mut self.findings[position];
            finding.disposition = Disposition::Fixed;
            outcome.fixed.push(finding.id.clone());
        }
        for (raw, id) in parsed.findings.into_iter().zip(ids) {
            if self.findings.iter().any(|f| f.lens == lens && f.id == id) {
                outcome.recurred.push(id);
            } else {
                outcome.added.push(id.clone());
                self.findings.push(Finding::new(id, lens, round, raw));
            }
        }
        if !self.active_lenses.iter().any(|l| l == lens) {
            self.active_lenses.push(lens.to_owned());
        }
        self.rounds.push(Round {
            n: round,
            lens: lens.to_owned(),
            sha: sha.map(str::to_owned),
            verdict: parsed.verdict,
            added_ids: outcome.added.clone(),
        });
        Ok(outcome)
    }

    /// Moves an open finding to `to`.
    ///
    /// # Errors
    ///
    /// A [`LedgerError`] for an unknown or ambiguous id, a finding that is not open, a missing
    /// reason, or deferring a blocker or material finding.
    pub fn dispose(
        &mut self,
        id: &str,
        lens: Option<&str>,
        to: Disposition,
        reason: Option<&str>,
    ) -> Result<&Finding, LedgerError> {
        let matches: Vec<usize> = self
            .findings
            .iter()
            .enumerate()
            .filter(|(_, f)| f.id == id && lens.is_none_or(|l| f.lens == l))
            .map(|(i, _)| i)
            .collect();
        let position = match matches.as_slice() {
            [] => return Err(LedgerError::NotFound(id.to_owned())),
            [one] => *one,
            many => {
                let lenses = many
                    .iter()
                    .map(|i| self.findings[*i].lens.clone())
                    .collect();
                return Err(LedgerError::Ambiguous(id.to_owned(), lenses));
            }
        };
        let finding = &mut self.findings[position];
        if finding.disposition != Disposition::Open {
            return Err(LedgerError::NotOpen(id.to_owned(), finding.disposition));
        }
        let reason = reason.map(str::trim).filter(|r| !r.is_empty());
        match to {
            Disposition::Open => return Err(LedgerError::ToOpen),
            Disposition::Fixed => {}
            Disposition::Rejected | Disposition::Deferred => {
                if reason.is_none() {
                    return Err(LedgerError::ReasonRequired(to));
                }
                if to == Disposition::Deferred && finding.severity.blocks() {
                    return Err(LedgerError::CannotDefer(id.to_owned()));
                }
            }
        }
        finding.disposition = to;
        finding.reason = reason.map(str::to_owned);
        Ok(finding)
    }

    /// The brief for `lens`: only that lens's findings.
    #[must_use]
    pub fn brief(&self, lens: &str) -> Brief<'_> {
        let own = || self.findings.iter().filter(|f| f.lens == lens);
        Brief {
            lens: lens.to_owned(),
            round: self
                .rounds
                .iter()
                .filter(|r| r.lens == lens)
                .map(|r| r.n)
                .max()
                .unwrap_or(0),
            open: own()
                .filter(|f| f.disposition == Disposition::Open)
                .collect(),
            settled: own()
                .filter(|f| f.disposition != Disposition::Open)
                .collect(),
        }
    }

    /// The computed verdict: approve iff no active lens has an open blocker or material finding.
    #[must_use]
    pub fn verdict(&self) -> RoundVerdict {
        let mut blocking: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for finding in self.findings.iter().filter(|f| f.blocks()) {
            if self.active_lenses.contains(&finding.lens) {
                blocking
                    .entry(finding.lens.clone())
                    .or_default()
                    .push(finding.id.clone());
            }
        }
        let round = self.rounds.iter().map(|r| r.n).max().unwrap_or(0);
        RoundVerdict {
            approve: blocking.is_empty(),
            round,
            max_rounds: self.max_rounds,
            max_rounds_reached: round >= self.max_rounds,
            blocking,
        }
    }

    /// Re-maps the lines of the open findings across a delta. A finding whose line was rewritten
    /// or removed keeps its line and is marked [`LineStatus::Changed`] for good; a renamed file
    /// re-keys its findings.
    pub fn shift(&mut self, changes: &[FileChange]) -> Shifted {
        let mut shifted = Shifted::default();
        for finding in &mut self.findings {
            if finding.disposition != Disposition::Open {
                continue;
            }
            let Some(change) = changes.iter().find(|c| c.old == finding.file) else {
                continue;
            };
            match change.map(finding.line) {
                Mapped::Moved(line) => {
                    if line != finding.line {
                        shifted.moved += 1;
                    }
                    finding.line = line;
                }
                Mapped::Changed => {
                    if finding.line_status != LineStatus::Changed {
                        shifted.changed += 1;
                    }
                    finding.line_status = LineStatus::Changed;
                }
            }
            if let Some(new) = &change.new {
                finding.file.clone_from(new);
            }
        }
        shifted
    }
}
