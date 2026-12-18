//! `tools review findings parse` and `tools review ledger`: the command line, exit codes and
//! outputs, end to end through the ledger file.
#![cfg(feature = "review")]

use std::fs;
use std::path::PathBuf;

use tools::cli::{Invocation, parse as parse_command_line};
use tools::review::run_to;

/// Runs a verb; returns its exit code, standard error text and standard output.
fn run(words: &[&str]) -> (u8, String, String) {
    let command_line = ["tools", "review"]
        .into_iter()
        .chain(words.iter().copied())
        .map(str::to_owned);
    let Ok(Invocation::Review(arguments)) = parse_command_line(command_line) else {
        panic!("{words:?} does not parse to a review command");
    };
    let mut out = Vec::new();
    let exit = match run_to(&arguments, &mut out) {
        Ok(exit) | Err(exit) => exit,
    };
    (exit.code, exit.text, String::from_utf8(out).expect("utf-8"))
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("tools-review-ledger-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("scratch directory");
        Self(dir)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }

    fn write(&self, name: &str, text: &str) -> String {
        fs::write(self.0.join(name), text).expect("write");
        self.path(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const REJECT: &str = "blocker | src/a.rs:42 | Unbounded query | bind it\nnitpick | src/a.rs:7 | Name | rename\nverdict: reject\n";

#[test]
fn findings_parse_exits_by_verdict_and_prints_review_finding_v1() {
    let dir = Scratch::new("parse");
    let input = dir.write("out.txt", REJECT);
    let (code, _, out) = run(&[
        "findings", "parse", "--lens", "security", "-i", &input, "--json",
    ]);
    assert_eq!(code, 1);
    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(json["verdict"], "reject");
    assert_eq!(json["findings"][0]["severity"], "blocker");
    assert_eq!(json["findings"][0]["location"]["line"], 42);
    assert_eq!(json["findings"][0]["lens"], "security");
    assert!(
        json["findings"][0]["id"]
            .as_str()
            .unwrap()
            .starts_with("f-")
    );

    let ok = dir.write("ok.txt", "verdict: approve\n");
    assert_eq!(run(&["findings", "parse", "--lens", "x", "-i", &ok]).0, 0);
}

#[test]
fn findings_parse_lists_every_error_and_prints_no_findings() {
    let dir = Scratch::new("bad");
    let input = dir.write("bad.txt", "nope\nblocker | a.rs:x | i | f\n");
    let (code, text, out) = run(&["findings", "parse", "--lens", "s", "-i", &input, "--json"]);
    assert_eq!(code, 2);
    assert!(
        text.contains("line 1") && text.contains("line 2") && text.contains("missing `verdict"),
        "{text}"
    );
    assert!(out.is_empty());
}

#[test]
fn the_ledger_flow_runs_from_init_to_an_approving_verdict() {
    let dir = Scratch::new("flow");
    let ledger = dir.path("ledger.json");
    assert_eq!(
        run(&[
            "ledger",
            "init",
            "--ledger",
            &ledger,
            "--base",
            "main",
            "--lenses",
            "security,testing"
        ])
        .0,
        0
    );
    assert_eq!(
        run(&["ledger", "init", "--ledger", &ledger, "--base", "main"]).0,
        2,
        "no overwrite"
    );
    assert_eq!(
        run(&[
            "ledger", "init", "--ledger", &ledger, "--base", "dev", "--force"
        ])
        .0,
        0
    );

    let round = dir.write("security.txt", REJECT);
    let (code, text, _) = run(&[
        "ledger", "add", "--ledger", &ledger, "--lens", "security", "--round", "1", "-i", &round,
    ]);
    assert_eq!(
        (code, text.as_str()),
        (0, "security round 1: 2 added, 0 recurred, 0 fixed")
    );
    let (code, _, out) = run(&["ledger", "verdict", "--ledger", &ledger, "--json"]);
    assert_eq!(code, 1);
    let verdict: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(verdict["verdict"], "reject");
    let id = verdict["blocking"]["security"][0]
        .as_str()
        .unwrap()
        .to_owned();

    assert_eq!(
        run(&[
            "ledger", "dispose", "--ledger", &ledger, &id, "deferred", "--reason", "later"
        ])
        .0,
        2,
        "blocker cannot be deferred"
    );
    assert_eq!(
        run(&["ledger", "dispose", "--ledger", &ledger, &id, "rejected"]).0,
        2,
        "reason required"
    );
    assert_eq!(
        run(&["ledger", "dispose", "--ledger", &ledger, &id, "fixed"]).0,
        0
    );
    assert_eq!(run(&["ledger", "verdict", "--ledger", &ledger]).0, 0);
    let (code, text, _) = run(&["ledger", "verdict", "--ledger", &ledger]);
    assert_eq!((code, text.as_str()), (0, "approve, round 1"));
}

#[test]
fn an_invalid_add_writes_nothing() {
    let dir = Scratch::new("atomic");
    let ledger = dir.path("l.json");
    run(&["ledger", "init", "--ledger", &ledger, "--base", "main"]);
    let before = fs::read_to_string(&ledger).unwrap();
    let bad = dir.write("bad.txt", "blocker | a.rs:1 | i | f\nverdict: approve\n");
    let (code, text, _) = run(&[
        "ledger", "add", "--ledger", &ledger, "--lens", "s", "--round", "1", "-i", &bad,
    ]);
    assert_eq!(code, 2);
    assert!(text.contains("nothing recorded"), "{text}");
    assert_eq!(fs::read_to_string(&ledger).unwrap(), before);
}

#[test]
fn the_brief_of_a_lens_never_shows_another_lens() {
    let dir = Scratch::new("brief");
    let ledger = dir.path("l.json");
    run(&["ledger", "init", "--ledger", &ledger, "--base", "main"]);
    let security = dir.write("s.txt", REJECT);
    let testing = dir.write(
        "t.txt",
        "material | t.rs:3 | Missing test | add\nverdict: reject\n",
    );
    run(&[
        "ledger", "add", "--ledger", &ledger, "--lens", "security", "--round", "1", "-i", &security,
    ]);
    run(&[
        "ledger", "add", "--ledger", &ledger, "--lens", "testing", "--round", "1", "-i", &testing,
    ]);
    let (code, _, out) = run(&[
        "ledger", "brief", "--ledger", &ledger, "--lens", "testing", "--json",
    ]);
    assert_eq!(code, 0);
    let brief: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(brief["open"].as_array().unwrap().len(), 1);
    assert!(brief["open"][0]["lens"] == "testing");
    assert!(!out.contains("Unbounded query") && !out.contains("src/a.rs"));
    assert_eq!(brief["prior_ids"].as_array().unwrap().len(), 1);
    let (_, text, _) = run(&["ledger", "brief", "--ledger", &ledger, "--lens", "security"]);
    assert!(
        text.contains("Unbounded query") && !text.contains("Missing test"),
        "{text}"
    );
}

#[test]
fn shift_moves_lines_and_sets_the_fields_the_classifier_reads() {
    let dir = Scratch::new("shift");
    let ledger = dir.path("l.json");
    run(&["ledger", "init", "--ledger", &ledger, "--base", "main"]);
    let round = dir.write("s.txt", REJECT);
    run(&[
        "ledger", "add", "--ledger", &ledger, "--lens", "security", "--round", "1", "-i", &round,
    ]);
    let diff = dir.write("d.diff", "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -0,0 +1,10 @@\n+1\n+2\n+3\n+4\n+5\n+6\n+7\n+8\n+9\n+10\n");
    let (code, _, out) = run(&[
        "ledger",
        "shift",
        "--ledger",
        &ledger,
        "--diff",
        &diff,
        "--sha",
        "abc123",
        "--lenses",
        "security,data",
        "--json",
    ]);
    assert_eq!(code, 0);
    let shifted: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(shifted["moved"], 2);
    let file: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&ledger).unwrap()).unwrap();
    assert_eq!(file["schema"], "review-ledger/v1");
    assert_eq!(file["prev_round_sha"], "abc123");
    assert_eq!(
        file["active_lenses"],
        serde_json::json!(["security", "data"])
    );
    assert_eq!(file["findings"][0]["location"]["line"], 52);
    assert!(
        tools_core::adapters::review::diff::read_ledger(&fs::read_to_string(&ledger).unwrap())
            .is_ok()
    );
}

#[test]
fn a_missing_or_foreign_ledger_exits_2() {
    let dir = Scratch::new("missing");
    assert_eq!(
        run(&["ledger", "verdict", "--ledger", &dir.path("none.json")]).0,
        2
    );
    let foreign = dir.write("f.json", "{\"schema\":\"x/v1\"}");
    assert_eq!(run(&["ledger", "verdict", "--ledger", &foreign]).0, 2);
}
