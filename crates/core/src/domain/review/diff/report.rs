//! The result of one classification and the rule behind each decision in it.

use std::fmt;

use super::facts::{Facts, Signals, Status, UNKNOWN};

/// The built-in rule that re-runs everything when a delta touches a file of unknown kind.
pub const UNKNOWN_KIND_RULE: &str = "unknown-kind-rerun";

/// A named choice and the rule that made it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// The lens or baseline.
    pub name: String,
    /// The rule that fired, such as `lens.security.when`.
    pub rule: String,
    /// The expression of the rule, or a sentence for a built-in rule.
    pub expr: String,
}

/// An active lens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lens {
    /// The lens and its rule.
    pub decision: Decision,
    /// Whether it is a hard lens.
    pub hard: bool,
}

/// A lens the engine does not decide: the orchestrator judges it from prose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProseLens {
    /// The lens.
    pub name: String,
    /// Why no rule decides it.
    pub reason: String,
}

/// Whether the diff is trivial, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trivial {
    /// Whether it is.
    pub value: bool,
    /// The rule that decided.
    pub rule: String,
    /// What it saw.
    pub reason: String,
}

/// The baselines to run again in the next round.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rerun {
    /// Whether any baseline runs again.
    pub value: bool,
    /// Which, each with its rule.
    pub baselines: Vec<Decision>,
}

/// The classification of `base..head`, with the delta since `prev` when there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The base of the range.
    pub base: String,
    /// The head of the range.
    pub head: String,
    /// The commit of the previous round.
    pub prev: Option<String>,
    /// The files of `base..head`.
    pub diff: Facts,
    /// The files of `prev..head`.
    pub delta: Option<Facts>,
    /// Whether the diff is trivial.
    pub trivial: Trivial,
    /// The baselines selected.
    pub baselines: Vec<Decision>,
    /// The lenses active on the diff.
    pub active_lenses: Vec<Lens>,
    /// Lenses of the last round that the delta invalidates.
    pub invalidated_lenses: Vec<Decision>,
    /// Lenses active now that the last round did not run.
    pub newly_activated_lenses: Vec<Decision>,
    /// The baselines to run again.
    pub baseline_rerun: Rerun,
    /// The lenses no rule decides, for the orchestrator to judge.
    pub prose_lenses: Vec<ProseLens>,
}

impl Report {
    /// 1 for a first round, 2 once there is a previous round.
    #[must_use]
    pub const fn round(&self) -> u8 {
        if self.prev.is_some() { 2 } else { 1 }
    }
}

/// Whether `facts` is trivial: no hard lens, no structural signal, no file added, removed or
/// renamed, and no file of unknown kind. `hard_lens` names an active hard lens.
#[must_use]
pub fn trivial(facts: &Facts, hard_lens: Option<&str>) -> Trivial {
    let no = |rule: &str, reason: String| Trivial {
        value: false,
        rule: rule.to_owned(),
        reason,
    };
    if facts.is_empty() {
        return Trivial {
            value: true,
            rule: "trivial.empty".to_owned(),
            reason: "no file changed".to_owned(),
        };
    }
    if let Some(name) = hard_lens {
        return no("trivial.hard-lens", format!("hard lens `{name}` is active"));
    }
    let signals = facts.signals();
    if signals.any() {
        return no("trivial.signal", signal_text(&signals));
    }
    if let Some(file) = facts
        .files
        .iter()
        .find(|file| file.status != Status::Modified)
    {
        return no(
            "trivial.file-change",
            format!("{} {}", file.status.as_str(), file.path),
        );
    }
    if let Some(file) = facts.files.iter().find(|file| file.kind == UNKNOWN) {
        return no(
            "trivial.unknown-kind",
            format!("{} has no known kind", file.path),
        );
    }
    Trivial {
        value: true,
        rule: "trivial.no-blocking-signal".to_owned(),
        reason: "no hard lens, structural signal, file change or unknown kind".to_owned(),
    }
}

fn signal_text(signals: &Signals) -> String {
    [
        ("pub_signature", signals.pub_signature()),
        ("fn_signature", signals.fn_signature()),
        ("md_heading", signals.md_heading()),
        ("config_key", signals.config_key()),
    ]
    .iter()
    .filter(|(_, count)| *count > 0)
    .map(|(name, count)| format!("{name}={count}"))
    .collect::<Vec<_>>()
    .join(", ")
}

fn list(formatter: &mut fmt::Formatter<'_>, title: &str, items: &[Decision]) -> fmt::Result {
    if items.is_empty() {
        return Ok(());
    }
    writeln!(formatter, "{title}:")?;
    for item in items {
        writeln!(formatter, "  {} [{}]", item.name, item.rule)?;
    }
    Ok(())
}

impl fmt::Display for Report {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "review diff {}..{}", self.base, self.head)?;
        match &self.prev {
            Some(prev) => writeln!(formatter, " (round 2, since {prev})")?,
            None => writeln!(formatter, " (round 1)")?,
        }
        writeln!(
            formatter,
            "files: {} (+{} -{})",
            self.diff.files.len(),
            self.diff.added(),
            self.diff.removed()
        )?;
        writeln!(
            formatter,
            "trivial: {} [{}] {}",
            if self.trivial.value { "yes" } else { "no" },
            self.trivial.rule,
            self.trivial.reason
        )?;
        list(formatter, "baselines", &self.baselines)?;
        if !self.active_lenses.is_empty() {
            writeln!(formatter, "active lenses:")?;
            for lens in &self.active_lenses {
                let hard = if lens.hard { " (hard)" } else { "" };
                writeln!(
                    formatter,
                    "  {}{hard} [{}]",
                    lens.decision.name, lens.decision.rule
                )?;
            }
        }
        if !self.prose_lenses.is_empty() {
            writeln!(formatter, "prose-judged lenses (not engine-decided):")?;
            for lens in &self.prose_lenses {
                writeln!(formatter, "  {}: {}", lens.name, lens.reason)?;
            }
        }
        if self.prev.is_some() {
            list(formatter, "invalidated lenses", &self.invalidated_lenses)?;
            list(
                formatter,
                "newly activated lenses",
                &self.newly_activated_lenses,
            )?;
            writeln!(
                formatter,
                "baseline rerun: {}",
                if self.baseline_rerun.value {
                    "yes"
                } else {
                    "no"
                }
            )?;
            for rerun in &self.baseline_rerun.baselines {
                writeln!(formatter, "  {} [{}]", rerun.name, rerun.rule)?;
            }
        }
        Ok(())
    }
}
