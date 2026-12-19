//! The diff pillar's adapters: the facts of a range from Git, the CEL rules that read them, the
//! two ledger fields the classifier needs, and `review-diff/v1` as JSON.

mod git;
mod json;
mod ledger;
mod rules;

use std::collections::BTreeSet;
use std::path::Path;

use crate::domain::review::diff::{
    Decision, Facts, Kinds, Lens, ProseLens, Report, Rerun, Rules, UNKNOWN, UNKNOWN_KIND_RULE,
    trivial,
};

pub use git::facts;
pub use json::report_json;
pub use ledger::{Previous, read_ledger};

/// The schema name of the classification.
pub const SCHEMA: &str = "review-diff/v1";

/// Why a classification cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DiffError {
    /// Git is missing, the directory is no repository, or a revision does not exist.
    #[error("git: {0}")]
    Git(String),
    /// The range is not `<base>..<head>`.
    #[error("`{0}` is not a range: write <base>..<head>")]
    Range(String),
    /// A rule does not compile or fails.
    #[error("rule {0}")]
    Rule(String),
    /// The ledger cannot be read.
    #[error("ledger: {0}")]
    Ledger(String),
}

/// What to classify.
pub struct Request<'a> {
    /// The repository directory git runs in.
    pub directory: &'a Path,
    /// `<base>..<head>` (or `...`).
    pub range: &'a str,
    /// The commit of the previous round.
    pub prev: Option<&'a str>,
    /// The lenses the previous round ran, when a ledger says so; else they are recomputed.
    pub prev_lenses: Option<&'a [String]>,
    /// The rules.
    pub rules: &'a Rules,
    /// The file kinds.
    pub kinds: &'a Kinds,
}

fn split_range(range: &str) -> Result<(&str, &'static str, &str), DiffError> {
    let (base, operator, head) = if let Some((base, head)) = range.split_once("...") {
        (base, "...", head)
    } else if let Some((base, head)) = range.split_once("..") {
        (base, "..", head)
    } else {
        return Err(DiffError::Range(range.to_owned()));
    };
    if base.is_empty() || head.is_empty() || base.starts_with('-') || head.starts_with('-') {
        return Err(DiffError::Range(range.to_owned()));
    }
    Ok((base, operator, head))
}

fn decision(name: &str, rule: String, expr: &str) -> Decision {
    Decision {
        name: name.to_owned(),
        rule,
        expr: expr.to_owned(),
    }
}

fn unknown_kind(delta: &Facts) -> Option<&str> {
    delta
        .files
        .iter()
        .find(|file| file.kind == UNKNOWN)
        .map(|file| file.path.as_str())
}

/// Classifies `request.range`: the baselines and lenses that apply, whether the diff is trivial,
/// and, for a later round, what the delta since `request.prev` invalidates.
///
/// # Errors
///
/// A [`DiffError`] for a bad range or revision, a rule that does not compile or fails.
pub fn classify(request: &Request<'_>) -> Result<Report, DiffError> {
    let (base, operator, head) = split_range(request.range)?;
    let engine = rules::Engine::compile(request.rules)?;
    let diff = git::facts(request.directory, request.range, request.kinds)?;
    let round = if request.prev.is_some() { 2 } else { 1 };

    let mut active = Vec::new();
    for lens in &engine.lenses {
        let rule = format!("lens.{}.when", lens.name);
        if lens.applies(&rule, &diff, round)? {
            active.push(Lens {
                decision: decision(&lens.name, rule, &lens.when_source),
                hard: lens.hard,
            });
        }
    }
    let mut baselines = Vec::new();
    for baseline in &engine.baselines {
        let rule = format!("baseline.{}.when", baseline.name);
        if baseline.applies(&rule, &diff, round)? {
            baselines.push(decision(&baseline.name, rule, &baseline.when_source));
        }
    }

    let mut report = Report {
        base: base.to_owned(),
        head: head.to_owned(),
        prev: request.prev.map(str::to_owned),
        trivial: trivial(
            &diff,
            active
                .iter()
                .find(|l| l.hard)
                .map(|l| l.decision.name.as_str()),
        ),
        diff,
        delta: None,
        baselines,
        active_lenses: active,
        invalidated_lenses: Vec::new(),
        newly_activated_lenses: Vec::new(),
        baseline_rerun: Rerun::default(),
        prose_lenses: request
            .rules
            .prose_lenses()
            .into_iter()
            .map(|(name, reason)| ProseLens {
                name: name.to_owned(),
                reason: reason.to_owned(),
            })
            .collect(),
    };
    if let Some(prev) = request.prev {
        later_round(&mut report, &engine, request, prev, (base, operator, head))?;
    }
    Ok(report)
}

fn later_round(
    report: &mut Report,
    engine: &rules::Engine,
    request: &Request<'_>,
    prev: &str,
    (base, operator, head): (&str, &str, &str),
) -> Result<(), DiffError> {
    let delta = git::facts(request.directory, &format!("{prev}..{head}"), request.kinds)?;
    let earlier = git::facts(
        request.directory,
        &format!("{base}{operator}{prev}"),
        request.kinds,
    )?;
    let unknown = unknown_kind(&delta).map(str::to_owned);
    let unknown_decision = |name: &str, path: &str| {
        decision(
            name,
            UNKNOWN_KIND_RULE.to_owned(),
            &format!("{path} has no known kind"),
        )
    };

    let prev_lenses: BTreeSet<String> = match request.prev_lenses {
        Some(names) => names.iter().cloned().collect(),
        None => {
            let mut names = BTreeSet::new();
            for lens in &engine.lenses {
                if lens.applies(&format!("lens.{}.when", lens.name), &earlier, 1)? {
                    names.insert(lens.name.clone());
                }
            }
            names
        }
    };
    let mut hard_changed = None;
    for lens in &report.active_lenses {
        let name = &lens.decision.name;
        if !prev_lenses.contains(name) {
            report.newly_activated_lenses.push(lens.decision.clone());
            if lens.hard && hard_changed.is_none() {
                hard_changed = Some(name.clone());
            }
            continue;
        }
        let Some(compiled) = engine.lenses.iter().find(|rule| &rule.name == name) else {
            continue;
        };
        let rule = format!("lens.{name}.invalidated_by");
        let invalidated = if let Some(path) = &unknown {
            report.invalidated_lenses.push(unknown_decision(name, path));
            true
        } else if compiled.invalidated(&rule, &report.diff, &delta, 2)? {
            report
                .invalidated_lenses
                .push(decision(name, rule, &compiled.invalidated_source));
            true
        } else {
            false
        };
        if invalidated && lens.hard && hard_changed.is_none() {
            hard_changed = Some(name.clone());
        }
    }

    for compiled in &engine.baselines {
        let selected = report.baselines.iter().any(|b| b.name == compiled.name);
        if !selected {
            continue;
        }
        let before = compiled.applies(&format!("baseline.{}.when", compiled.name), &earlier, 1)?;
        let rule = format!("baseline.{}.invalidated_by", compiled.name);
        if let Some(path) = &unknown {
            report
                .baseline_rerun
                .baselines
                .push(unknown_decision(&compiled.name, path));
        } else if !before {
            report.baseline_rerun.baselines.push(decision(
                &compiled.name,
                format!("baseline.{}.when", compiled.name),
                &compiled.when_source,
            ));
        } else if compiled.invalidated(&rule, &report.diff, &delta, 2)? {
            report.baseline_rerun.baselines.push(decision(
                &compiled.name,
                rule,
                &compiled.invalidated_source,
            ));
        }
    }
    report.baseline_rerun.value = !report.baseline_rerun.baselines.is_empty();
    report.trivial = trivial(&delta, hard_changed.as_deref());
    report.delta = Some(delta);
    Ok(())
}
