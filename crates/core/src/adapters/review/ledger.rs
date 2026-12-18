//! `review-ledger/v1` as a JSON file, written atomically.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::findings::{FINDING_SCHEMA, finding_value};
use crate::domain::review::findings::{Disposition, Finding, LineStatus, Severity, Verdict};
use crate::domain::review::ledger::{Added, Brief, Ledger, Round, RoundVerdict, Shifted};

/// The error of the JSON writers.
pub type JsonError = serde_json::Error;

/// The schema name of a ledger.
pub const SCHEMA: &str = "review-ledger/v1";

/// Why a ledger file cannot be read or written.
#[derive(Debug, thiserror::Error)]
pub enum LedgerFileError {
    /// The file cannot be read or written.
    #[error("{path}: {source}")]
    Io {
        /// The file.
        path: String,
        /// The cause.
        source: std::io::Error,
    },
    /// Not JSON of the ledger's shape.
    #[error("{path}: not a review ledger: {source}")]
    Shape {
        /// The file.
        path: String,
        /// The cause.
        source: serde_json::Error,
    },
    /// A ledger of another schema.
    #[error("{path}: unsupported schema `{found}`, expected `{SCHEMA}`")]
    Schema {
        /// The file.
        path: String,
        /// The schema found.
        found: String,
    },
    /// A name that is not a severity, verdict or disposition.
    #[error("{path}: unknown {what} `{value}`")]
    Value {
        /// The file.
        path: String,
        /// What was being read.
        what: &'static str,
        /// The value found.
        value: String,
    },
}

#[derive(Serialize, Deserialize)]
struct Wire {
    schema: String,
    base: String,
    prev_round_sha: Option<String>,
    active_lenses: Vec<String>,
    max_rounds: u32,
    rounds: Vec<WireRound>,
    findings: Vec<WireFinding>,
}

#[derive(Serialize, Deserialize)]
struct WireRound {
    n: u32,
    lens: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sha: Option<String>,
    verdict: String,
    added_ids: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct WireLocation {
    file: String,
    line: u32,
}

#[derive(Serialize, Deserialize)]
struct WireFinding {
    id: String,
    lens: String,
    severity: String,
    location: WireLocation,
    issue: String,
    fix: String,
    disposition: String,
    reason: Option<String>,
    round: u32,
    #[serde(default = "current")]
    line_status: String,
}

fn current() -> String {
    LineStatus::Current.as_str().to_owned()
}

/// Reads a ledger file.
///
/// # Errors
///
/// A [`LedgerFileError`] when the file is unreadable, of another schema or malformed.
pub fn load(path: &Path) -> Result<Ledger, LedgerFileError> {
    let shown = path.display().to_string();
    let text = std::fs::read_to_string(path).map_err(|source| LedgerFileError::Io {
        path: shown.clone(),
        source,
    })?;
    from_json(&text, &shown)
}

/// Writes a ledger file through a temporary file and a rename, so a failed run never leaves a
/// half-written ledger.
///
/// # Errors
///
/// A [`LedgerFileError`] when the file cannot be written.
pub fn save(path: &Path, ledger: &Ledger) -> Result<(), LedgerFileError> {
    let shown = path.display().to_string();
    let io = |source| LedgerFileError::Io {
        path: shown.clone(),
        source,
    };
    let text = to_json(ledger).map_err(|source| LedgerFileError::Shape {
        path: shown.clone(),
        source,
    })?;
    let mut name = path
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_default();
    name.push(format!(".tmp-{}", std::process::id()));
    let temp = path.with_file_name(name);
    std::fs::write(&temp, format!("{text}\n")).map_err(io)?;
    std::fs::rename(&temp, path).map_err(|source| {
        let _ = std::fs::remove_file(&temp);
        LedgerFileError::Io {
            path: shown.clone(),
            source,
        }
    })
}

/// The pretty JSON of `ledger`.
///
/// # Errors
///
/// Never in practice; the serializer's error is passed on.
pub fn to_json(ledger: &Ledger) -> Result<String, serde_json::Error> {
    let wire = Wire {
        schema: SCHEMA.to_owned(),
        base: ledger.base.clone(),
        prev_round_sha: ledger.prev_round_sha.clone(),
        active_lenses: ledger.active_lenses.clone(),
        max_rounds: ledger.max_rounds,
        rounds: ledger
            .rounds
            .iter()
            .map(|r| WireRound {
                n: r.n,
                lens: r.lens.clone(),
                sha: r.sha.clone(),
                verdict: r.verdict.as_str().to_owned(),
                added_ids: r.added_ids.clone(),
            })
            .collect(),
        findings: ledger
            .findings
            .iter()
            .map(|f| WireFinding {
                id: f.id.clone(),
                lens: f.lens.clone(),
                severity: f.severity.as_str().to_owned(),
                location: WireLocation {
                    file: f.file.clone(),
                    line: f.line,
                },
                issue: f.issue.clone(),
                fix: f.fix.clone(),
                disposition: f.disposition.as_str().to_owned(),
                reason: f.reason.clone(),
                round: f.round,
                line_status: f.line_status.as_str().to_owned(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&wire)
}

/// Reads a ledger from JSON text.
///
/// # Errors
///
/// A [`LedgerFileError`] for another schema or a malformed ledger.
pub fn from_str(text: &str) -> Result<Ledger, LedgerFileError> {
    from_json(text, "ledger")
}

fn from_json(text: &str, path: &str) -> Result<Ledger, LedgerFileError> {
    let wire: Wire = serde_json::from_str(text).map_err(|source| LedgerFileError::Shape {
        path: path.to_owned(),
        source,
    })?;
    if wire.schema != SCHEMA {
        return Err(LedgerFileError::Schema {
            path: path.to_owned(),
            found: wire.schema,
        });
    }
    let bad = |what, value: &str| LedgerFileError::Value {
        path: path.to_owned(),
        what,
        value: value.to_owned(),
    };
    let mut rounds = Vec::new();
    for r in wire.rounds {
        rounds.push(Round {
            n: r.n,
            verdict: Verdict::parse(&r.verdict).ok_or_else(|| bad("verdict", &r.verdict))?,
            lens: r.lens,
            sha: r.sha,
            added_ids: r.added_ids,
        });
    }
    let mut findings = Vec::new();
    for f in wire.findings {
        findings.push(Finding {
            severity: Severity::parse(&f.severity).ok_or_else(|| bad("severity", &f.severity))?,
            disposition: Disposition::parse(&f.disposition)
                .ok_or_else(|| bad("disposition", &f.disposition))?,
            line_status: LineStatus::parse(&f.line_status)
                .ok_or_else(|| bad("line_status", &f.line_status))?,
            id: f.id,
            lens: f.lens,
            file: f.location.file,
            line: f.location.line,
            issue: f.issue,
            fix: f.fix,
            reason: f.reason,
            round: f.round,
        });
    }
    Ok(Ledger {
        base: wire.base,
        prev_round_sha: wire.prev_round_sha,
        active_lenses: wire.active_lenses,
        max_rounds: wire.max_rounds,
        rounds,
        findings,
    })
}

/// The JSON of what `add` did.
///
/// # Errors
///
/// Never in practice; the serializer's error is passed on.
pub fn added_json(lens: &str, round: u32, added: &Added) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&json!({
        "lens": lens,
        "round": round,
        "added": added.added,
        "recurred": added.recurred,
        "fixed": added.fixed,
    }))
}

/// The JSON of what `shift` did.
///
/// # Errors
///
/// Never in practice; the serializer's error is passed on.
pub fn shifted_json(shifted: &Shifted, ledger: &Ledger) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&json!({
        "moved": shifted.moved,
        "changed": shifted.changed,
        "prev_round_sha": ledger.prev_round_sha,
        "active_lenses": ledger.active_lenses,
    }))
}

/// The JSON of a per-lens brief: the lens's open findings in full, its settled ones in short,
/// and the ids a reviewer may cite in `fixed-check:`.
///
/// # Errors
///
/// Never in practice; the serializer's error is passed on.
pub fn brief_json(brief: &Brief<'_>) -> Result<String, serde_json::Error> {
    let settled: Vec<Value> = brief
        .settled
        .iter()
        .map(|f| {
            json!({
                "id": f.id,
                "disposition": f.disposition.as_str(),
                "reason": f.reason,
                "summary": summary(f),
            })
        })
        .collect();
    serde_json::to_string_pretty(&json!({
        "schema": "review-ledger-brief/v1",
        "finding_schema": FINDING_SCHEMA,
        "lens": brief.lens,
        "round": brief.round,
        "open": brief.open.iter().map(|f| finding_value(f, true)).collect::<Vec<_>>(),
        "settled": settled,
        "prior_ids": brief.open.iter().chain(&brief.settled).map(|f| f.id.clone()).collect::<Vec<_>>(),
    }))
}

/// The one line that stands for a settled finding.
#[must_use]
pub fn summary(finding: &Finding) -> String {
    let reason = finding
        .reason
        .as_deref()
        .map(|r| format!(" ({r})"))
        .unwrap_or_default();
    format!(
        "{} {} {}:{} {}{}",
        finding.id,
        finding.disposition.as_str(),
        finding.file,
        finding.line,
        finding.issue,
        reason
    )
}

/// The JSON of the computed verdict.
///
/// # Errors
///
/// Never in practice; the serializer's error is passed on.
pub fn verdict_json(verdict: &RoundVerdict) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&json!({
        "schema": "review-ledger-verdict/v1",
        "verdict": if verdict.approve { "approve" } else { "reject" },
        "round": verdict.round,
        "max_rounds": verdict.max_rounds,
        "max_rounds_reached": verdict.max_rounds_reached,
        "blocking": verdict.blocking,
    }))
}
