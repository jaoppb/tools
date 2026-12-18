//! The findings and ledger pillar of `tools review`: grammar, fingerprints, state machine,
//! per-lens brief, computed verdict and line re-mapping.
#![cfg(feature = "review")]

use tools_core::adapters::review::findings::{fingerprint, ids};
use tools_core::adapters::review::ledger::{from_str, to_json};
use tools_core::domain::review::findings::{
    Disposition, LineStatus, Verdict, normalise_issue, parse_output,
};
use tools_core::domain::review::ledger::{Ledger, LedgerError};
use tools_core::domain::review::shift::{Mapped, parse_diff};

const VALID_REJECT: &str = "\
# security round 1
blocker | crates/core/src/a.rs:42 | SQL built from user input | use a bound parameter
nitpick | crates/core/src/a.rs:7 | Misleading name | rename it
verdict: reject
";

fn errors(text: &str) -> Vec<String> {
    parse_output(text)
        .expect_err("invalid output")
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn ledger_with(lens: &str, round: u32, text: &str, ledger: &mut Ledger) {
    let parsed = parse_output(text).expect("valid");
    let found = ids(&parsed);
    ledger.add(lens, round, None, parsed, found).expect("added");
}

#[test]
fn valid_output_parses_with_its_verdict() {
    let parsed = parse_output(VALID_REJECT).expect("valid");
    assert_eq!(parsed.verdict, Verdict::Reject);
    assert_eq!(parsed.findings.len(), 2);
    assert_eq!(parsed.findings[0].line, 42);
    assert_eq!(parsed.findings[0].file, "crates/core/src/a.rs");
}

#[test]
fn a_pipe_in_the_fix_stays_in_the_fix() {
    let parsed = parse_output("nitpick | a.rs:1 | x | a | b\nverdict: approve").expect("valid");
    assert_eq!(parsed.findings[0].fix, "a | b");
}

#[test]
fn missing_fields_are_reported_with_the_line() {
    let found = errors("blocker | a.rs:1 | only an issue\nverdict: reject");
    assert_eq!(found.len(), 1);
    assert!(found[0].starts_with("line 1: expected 4"), "{found:?}");
}

#[test]
fn an_empty_fix_and_a_bad_location_are_specific_errors() {
    let found = errors("blocker | a.rs:1 | issue |\nblocker | a.rs | issue | fix\nverdict: reject");
    assert!(
        found
            .iter()
            .any(|e| e.contains("line 1") && e.contains("fix is empty"))
    );
    assert!(
        found
            .iter()
            .any(|e| e.contains("line 2") && e.contains("`a.rs` is not"))
    );
}

#[test]
fn an_unknown_severity_is_named() {
    let found = errors("critical | a.rs:1 | issue | fix\nverdict: reject");
    assert!(found[0].contains("severity `critical`"), "{found:?}");
}

#[test]
fn a_missing_verdict_is_an_error() {
    let found = errors("blocker | a.rs:1 | issue | fix");
    assert_eq!(found, ["missing `verdict: approve|reject` line"]);
}

#[test]
fn approve_with_a_blocking_finding_is_invalid() {
    let found = errors("material | a.rs:1 | issue | fix\nverdict: approve");
    assert!(
        found[0].contains("approve") && found[0].contains("1 blocker/material"),
        "{found:?}"
    );
}

#[test]
fn reject_with_only_a_nitpick_is_invalid() {
    let found = errors("nitpick | a.rs:1 | issue | fix\nverdict: reject");
    assert!(
        found[0].contains("reject") && found[0].contains("without a blocker"),
        "{found:?}"
    );
}

#[test]
fn a_bare_reject_is_invalid() {
    let found = errors("verdict: reject");
    assert!(
        found[0].contains("without a blocker or material"),
        "{found:?}"
    );
}

#[test]
fn a_bad_verdict_a_second_verdict_and_stray_text_are_all_reported() {
    let found = errors("verdict: maybe\nverdict: approve\nthis is prose");
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].contains("`maybe`"));
    assert!(found[1].contains("second"));
    assert!(found[2].contains("unrecognised line"));
}

#[test]
fn a_bad_fixed_check_id_is_reported() {
    let found = errors("fixed-check: f-123\nverdict: approve");
    assert!(found[0].contains("not a finding id"), "{found:?}");
}

#[test]
fn the_id_excludes_the_line_and_ignores_wording_noise() {
    assert_eq!(
        fingerprint("a.rs", "SQL built from  user input!"),
        fingerprint("a.rs", "sql built from user input")
    );
    assert_ne!(fingerprint("a.rs", "x"), fingerprint("b.rs", "x"));
    assert_eq!(normalise_issue("  A, b;  C "), "a b c");
    let moved = parse_output("blocker | a.rs:9 | same issue | f\nverdict: reject").unwrap();
    let before = parse_output("blocker | a.rs:1 | same issue | f\nverdict: reject").unwrap();
    assert_eq!(ids(&moved), ids(&before));
    assert!(ids(&moved)[0].starts_with("f-") && ids(&moved)[0].len() == 10);
}

#[test]
fn rejected_and_deferred_need_a_reason_and_blockers_cannot_be_deferred() {
    let mut ledger = Ledger::new("main", vec![], 5);
    ledger_with("security", 1, VALID_REJECT, &mut ledger);
    let blocker = ledger.findings[0].id.clone();
    let nit = ledger.findings[1].id.clone();
    assert_eq!(
        ledger
            .dispose(&nit, None, Disposition::Rejected, Some("  "))
            .unwrap_err(),
        LedgerError::ReasonRequired(Disposition::Rejected)
    );
    assert_eq!(
        ledger
            .dispose(&blocker, None, Disposition::Deferred, Some("later"))
            .unwrap_err(),
        LedgerError::CannotDefer(blocker.clone())
    );
    ledger
        .dispose(&nit, None, Disposition::Deferred, Some("later"))
        .unwrap();
    assert_eq!(
        ledger
            .dispose(&nit, None, Disposition::Fixed, None)
            .unwrap_err(),
        LedgerError::NotOpen(nit, Disposition::Deferred)
    );
    ledger
        .dispose(&blocker, None, Disposition::Rejected, Some("by design"))
        .unwrap();
    assert_eq!(
        ledger
            .dispose("f-00000000", None, Disposition::Fixed, None)
            .unwrap_err(),
        LedgerError::NotFound("f-00000000".to_owned())
    );
}

#[test]
fn the_verdict_flips_only_when_the_open_blocker_is_settled() {
    let mut ledger = Ledger::new("main", vec![], 5);
    ledger_with("security", 1, VALID_REJECT, &mut ledger);
    let verdict = ledger.verdict();
    assert!(!verdict.approve);
    assert_eq!(verdict.blocking["security"].len(), 1);
    let blocker = ledger.findings[0].id.clone();
    ledger
        .dispose(&blocker, None, Disposition::Fixed, None)
        .unwrap();
    assert!(ledger.verdict().approve, "the open nitpick does not block");
}

#[test]
fn only_active_lenses_count_towards_the_verdict() {
    let mut ledger = Ledger::new("main", vec![], 5);
    ledger_with("security", 1, VALID_REJECT, &mut ledger);
    ledger.active_lenses = vec!["testing".to_owned()];
    assert!(ledger.verdict().approve);
}

#[test]
fn the_max_round_flag_follows_the_highest_round() {
    let mut ledger = Ledger::new("main", vec![], 2);
    ledger_with("testing", 1, "verdict: approve", &mut ledger);
    assert!(!ledger.verdict().max_rounds_reached);
    ledger_with("testing", 2, "verdict: approve", &mut ledger);
    let verdict = ledger.verdict();
    assert!(verdict.max_rounds_reached && verdict.round == 2 && verdict.approve);
}

#[test]
fn the_brief_holds_only_the_lens_own_findings() {
    let mut ledger = Ledger::new("main", vec![], 5);
    ledger_with("security", 1, VALID_REJECT, &mut ledger);
    ledger_with(
        "testing",
        1,
        "material | t.rs:3 | No test for the parser | add one\nverdict: reject",
        &mut ledger,
    );
    let nit = ledger.findings[1].id.clone();
    ledger
        .dispose(&nit, Some("security"), Disposition::Rejected, Some("style"))
        .unwrap();
    let brief = ledger.brief("testing");
    assert_eq!(brief.open.len(), 1);
    assert!(brief.settled.is_empty());
    assert!(brief.open.iter().all(|f| f.lens == "testing"));
    let security = ledger.brief("security");
    assert_eq!(security.open.len(), 1);
    assert_eq!(security.settled.len(), 1);
    assert!(
        security
            .open
            .iter()
            .chain(&security.settled)
            .all(|f| f.lens == "security")
    );
    assert!(ledger.brief("data").open.is_empty());
}

#[test]
fn a_recurring_finding_keeps_its_disposition_and_the_same_id_in_two_lenses_is_independent() {
    let mut ledger = Ledger::new("main", vec![], 5);
    ledger_with("security", 1, VALID_REJECT, &mut ledger);
    let blocker = ledger.findings[0].id.clone();
    ledger
        .dispose(&blocker, None, Disposition::Fixed, None)
        .unwrap();
    let parsed = parse_output(VALID_REJECT).unwrap();
    let found = ids(&parsed);
    let added = ledger.add("security", 2, None, parsed, found).unwrap();
    assert_eq!(added.recurred.len(), 2);
    assert!(added.added.is_empty());
    assert_eq!(ledger.findings[0].disposition, Disposition::Fixed);
    ledger_with("testing", 1, VALID_REJECT, &mut ledger);
    assert_eq!(
        ledger.findings.iter().filter(|f| f.id == blocker).count(),
        2
    );
    assert!(matches!(
        ledger.dispose(&blocker, None, Disposition::Fixed, None),
        Err(LedgerError::Ambiguous(..))
    ));
}

#[test]
fn fixed_check_settles_the_lens_own_open_finding_and_unknown_ids_change_nothing() {
    let mut ledger = Ledger::new("main", vec![], 5);
    ledger_with("security", 1, VALID_REJECT, &mut ledger);
    let id = ledger.findings[0].id.clone();
    let before = ledger.clone();
    let bad = parse_output("fixed-check: f-deadbeef\nverdict: approve").unwrap();
    assert!(matches!(
        ledger.add("security", 2, None, bad, vec![]),
        Err(LedgerError::UnknownFixedCheck(_))
    ));
    assert_eq!(ledger, before, "a refused add writes nothing");
    let good = parse_output(&format!("fixed-check: {id}\nverdict: approve")).unwrap();
    let added = ledger
        .add("security", 2, Some("abc"), good, vec![])
        .unwrap();
    assert_eq!(added.fixed, [id]);
    assert_eq!(ledger.findings[0].disposition, Disposition::Fixed);
    assert!(matches!(
        ledger.add(
            "security",
            2,
            None,
            parse_output("verdict: approve").unwrap(),
            vec![]
        ),
        Err(LedgerError::RoundExists { .. })
    ));
}

#[test]
fn a_new_lens_becomes_active_and_the_ledger_round_trips_through_json() {
    let mut ledger = Ledger::new("main", vec!["testing".to_owned()], 5);
    ledger_with("security", 1, VALID_REJECT, &mut ledger);
    assert_eq!(ledger.active_lenses, ["testing", "security"]);
    ledger.prev_round_sha = Some("abc123".to_owned());
    let json = to_json(&ledger).unwrap();
    assert!(json.contains("\"schema\": \"review-ledger/v1\""));
    assert!(json.contains("\"prev_round_sha\": \"abc123\""));
    assert!(json.contains("\"location\""));
    assert_eq!(from_str(&json).unwrap(), ledger);
    assert!(from_str(&json.replace("review-ledger/v1", "other/v9")).is_err());
}

const DELTA: &str = "\
diff --git a/a.rs b/a.rs
index 1..2 100644
--- a/a.rs
+++ b/a.rs
@@ -0,0 +1,10 @@
+1
+2
+3
+4
+5
+6
+7
+8
+9
+10
@@ -50,2 +60,1 @@
-old
-older
+newer
diff --git a/gone.rs b/gone.rs
deleted file mode 100644
--- a/gone.rs
+++ /dev/null
@@ -1,1 +0,0 @@
-x
diff --git a/old.rs b/new.rs
similarity index 100%
rename from old.rs
rename to new.rs
";

#[test]
fn a_line_is_remapped_across_the_hunks_of_the_delta() {
    let changes = parse_diff(DELTA).unwrap();
    let a = changes.iter().find(|c| c.old == "a.rs").unwrap();
    assert_eq!(a.map(42), Mapped::Moved(52), "10 inserted above");
    assert_eq!(a.map(50), Mapped::Changed, "rewritten");
    assert_eq!(
        a.map(100),
        Mapped::Moved(109),
        "10 inserted, 1 net removed above"
    );
    assert_eq!(
        changes.iter().find(|c| c.old == "gone.rs").unwrap().map(1),
        Mapped::Changed
    );
    let renamed = changes.iter().find(|c| c.old == "old.rs").unwrap();
    assert_eq!(renamed.new.as_deref(), Some("new.rs"));
}

#[test]
fn shifting_keeps_the_id_moves_the_line_and_flags_a_rewritten_one() {
    let mut ledger = Ledger::new("main", vec![], 5);
    ledger_with(
        "security",
        1,
        "blocker | a.rs:42 | one | f\nmaterial | a.rs:50 | two | f\nmaterial | old.rs:3 | three | f\nverdict: reject",
        &mut ledger,
    );
    let id = ledger.findings[0].id.clone();
    let shifted = ledger.shift(&parse_diff(DELTA).unwrap());
    assert_eq!((shifted.moved, shifted.changed), (1, 1));
    assert_eq!(ledger.findings[0].id, id);
    assert_eq!(ledger.findings[0].line, 52);
    assert_eq!(ledger.findings[1].line_status, LineStatus::Changed);
    assert_eq!(ledger.findings[2].file, "new.rs");
}

#[test]
fn context_lines_in_a_diff_are_not_changes() {
    let diff = "--- a/f.rs\n+++ b/f.rs\n@@ -1,5 +1,6 @@\n a\n b\n+inserted\n c\n d\n e\n";
    let changes = parse_diff(diff).unwrap();
    assert_eq!(changes[0].map(2), Mapped::Moved(2));
    assert_eq!(changes[0].map(3), Mapped::Moved(4));
}
