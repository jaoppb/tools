//! `tools design check|rules|migrate`: the command line, the exit codes and the reports.
#![cfg(feature = "design")]

use std::fs;
use std::path::{Path, PathBuf};

use tools::cli::{Invocation, parse as parse_command_line};
use tools::design::{cli::Arguments, run_to};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/design");

fn parse(words: &[&str]) -> Arguments {
    let command_line = ["tools", "design"]
        .into_iter()
        .chain(words.iter().copied())
        .map(str::to_owned);
    match parse_command_line(command_line) {
        Ok(Invocation::Design(arguments)) => arguments,
        _ => panic!("a design command line parses to the design group"),
    }
}

/// Runs a verb; returns its exit code, its standard error text and its standard output.
fn run(words: &[&str]) -> (u8, String, String) {
    let mut out = Vec::new();
    let exit = match run_to(&parse(words), &mut out) {
        Ok(exit) | Err(exit) => exit,
    };
    (exit.code, exit.text, String::from_utf8(out).expect("utf-8"))
}

fn config(fixture: &str) -> String {
    format!("{FIXTURES}/{fixture}/tools.toml")
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("tools-design-cli-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("mkdir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_clean_project_exits_zero() {
    let (code, text, out) = run(&["check", "--config", &config("web")]);
    assert_eq!((code, out.as_str()), (0, ""));
    assert!(text.contains("design context OK"), "{text}");
}

#[test]
fn json_goes_to_standard_output_and_an_error_exits_one() {
    let scratch = Scratch::new("json");
    let tools_toml = fs::read_to_string(config("web")).expect("read");
    let broken = tools_toml.replace(
        "rules_copies = [\"rules.json\"]",
        "rules_copies = [\"nope.json\"]",
    );
    fs::create_dir_all(scratch.path().join("src")).expect("mkdir");
    for file in ["tokens.json", "DESIGN.md", "PRODUCT.md", "src/tokens.css"] {
        fs::copy(format!("{FIXTURES}/web/{file}"), scratch.path().join(file)).expect("copy");
    }
    fs::write(scratch.path().join("tools.toml"), broken).expect("write");
    let path = scratch.path().join("tools.toml");
    let (code, _, out) = run(&[
        "check",
        "--format",
        "json",
        "--config",
        path.to_str().expect("utf-8"),
    ]);
    assert_eq!(code, 1);
    let report: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(report["errors"], 1);
    assert_eq!(report["findings"][0]["id"], "design/rules-copy-stale");
    assert_eq!(report["findings"][0]["file"], "nope.json");
    let (_, _, sarif) = run(&[
        "check",
        "--format",
        "sarif",
        "--config",
        path.to_str().expect("utf-8"),
    ]);
    let sarif: serde_json::Value = serde_json::from_str(&sarif).expect("json");
    assert_eq!(
        sarif["runs"][0]["results"][0]["ruleId"],
        "design/rules-copy-stale"
    );
}

#[test]
fn rules_prints_the_catalogue_the_fixture_keeps_checked_in() {
    let (code, _, out) = run(&["rules", "--format", "json", "--config", &config("web")]);
    assert_eq!(code, 0);
    let checked_in = fs::read_to_string(format!("{FIXTURES}/web/rules.json")).expect("read");
    assert_eq!(out, checked_in);
}

#[test]
fn a_file_without_a_design_table_cannot_run() {
    let scratch = Scratch::new("none");
    let path = scratch.path().join("tools.toml");
    fs::write(&path, "[github.repository]\nowner = \"o\"\nname = \"n\"\n").expect("write");
    let (code, text, _) = run(&["check", "--config", path.to_str().expect("utf-8")]);
    assert_eq!(code, 2);
    assert!(text.contains("no [design] table"), "{text}");
}

#[test]
fn migrate_writes_the_tokens_reports_the_config_and_refuses_to_overwrite() {
    let scratch = Scratch::new("migrate");
    let legacy = format!("{FIXTURES}/gatuno/design.legacy.json");
    let out = scratch.path().join("design/tokens.json");
    let out_flag = out.to_str().expect("utf-8");
    let (code, text, _) = run(&["migrate", &legacy, "--out", out_flag]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("dropped the flutter mapping"), "{text}");
    assert!(text.contains("[design.groups.sizes]"), "{text}");
    assert_eq!(
        fs::read_to_string(&out).expect("written"),
        fs::read_to_string(format!("{FIXTURES}/gatuno/tokens.json")).expect("golden")
    );
    let (code, text, _) = run(&["migrate", &legacy, "--out", out_flag]);
    assert_eq!(code, 2);
    assert!(text.contains("--force"), "{text}");
    assert_eq!(
        run(&["migrate", &legacy, "--out", out_flag, "--force"]).0,
        0
    );
}

#[test]
fn the_rules_verb_accepts_only_json() {
    let words = ["tools", "design", "rules", "--format", "xml"].map(str::to_owned);
    assert!(parse_command_line(words).is_err());
}

#[test]
fn generate_writes_outputs_and_exits_two_on_errors() {
    let scratch = Scratch::new("cli-generate");
    let src = format!("{FIXTURES}/generate");
    fs::create_dir_all(scratch.path().join("templates")).expect("mkdir");
    for file in [
        "tools.toml",
        "tokens.json",
        "templates/tokens.css.j2",
        "templates/Theme.kt.j2",
    ] {
        fs::copy(format!("{src}/{file}"), scratch.path().join(file)).expect("copy");
    }
    let cfg = scratch.path().join("tools.toml");
    let cfg_str = cfg.to_str().expect("utf-8");

    // --platform web writes only web output
    let (code, text, _) = run(&["generate", "--config", cfg_str, "--platform", "web"]);
    assert_eq!(code, 0, "{text}");
    assert!(scratch.path().join("out/tokens.css").is_file());
    assert!(!scratch.path().join("out/Theme.kt").exists());

    // All platforms
    let (code, text, _) = run(&["generate", "--config", cfg_str]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        fs::read(scratch.path().join("out/tokens.css")).expect("css"),
        fs::read(format!("{src}/out/tokens.css")).expect("golden css")
    );
    assert_eq!(
        fs::read(scratch.path().join("out/Theme.kt")).expect("kt"),
        fs::read(format!("{src}/out/Theme.kt")).expect("golden kt")
    );

    // Empty / unknown --platform exits 2
    assert_eq!(
        run(&["generate", "--config", cfg_str, "--platform", ""]).0,
        2
    );
    assert_eq!(
        run(&["generate", "--config", cfg_str, "--platform", "unknown"]).0,
        2
    );
}

#[test]
fn check_render_failure_prints_gathered_findings_and_exits_two() {
    let scratch = Scratch::new("cli-check-render-fail");
    let src = format!("{FIXTURES}/generate");
    fs::create_dir_all(scratch.path().join("templates")).expect("mkdir");
    let tools_toml = fs::read_to_string(format!("{src}/tools.toml"))
        .expect("read")
        .replace("require_gaps = false", "require_gaps = true");
    fs::write(scratch.path().join("tools.toml"), tools_toml).expect("write");
    fs::copy(
        format!("{src}/tokens.json"),
        scratch.path().join("tokens.json"),
    )
    .expect("copy");
    fs::copy(
        format!("{src}/templates/tokens.css.j2"),
        scratch.path().join("templates/tokens.css.j2"),
    )
    .expect("copy");
    // Break Theme.kt.j2 with an undefined variable
    fs::write(
        scratch.path().join("templates/Theme.kt.j2"),
        "{{ missing_var }}\n",
    )
    .expect("write");

    let cfg = scratch.path().join("tools.toml");
    let cfg_str = cfg.to_str().expect("utf-8");

    // Text format: findings + failed output error on stderr, exit 2
    let (code, text, out) = run(&["check", "--config", cfg_str]);
    assert_eq!(code, 2);
    assert_eq!(out, "");
    assert!(text.contains("design/gaps-empty"), "{text}");
    assert!(text.contains("out/Theme.kt"), "{text}");

    // JSON format: gathered findings on stdout, failed output error on stderr, exit 2
    let (code, text, out) = run(&["check", "--format", "json", "--config", cfg_str]);
    assert_eq!(code, 2);
    assert!(text.contains("out/Theme.kt"), "{text}");
    let report: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(report["findings"][0]["id"], "design/gaps-empty");

    // SARIF format: gathered findings on stdout, failed output error on stderr, exit 2
    let (code, text, out) = run(&["check", "--format", "sarif", "--config", cfg_str]);
    assert_eq!(code, 2);
    assert!(text.contains("out/Theme.kt"), "{text}");
    let sarif: serde_json::Value = serde_json::from_str(&out).expect("sarif");
    assert_eq!(
        sarif["runs"][0]["results"][0]["ruleId"],
        "design/gaps-empty"
    );
}
