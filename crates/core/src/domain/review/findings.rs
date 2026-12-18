//! A reviewer's findings: the one-line pipe format, its grammar and the checks a verdict must
//! pass. Nothing here is silently dropped: every malformed line is an error with its line number.
//!
//! ```text
//! <severity> | <file>:<line> | <issue> | <fix>
//! fixed-check: f-3a91c2e0, f-0b12cd34
//! verdict: approve|reject
//! ```

use std::fmt;

/// How much a finding blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Must be fixed; blocks approval.
    Blocker,
    /// Should be fixed; blocks approval.
    Material,
    /// Optional polish; never blocks.
    Nitpick,
}

impl Severity {
    /// The name used in the pipe format and in JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blocker => "blocker",
            Self::Material => "material",
            Self::Nitpick => "nitpick",
        }
    }

    /// The severity named `name`, lowercase.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "blocker" => Some(Self::Blocker),
            "material" => Some(Self::Material),
            "nitpick" => Some(Self::Nitpick),
            _ => None,
        }
    }

    /// Whether an open finding of this severity blocks approval.
    #[must_use]
    pub const fn blocks(self) -> bool {
        matches!(self, Self::Blocker | Self::Material)
    }
}

/// A reviewer's verdict on a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// No blocking finding.
    Approve,
    /// At least one blocking finding.
    Reject,
}

impl Verdict {
    /// The name used in the pipe format and in JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Reject => "reject",
        }
    }

    /// The verdict named `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "approve" => Some(Self::Approve),
            "reject" => Some(Self::Reject),
            _ => None,
        }
    }
}

/// Where a finding stands: `open -> fixed | rejected | deferred`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disposition {
    /// Not handled yet.
    Open,
    /// Fixed in the code.
    Fixed,
    /// Disagreed with; needs a reason.
    Rejected,
    /// Postponed; needs a reason, never for a blocker or material finding.
    Deferred,
}

impl Disposition {
    /// The name used in JSON and on the command line.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Fixed => "fixed",
            Self::Rejected => "rejected",
            Self::Deferred => "deferred",
        }
    }

    /// The disposition named `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "open" => Some(Self::Open),
            "fixed" => Some(Self::Fixed),
            "rejected" => Some(Self::Rejected),
            "deferred" => Some(Self::Deferred),
            _ => None,
        }
    }
}

/// Whether a finding's line still points at the code the reviewer saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineStatus {
    /// Untouched by every delta since the finding was reported (or re-mapped cleanly).
    Current,
    /// A delta rewrote or removed the line: the reviewer must look again.
    Changed,
}

impl LineStatus {
    /// The name used in JSON.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Changed => "changed",
        }
    }

    /// The status named `name`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "current" => Some(Self::Current),
            "changed" => Some(Self::Changed),
            _ => None,
        }
    }
}

/// A finding as a reviewer wrote it, before it has an id, a lens or a round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFinding {
    /// How much it blocks.
    pub severity: Severity,
    /// The file it is about.
    pub file: String,
    /// The 1-based line.
    pub line: u32,
    /// What is wrong.
    pub issue: String,
    /// How to fix it.
    pub fix: String,
}

/// A finding of a ledger (`review-finding/v1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// `f-` and eight hex digits of the fingerprint of the file and the normalised issue.
    pub id: String,
    /// The lens that reported it.
    pub lens: String,
    /// How much it blocks.
    pub severity: Severity,
    /// The file it is about.
    pub file: String,
    /// The 1-based line, re-mapped across deltas.
    pub line: u32,
    /// What is wrong.
    pub issue: String,
    /// How to fix it.
    pub fix: String,
    /// Where it stands.
    pub disposition: Disposition,
    /// Why it was rejected or deferred.
    pub reason: Option<String>,
    /// The round that reported it.
    pub round: u32,
    /// Whether the line is still trustworthy.
    pub line_status: LineStatus,
}

impl Finding {
    /// A new open finding.
    #[must_use]
    pub fn new(id: String, lens: &str, round: u32, raw: RawFinding) -> Self {
        Self {
            id,
            lens: lens.to_owned(),
            severity: raw.severity,
            file: raw.file,
            line: raw.line,
            issue: raw.issue,
            fix: raw.fix,
            disposition: Disposition::Open,
            reason: None,
            round,
            line_status: LineStatus::Current,
        }
    }

    /// Whether this finding is open and blocks approval.
    #[must_use]
    pub fn blocks(&self) -> bool {
        self.disposition == Disposition::Open && self.severity.blocks()
    }
}

/// What a reviewer's output holds once it is valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// The findings, in order.
    pub findings: Vec<RawFinding>,
    /// Prior ids the reviewer confirms fixed.
    pub fixed_checks: Vec<String>,
    /// The reviewer's verdict.
    pub verdict: Verdict,
}

/// One problem of a reviewer's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// The 1-based line, or 0 for a problem of the whole output.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            f.write_str(&self.message)
        } else {
            write!(f, "line {}: {}", self.line, self.message)
        }
    }
}

/// Whether `id` has the shape of a finding id.
#[must_use]
pub fn is_finding_id(id: &str) -> bool {
    id.strip_prefix("f-").is_some_and(|hex| {
        hex.len() == 8 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// The issue text the fingerprint is taken over: lowercase, punctuation removed, whitespace
/// collapsed, so a re-wrapped or re-punctuated finding keeps its id.
#[must_use]
pub fn normalise_issue(issue: &str) -> String {
    let cleaned: String = issue
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    cleaned
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parses a reviewer's output.
///
/// # Errors
///
/// Every problem found, never just the first: a malformed line, a missing or repeated verdict, a
/// bad `fixed-check` id, `approve` with a blocking finding, `reject` with none.
pub fn parse_output(text: &str) -> Result<Parsed, Vec<ParseError>> {
    let mut errors = Vec::new();
    let mut findings = Vec::new();
    let mut fixed_checks: Vec<String> = Vec::new();
    let mut verdict: Option<Verdict> = None;
    let mut bad_verdict = false;
    macro_rules! error {
        ($line:expr, $message:expr $(,)?) => {
            errors.push(ParseError {
                line: $line,
                message: $message,
            })
        };
    }
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(value) = keyed(line, "verdict") {
            if verdict.is_some() || bad_verdict {
                error!(number, "a second `verdict:` line".to_owned());
            } else if let Some(parsed) = Verdict::parse(&value.to_lowercase()) {
                verdict = Some(parsed);
            } else {
                bad_verdict = true;
                error!(
                    number,
                    format!("verdict `{value}` is not `approve` or `reject`"),
                );
            }
        } else if let Some(value) = keyed(line, "fixed-check") {
            for id in value.split(|c: char| c == ',' || c.is_whitespace()) {
                if id.is_empty() {
                    continue;
                }
                if is_finding_id(id) {
                    fixed_checks.push(id.to_owned());
                } else {
                    error!(
                        number,
                        format!("`{id}` is not a finding id (`f-` and eight hex digits)"),
                    );
                }
            }
        } else if line.contains('|') {
            match finding(line) {
                Ok(found) => findings.push(found),
                Err(message) => error!(number, message),
            }
        } else {
            error!(
                number,
                format!(
                    "unrecognised line `{}`: expected `<severity> | <file>:<line> | <issue> | <fix>`, `fixed-check:` or `verdict:`",
                    clip(line)
                ),
            );
        }
    }
    if verdict.is_none() && !bad_verdict {
        error!(0, "missing `verdict: approve|reject` line".to_owned());
    }
    if let (true, Some(verdict)) = (errors.is_empty(), verdict) {
        let blocking = findings.iter().filter(|f| f.severity.blocks()).count();
        match verdict {
            Verdict::Approve if blocking > 0 => error!(
                0,
                format!("`verdict: approve` contradicts {blocking} blocker/material finding(s)"),
            ),
            Verdict::Reject if blocking == 0 => error!(
                0,
                "`verdict: reject` without a blocker or material finding".to_owned(),
            ),
            _ => {}
        }
    }
    match (errors.is_empty(), verdict) {
        (true, Some(verdict)) => Ok(Parsed {
            findings,
            fixed_checks,
            verdict,
        }),
        _ => Err(errors),
    }
}

fn keyed<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let (head, value) = line.split_once(':')?;
    head.trim()
        .eq_ignore_ascii_case(key)
        .then_some(value.trim())
}

fn clip(line: &str) -> String {
    let mut text: String = line.chars().take(60).collect();
    if line.chars().count() > 60 {
        text.push('…');
    }
    text
}

fn finding(line: &str) -> Result<RawFinding, String> {
    let fields: Vec<&str> = line.splitn(4, '|').map(str::trim).collect();
    if fields.len() != 4 {
        return Err(format!(
            "expected 4 `|`-separated fields (severity | file:line | issue | fix), found {}",
            fields.len()
        ));
    }
    let severity = Severity::parse(&fields[0].to_lowercase()).ok_or_else(|| {
        format!(
            "severity `{}` is not `blocker`, `material` or `nitpick`",
            fields[0]
        )
    })?;
    let (file, number) = fields[1]
        .rsplit_once(':')
        .ok_or_else(|| format!("location `{}` is not `<file>:<line>`", fields[1]))?;
    let line_number = number
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|n| *n >= 1)
        .ok_or_else(|| format!("line `{number}` is not a positive number"))?;
    let file = file.trim();
    if file.is_empty() {
        return Err("the file of the location is empty".to_owned());
    }
    if fields[2].is_empty() {
        return Err("the issue is empty".to_owned());
    }
    if fields[3].is_empty() {
        return Err("the fix is empty".to_owned());
    }
    Ok(RawFinding {
        severity,
        file: file.to_owned(),
        line: line_number,
        issue: fields[2].to_owned(),
        fix: fields[3].to_owned(),
    })
}
