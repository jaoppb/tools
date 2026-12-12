//! Renders findings (text, JSON, SARIF) and the rule catalogue (JSON).

use serde_json::{Value as Json, json};

use crate::domain::design::{Catalogue, Finding, Param, Severity};

/// The output format of `tools design check`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// One finding per line, with its fix hint.
    Text,
    /// `{"findings": [...], "errors": n, "warnings": n}`.
    Json,
    /// SARIF 2.1.0.
    Sarif,
}

/// How many findings are errors.
#[must_use]
pub fn errors(findings: &[Finding]) -> usize {
    findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .count()
}

/// Renders `findings`; every format ends in a newline.
#[must_use]
pub fn render(findings: &[Finding], format: Format) -> String {
    match format {
        Format::Text => text(findings),
        Format::Json => pretty(&json_report(findings)),
        Format::Sarif => pretty(&sarif(findings)),
    }
}

fn text(findings: &[Finding]) -> String {
    let mut out = String::new();
    for finding in findings {
        out.push_str(&format!(
            "{}:{}: {} [{}] {}\n    fix: {}\n",
            finding.file, finding.line, finding.severity, finding.id, finding.message, finding.hint
        ));
    }
    let errors = errors(findings);
    let warnings = findings.len() - errors;
    if findings.is_empty() {
        out.push_str("design context OK\n");
    } else {
        out.push_str(&format!("{errors} error(s), {warnings} warning(s)\n"));
    }
    out
}

fn finding_json(finding: &Finding) -> Json {
    json!({
        "id": finding.id,
        "severity": finding.severity.as_str(),
        "file": finding.file,
        "line": finding.line,
        "message": finding.message,
        "hint": finding.hint,
    })
}

fn json_report(findings: &[Finding]) -> Json {
    let errors = errors(findings);
    json!({
        "findings": findings.iter().map(finding_json).collect::<Vec<_>>(),
        "errors": errors,
        "warnings": findings.len() - errors,
    })
}

fn sarif(findings: &[Finding]) -> Json {
    let mut ids: Vec<&str> = findings.iter().map(|finding| finding.id).collect();
    ids.sort_unstable();
    ids.dedup();
    let results: Vec<Json> = findings
        .iter()
        .map(|finding| {
            json!({
                "ruleId": finding.id,
                "level": finding.severity.as_str(),
                "message": { "text": format!("{} (fix: {})", finding.message, finding.hint) },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": finding.file },
                        "region": { "startLine": finding.line },
                    }
                }],
            })
        })
        .collect();
    json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": {
                "name": "tools design",
                "rules": ids.iter().map(|id| json!({ "id": id })).collect::<Vec<_>>(),
            } },
            "results": results,
        }],
    })
}

/// The catalogue as the JSON `tools design rules --format json` prints and adapters check in.
#[must_use]
pub fn catalogue_json(catalogue: &Catalogue) -> String {
    let rules: Vec<Json> = catalogue
        .rules
        .iter()
        .map(|rule| {
            let params: serde_json::Map<String, Json> = rule
                .params
                .iter()
                .map(|(name, param)| {
                    let value = match param {
                        Param::Number(number) => json!(number),
                        Param::Text(text) => json!(text),
                        Param::List(list) => json!(list),
                    };
                    ((*name).to_owned(), value)
                })
                .collect();
            json!({
                "id": rule.id,
                "severity": rule.severity.as_str(),
                "summary": rule.summary,
                "params": params,
            })
        })
        .collect();
    pretty(&json!({ "version": catalogue.version, "rules": rules }))
}

fn pretty(value: &Json) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::{Format, render};
    use crate::domain::design::{Finding, Severity};

    fn finding() -> Finding {
        Finding {
            id: "design/gaps-empty",
            severity: Severity::Error,
            file: "design/tokens.json".to_owned(),
            line: 7,
            message: "gaps must not be empty".to_owned(),
            hint: "list a gap".to_owned(),
        }
    }

    #[test]
    fn text_has_file_line_and_a_fix_hint() {
        let out = render(&[finding()], Format::Text);
        assert!(out.starts_with("design/tokens.json:7: error [design/gaps-empty]"));
        assert!(out.contains("fix: list a gap"));
    }

    #[test]
    fn sarif_names_the_rule_file_and_line() {
        let out: serde_json::Value =
            serde_json::from_str(&render(&[finding()], Format::Sarif)).expect("json");
        let result = &out["runs"][0]["results"][0];
        assert_eq!(result["ruleId"], "design/gaps-empty");
        assert_eq!(
            result["locations"][0]["physicalLocation"]["region"]["startLine"],
            7
        );
        assert_eq!(out["version"], "2.1.0");
    }

    #[test]
    fn json_counts_errors_and_warnings() {
        let out: serde_json::Value =
            serde_json::from_str(&render(&[finding()], Format::Json)).expect("json");
        assert_eq!(out["errors"], 1);
        assert_eq!(out["warnings"], 0);
    }
}
