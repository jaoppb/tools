//! Finding ids and the `review-finding/v1` JSON of a parsed reviewer output.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::domain::review::findings::{Finding, Parsed, RawFinding, normalise_issue};

/// The schema name of a finding.
pub const FINDING_SCHEMA: &str = "review-finding/v1";
/// The schema name of `findings parse --json`.
pub const PARSE_SCHEMA: &str = "review-findings-parse/v1";

/// `f-` and the first eight hex digits of the SHA-256 of the file and the normalised issue. The
/// line is not part of it, so a finding keeps its id when code moves.
#[must_use]
pub fn fingerprint(file: &str, issue: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(file.as_bytes());
    hasher.update([0]);
    hasher.update(normalise_issue(issue).as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("f-{hex}")
}

/// The ids of the findings of `parsed`, in order.
#[must_use]
pub fn ids(parsed: &Parsed) -> Vec<String> {
    parsed
        .findings
        .iter()
        .map(|f| fingerprint(&f.file, &f.issue))
        .collect()
}

/// The `review-finding/v1` object of `finding`, with a `line_status` when `status` is set.
#[must_use]
pub fn finding_value(finding: &Finding, status: bool) -> Value {
    let mut value = json!({
        "id": finding.id,
        "lens": finding.lens,
        "severity": finding.severity.as_str(),
        "location": {"file": finding.file, "line": finding.line},
        "issue": finding.issue,
        "fix": finding.fix,
        "disposition": finding.disposition.as_str(),
        "reason": finding.reason,
        "round": finding.round,
    });
    if status {
        value["line_status"] = json!(finding.line_status.as_str());
    }
    value
}

/// The JSON of a valid reviewer output: its findings as `review-finding/v1`, the ids it
/// confirms fixed and its verdict.
///
/// # Errors
///
/// Never in practice; the serializer's error is passed on.
pub fn parse_json(lens: &str, round: u32, parsed: &Parsed) -> Result<String, serde_json::Error> {
    let findings: Vec<Value> = parsed
        .findings
        .iter()
        .zip(ids(parsed))
        .map(|(raw, id): (&RawFinding, String)| {
            finding_value(&Finding::new(id, lens, round, raw.clone()), false)
        })
        .collect();
    serde_json::to_string_pretty(&json!({
        "schema": PARSE_SCHEMA,
        "lens": lens,
        "round": round,
        "verdict": parsed.verdict.as_str(),
        "fixed_checks": parsed.fixed_checks,
        "findings": findings,
    }))
}
