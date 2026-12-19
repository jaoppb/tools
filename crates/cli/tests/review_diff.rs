//! `tools review diff classify`: the command line, the exit codes and the outputs.
#![cfg(feature = "review")]

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use tools::cli::{Invocation, UsageError, parse as parse_command_line};
use tools::review::{cli::Arguments, run_to};

const CONFIG: &str = "[github.repository]\nowner = \"o\"\nname = \"r\"\n";

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "tools-review-diff-cli-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("scratch directory");
        Self(dir)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }

    fn write(&self, name: &str, content: &str) {
        let target = self.0.join(name);
        std::fs::create_dir_all(target.parent().expect("parent")).expect("directories");
        std::fs::write(target, content).expect("file");
    }

    fn git(&self, arguments: &[&str]) -> String {
        let output = Command::new("git")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_COMMON_DIR")
            .arg("-C")
            .arg(&self.0)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(arguments)
            .output()
            .expect("git runs");
        assert!(output.status.success(), "git {arguments:?}");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// A repository with two commits; returns the base and the head.
    fn two_commits() -> (Self, String, String) {
        let repo = Self::new();
        repo.git(&["init", "-q", "-b", "main"]);
        repo.write("src/lib.rs", "fn private() {\n    let a = 1;\n}\n");
        let base = repo.commit("base");
        repo.write(
            "src/lib.rs",
            "fn private() {\n    let a = 1;\n}\n\npub fn shown() {}\n",
        );
        let head = repo.commit("add a public function");
        (repo, base, head)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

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

fn classify(repo: &Scratch, range: &str, extra: &[&str]) -> (u8, String, String) {
    let directory = repo.0.display().to_string();
    let mut words = vec!["diff", "classify", range, "-C", &directory];
    words.extend_from_slice(extra);
    run(&words)
}

#[test]
fn the_command_line_takes_a_range_and_the_round_flags() {
    let Arguments::Diff(arguments) = parse(&[
        "diff", "classify", "a..b", "--prev", "c0ffee", "--ledger", "l.json", "--json", "-C", "r",
    ])
    .expect("parses") else {
        panic!("a diff command")
    };
    assert_eq!(
        arguments,
        tools::review::diff::cli::Arguments::Classify {
            range: "a..b".to_owned(),
            prev: Some("c0ffee".to_owned()),
            ledger: Some("l.json".into()),
            json: true,
            directory: Some("r".into()),
            config: None,
        }
    );
    assert!(parse(&["diff"]).is_err(), "a verb is required");
    assert!(parse(&["diff", "classify"]).is_err(), "a range is required");
}

#[test]
fn a_public_signature_is_reported_as_not_trivial_with_its_rule_and_exits_zero() {
    let (repo, base, head) = Scratch::two_commits();
    let (code, text, _) = classify(&repo, &format!("{base}..{head}"), &[]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("trivial: no [trivial.hard-lens]"), "{text}");
    assert!(
        text.contains("security (hard) [lens.security.when]"),
        "{text}"
    );
    assert!(
        text.contains("code-quality [baseline.code-quality.when]"),
        "{text}"
    );
}

#[test]
fn json_is_review_diff_v1_with_a_rule_on_every_decision() {
    let (repo, base, head) = Scratch::two_commits();
    let (code, _, out) = classify(&repo, &format!("{base}..{head}"), &["--json"]);
    assert_eq!(code, 0);
    let value: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(value["schema"], "review-diff/v1");
    assert_eq!(value["round"], 1);
    assert_eq!(value["trivial"]["value"], false);
    for key in [
        "baselines",
        "active_lenses",
        "invalidated_lenses",
        "newly_activated_lenses",
    ] {
        assert!(value[key].is_array(), "{key}");
    }
    assert_eq!(value["baseline_rerun"]["value"], false);
    for decision in value["baselines"]
        .as_array()
        .expect("array")
        .iter()
        .chain(value["active_lenses"].as_array().expect("array"))
    {
        assert!(!decision["rule"].as_str().expect("rule").is_empty());
    }
    assert_eq!(value["diff"]["files"][0]["path"], "src/lib.rs");
    assert!(value["delta"].is_null());
}

#[test]
fn a_ledger_supplies_the_previous_round() {
    let (repo, base, head) = Scratch::two_commits();
    repo.write("tests/it.rs", "fn check() {\n}\n");
    let tip = repo.commit("a test");
    let ledger = format!(
        r#"{{"schema":"review-ledger/v1","base":"{base}","prev_round_sha":"{head}","active_lenses":["security"],"rounds":[]}}"#
    );
    repo.write("ledger.json", &ledger);
    let path = repo.path("ledger.json");
    let (code, _, out) = classify(
        &repo,
        &format!("{base}..{tip}"),
        &["--ledger", &path, "--json"],
    );
    assert_eq!(code, 0);
    let value: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(value["round"], 2);
    assert_eq!(value["range"]["prev"], head.as_str());
    assert_eq!(value["delta"]["files"][0]["path"], "tests/it.rs");
    assert_eq!(value["baseline_rerun"]["value"], false);
    // `--prev` wins over the ledger: from the base, the whole change is the delta.
    let (_, _, out) = classify(
        &repo,
        &format!("{base}..{tip}"),
        &["--ledger", &path, "--prev", &base, "--json"],
    );
    let value: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(value["range"]["prev"], base.as_str());
    assert_eq!(value["baseline_rerun"]["value"], true);
}

#[test]
fn bad_input_exits_two() {
    let (repo, base, head) = Scratch::two_commits();
    let range = format!("{base}..{head}");
    let (code, text, _) = classify(&repo, "main", &[]);
    assert_eq!((code, text.contains("is not a range")), (2, true), "{text}");
    let (code, text, _) = classify(&repo, "nope..main", &[]);
    assert_eq!(code, 2, "{text}");
    let missing = repo.path("missing.json");
    let (code, text, _) = classify(&repo, &range, &["--ledger", &missing]);
    assert_eq!(code, 2, "{text}");
    repo.write("bad.json", "[1]");
    let bad = repo.path("bad.json");
    let (code, text, _) = classify(&repo, &range, &["--ledger", &bad]);
    assert_eq!(code, 2, "{text}");
    let outside = Scratch::new();
    let (code, _, _) = classify(&outside, "a..b", &[]);
    assert_eq!(code, 2);
}

#[test]
fn review_overrides_in_the_config_change_the_lenses() {
    let (repo, base, head) = Scratch::two_commits();
    let config = format!(
        "{CONFIG}\n[review.lenses.security]\nhard = false\nwhen = 'false'\n\n[review.lenses.shouting]\nwhen = 'diff.signals.pub_signature > 0'\n"
    );
    repo.write("tools.toml", &config);
    let path = repo.path("tools.toml");
    let (code, text, _) = classify(&repo, &format!("{base}..{head}"), &["--config", &path]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("security"), "{text}");
    assert!(text.contains("shouting [lens.shouting.when]"), "{text}");
    assert!(text.contains("trivial: no [trivial.signal]"), "{text}");
}

#[test]
fn an_invalid_review_rule_or_block_exits_two() {
    let (repo, base, head) = Scratch::two_commits();
    let range = format!("{base}..{head}");
    for block in [
        "[review.lenses.testing]\nwhen = 'diff.files.exists('\n",
        "[review.lenses.fresh]\nhard = true\n",
        "[review.baselines.code-quality]\nhard = true\n",
        "[review.lenses.testing]\nwhen = 'true'\nunknown_key = 1\n",
        "[review]\nlenses_typo = 1\n",
    ] {
        repo.write("tools.toml", &format!("{CONFIG}\n{block}"));
        let path = repo.path("tools.toml");
        let (code, text, _) = classify(&repo, &range, &["--config", &path]);
        assert_eq!(code, 2, "{block}: {text}");
    }
}

#[test]
fn a_custom_kind_from_the_config_names_files() {
    let (repo, base, head) = Scratch::two_commits();
    repo.write(
        "tools.toml",
        &format!("{CONFIG}\n[review.kinds]\ngenerated = [\"src/**\"]\n"),
    );
    let path = repo.path("tools.toml");
    let (_, _, out) = classify(
        &repo,
        &format!("{base}..{head}"),
        &["--config", &path, "--json"],
    );
    let value: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(value["diff"]["files"][0]["kind"], "generated");
}

#[test]
fn the_product_lenses_are_listed_as_prose_judged_in_both_outputs() {
    let (repo, base, head) = Scratch::two_commits();
    let range = format!("{base}..{head}");
    let (code, text, _) = classify(&repo, &range, &[]);
    assert_eq!(code, 0);
    assert!(text.contains("prose-judged lenses"), "{text}");
    assert!(text.contains("product-owner"), "{text}");
    let (_, _, out) = classify(&repo, &range, &["--json"]);
    let value: serde_json::Value = serde_json::from_str(&out).expect("json");
    assert_eq!(value["schema"], "review-diff/v1");
    let prose = value["prose_lenses"].as_array().expect("array");
    let names: Vec<&str> = prose
        .iter()
        .map(|lens| lens["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, ["product-owner", "product-manager"]);
    assert!(
        prose
            .iter()
            .all(|lens| !lens["reason"].as_str().expect("reason").is_empty())
    );
    assert!(value["diff"]["signals"]["log_call"].is_number());
}

#[test]
fn a_config_rule_for_a_product_lens_removes_it_from_the_prose_list() {
    let (repo, base, head) = Scratch::two_commits();
    let config = format!(
        "{CONFIG}\n[review.lenses.product-owner]\nwhen = 'diff.signals.pub_signature > 0'\n"
    );
    repo.write("tools.toml", &config);
    let path = repo.path("tools.toml");
    let (code, text, _) = classify(&repo, &format!("{base}..{head}"), &["--config", &path]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("product-owner [lens.product-owner.when]"),
        "{text}"
    );
    assert!(text.contains("product-manager"), "{text}");
    assert!(!text.contains("product-owner: needs"), "{text}");
}
