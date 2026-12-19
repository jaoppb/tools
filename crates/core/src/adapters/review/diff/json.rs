//! `review-diff/v1` as JSON.

use serde_json::{Value, json};

use crate::domain::review::diff::{Decision, Facts, Report, Signals};

use super::SCHEMA;

fn signals(signals: &Signals) -> Value {
    json!({
        "pub_signature": signals.pub_signature(),
        "pub_signature_added": signals.pub_signature_added,
        "pub_signature_removed": signals.pub_signature_removed,
        "fn_signature": signals.fn_signature(),
        "fn_signature_added": signals.fn_signature_added,
        "fn_signature_removed": signals.fn_signature_removed,
        "md_heading": signals.md_heading(),
        "md_heading_added": signals.md_heading_added,
        "md_heading_removed": signals.md_heading_removed,
        "config_key": signals.config_key(),
        "config_key_added": signals.config_key_added,
        "config_key_removed": signals.config_key_removed,
        "log_call": signals.log_call(),
        "log_call_added": signals.log_call_added,
        "log_call_removed": signals.log_call_removed,
        "meta_tag": signals.meta_tag(),
        "meta_tag_added": signals.meta_tag_added,
        "meta_tag_removed": signals.meta_tag_removed,
        "async_io": signals.async_io(),
        "async_io_added": signals.async_io_added,
        "async_io_removed": signals.async_io_removed,
    })
}

fn facts(facts: &Facts) -> Value {
    json!({
        "files": facts.files.iter().map(|file| json!({
            "path": file.path,
            "old_path": file.old_path,
            "status": file.status.as_str(),
            "kind": file.kind,
            "added": file.added,
            "removed": file.removed,
            "signals": signals(&file.signals),
        })).collect::<Vec<_>>(),
        "lines": {
            "added": facts.added(),
            "removed": facts.removed(),
            "total": facts.added() + facts.removed(),
        },
        "signals": signals(&facts.signals()),
    })
}

fn decision(decision: &Decision) -> Value {
    json!({"name": decision.name, "rule": decision.rule, "expr": decision.expr})
}

fn decisions(items: &[Decision]) -> Vec<Value> {
    items.iter().map(decision).collect()
}

/// The pretty `review-diff/v1` JSON of `report`.
///
/// # Errors
///
/// Never in practice; the serializer's error is passed on.
pub fn report_json(report: &Report) -> Result<String, serde_json::Error> {
    let value = json!({
        "schema": SCHEMA,
        "range": {"base": report.base, "head": report.head, "prev": report.prev},
        "round": report.round(),
        "trivial": {
            "value": report.trivial.value,
            "rule": report.trivial.rule,
            "reason": report.trivial.reason,
        },
        "baselines": decisions(&report.baselines),
        "active_lenses": report.active_lenses.iter().map(|lens| {
            let mut value = decision(&lens.decision);
            value["hard"] = json!(lens.hard);
            value
        }).collect::<Vec<_>>(),
        "invalidated_lenses": decisions(&report.invalidated_lenses),
        "newly_activated_lenses": decisions(&report.newly_activated_lenses),
        "baseline_rerun": {
            "value": report.baseline_rerun.value,
            "baselines": decisions(&report.baseline_rerun.baselines),
        },
        "prose_lenses": report.prose_lenses.iter().map(|lens| {
            json!({"name": lens.name, "reason": lens.reason})
        }).collect::<Vec<_>>(),
        "diff": facts(&report.diff),
        "delta": report.delta.as_ref().map(facts),
    });
    serde_json::to_string_pretty(&value)
}
