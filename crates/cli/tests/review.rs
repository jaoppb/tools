//! `tools review plan snapshot|diff`: the command line, the exit codes and the outputs.
#![cfg(feature = "review")]

use std::fs;
use std::path::{Path, PathBuf};

use tools::cli::{Invocation, UsageError, parse as parse_command_line};
use tools::review::{cli::Arguments, run_to};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/review");

fn parse(words: &[&str]) -> Result<Arguments, UsageError> {
    let command_line = ["tools", "review"]
        .into_iter()
        .chain(words.iter().copied())
        .map(str::to_owned);
    match parse_command_line(command_line)? {
        Invocation::Review(arguments) => Ok(arguments),
        #[allow(unreachable_patterns)]
        _ => unreachable!("a review command line parses to the review group"),
    }
}

/// Runs a verb; returns its exit code, its standard error text and its standard output.
fn run(words: &[&str]) -> (u8, String, String) {
    let mut out = Vec::new();
    let arguments = parse(words).expect("parses");
    let exit = match run_to(&arguments, &mut out) {
        Ok(exit) | Err(exit) => exit,
    };
    (exit.code, exit.text, String::from_utf8(out).expect("utf-8"))
}

fn fixture(name: &str) -> String {
    format!("{FIXTURES}/{name}")
}

/// A scratch directory holding `name` with `content`.
fn scratch(tag: &str, name: &str, content: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tools-review-{tag}-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("creates");
    let path = dir.join(name);
    fs::write(&path, content).expect("writes");
    path
}

fn snapshot_of(fixture_name: &str, id: &str, out: &Path) {
    let (code, text, _) = run(&[
        "plan",
        "snapshot",
        &fixture(fixture_name),
        "--id",
        id,
        "-o",
        out.to_str().expect("utf-8"),
    ]);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_snapshot_goes_to_standard_output() {
    let (code, _, out) = run(&["plan", "snapshot", &fixture("issue_162.md"), "--id", "162"]);
    assert_eq!(code, 0);
    assert!(out.contains("\"schema\": \"review-plan/v1\""));
    assert!(out.contains("\"id\": \"162\""));
}

#[test]
fn a_missing_section_exits_2_naming_it() {
    let path = scratch("missing", "5.md", "### Description\n\nx\n");
    let (code, text, _) = run(&["plan", "snapshot", path.to_str().expect("utf-8")]);
    assert_eq!(code, 2);
    assert!(text.contains("Dependencies"), "{text}");
}

#[test]
fn a_non_numeric_id_exits_2() {
    let (code, text, _) = run(&["plan", "snapshot", &fixture("issue_162.md")]);
    assert_eq!(code, 2);
    assert!(text.contains("issue id"), "{text}");
}

#[test]
fn a_prose_only_edit_exits_0_and_a_semantic_edit_exits_1() {
    let dir = scratch("diff", "keep", "")
        .parent()
        .expect("dir")
        .to_path_buf();
    let (old, same, edited) = (
        dir.join("old.json"),
        dir.join("same.json"),
        dir.join("edit.json"),
    );
    snapshot_of("issue_162.md", "162", &old);
    snapshot_of("issue_162_restyled.md", "162", &same);
    let (code, text, _) = run(&[
        "plan",
        "diff",
        old.to_str().expect("u"),
        same.to_str().expect("u"),
    ]);
    assert_eq!((code, text.as_str()), (0, "plan: no semantic change"));

    let json = fs::read_to_string(&old).expect("reads");
    fs::write(
        &edited,
        json.replace(
            "\"touched_files\": [",
            "\"touched_files\": [\n        \"docs/x.md\",",
        ),
    )
    .expect("writes");
    let (code, text, _) = run(&[
        "plan",
        "diff",
        old.to_str().expect("u"),
        edited.to_str().expect("u"),
    ]);
    assert_eq!(code, 1);
    assert!(text.contains("#162 touched_files: +docs/x.md"), "{text}");
}

#[test]
fn the_json_diff_names_its_schema_and_keeps_the_exit_code() {
    let dir = scratch("json", "keep", "")
        .parent()
        .expect("dir")
        .to_path_buf();
    let old = dir.join("old.json");
    snapshot_of("issue_162.md", "162", &old);
    let cyclic = dir.join("cyclic.json");
    fs::write(
        &cyclic,
        r##"{"schema":"review-plan/v1","issues":[
{"id":"1","scope":"","non_goals":[],"acceptance_criteria":[],"grill_decisions":[],"dependencies":["#2"],"touched_files":[]},
{"id":"2","scope":"","non_goals":[],"acceptance_criteria":[],"grill_decisions":[],"dependencies":["#1"],"touched_files":[]}]}"##,
    )
    .expect("writes");
    let (code, _, out) = run(&[
        "plan",
        "diff",
        cyclic.to_str().expect("u"),
        cyclic.to_str().expect("u"),
        "--json",
    ]);
    assert_eq!(code, 1);
    assert!(
        out.contains("review-plan-diff/v1") && out.contains("\"cycles\""),
        "{out}"
    );
}

#[test]
fn a_bad_snapshot_exits_2() {
    let path = scratch("bad", "bad.json", "{\"schema\":\"nope\",\"issues\":[]}");
    let arg = path.to_str().expect("utf-8");
    let (code, text, _) = run(&["plan", "diff", arg, arg]);
    assert_eq!(code, 2);
    assert!(text.contains("unsupported schema"), "{text}");
}

#[test]
fn a_group_without_a_verb_is_a_usage_error() {
    assert!(parse(&["plan"]).is_err());
}
