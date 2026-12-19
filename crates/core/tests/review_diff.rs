//! The diff pillar of `tools review`: kinds, signals, rules and the replay of a commit corpus.
#![cfg(feature = "review")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

use tools_core::adapters::review::diff::{DiffError, Request, classify, facts, read_ledger};
use tools_core::domain::review::diff::{
    Decision, Kinds, Overrides, Report, RuleOverride, Rules, Signals, UNKNOWN_KIND_RULE, scan_line,
};

/// A scratch git repository that removes itself.
struct Repo(PathBuf);

impl Repo {
    fn new() -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "tools-review-diff-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("scratch directory");
        let repo = Self(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        repo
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
        assert!(
            output.status.success(),
            "git {arguments:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    fn write(&self, path: &str, content: &str) {
        let target = self.0.join(path);
        std::fs::create_dir_all(target.parent().expect("parent")).expect("directories");
        std::fs::write(target, content).expect("file");
    }

    /// Commits everything and returns the new commit.
    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn classify(&self, range: &str, prev: Option<&str>) -> Report {
        self.classify_with(range, prev, &Overrides::default())
            .expect("classifies")
    }

    fn classify_with(
        &self,
        range: &str,
        prev: Option<&str>,
        overrides: &Overrides,
    ) -> Result<Report, DiffError> {
        let rules = Rules::builtin().with(overrides).expect("rules");
        let kinds = Kinds::new(overrides.kinds.clone());
        classify(&Request {
            directory: &self.0,
            range,
            prev,
            prev_lenses: None,
            rules: &rules,
            kinds: &kinds,
        })
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn names(items: &[Decision]) -> Vec<&str> {
    items.iter().map(|item| item.name.as_str()).collect()
}

fn lens_names(report: &Report) -> Vec<&str> {
    report
        .active_lenses
        .iter()
        .map(|lens| lens.decision.name.as_str())
        .collect()
}

/// A repository with a base commit holding one source file, a manifest and a document.
fn base() -> (Repo, String) {
    let repo = Repo::new();
    repo.write("src/lib.rs", "fn private() {\n    let a = 1;\n}\n");
    repo.write("docs/guide.md", "# Guide\n\ntext\n");
    repo.write("tools.toml", "[github]\nname = \"x\"\n");
    let sha = repo.commit("base");
    (repo, sha)
}

#[test]
fn a_small_delta_that_adds_a_public_signature_is_not_trivial() {
    let (repo, base) = base();
    repo.write(
        "src/lib.rs",
        "fn private() {}\n\npub fn len(&self) -> usize {\n    self.0.len()\n}\n\npub fn is_empty(&self) -> bool {\n    self.0.is_empty()\n}\n",
    );
    let head = repo.commit("add len and is_empty");
    let report = repo.classify(&format!("{base}..{head}"), None);
    assert!(report.diff.added() < 30, "the delta is small");
    assert!(!report.trivial.value);
    assert_eq!(report.trivial.rule, "trivial.hard-lens");
    assert!(report.diff.signals().pub_signature_added >= 2);
    assert!(names(&report.baselines).contains(&"code-quality"));
}

#[test]
fn a_small_delta_that_adds_a_config_key_is_not_trivial() {
    let (repo, base) = base();
    repo.write("tools.toml", "[github]\nname = \"x\"\n\n[review]\n");
    let head = repo.commit("add a table");
    let report = repo.classify(&format!("{base}..{head}"), None);
    assert!(!report.trivial.value);
    assert_eq!(report.trivial.rule, "trivial.signal");
    assert!(report.trivial.reason.contains("config_key=1"));
}

#[test]
fn a_small_edit_with_no_signal_is_trivial() {
    let (repo, base) = base();
    repo.write("src/lib.rs", "fn private() {\n    let a = 2;\n}\n");
    let head = repo.commit("tweak a body");
    let report = repo.classify(&format!("{base}..{head}"), None);
    assert!(report.trivial.value, "{}", report.trivial.reason);
    assert_eq!(report.trivial.rule, "trivial.no-blocking-signal");
}

#[test]
fn a_commit_with_many_signatures_counts_each_kind() {
    let (repo, base) = base();
    let mut body = String::from("fn private() {\n    let a = 1;\n}\n");
    for index in 0..4 {
        body.push_str(&format!("pub fn shown{index}() {{}}\n"));
    }
    for index in 0..4 {
        body.push_str(&format!("fn hidden{index}() {{}}\n"));
    }
    repo.write("src/lib.rs", &body);
    let head = repo.commit("signatures");
    let signals = repo
        .classify(&format!("{base}..{head}"), None)
        .diff
        .signals();
    assert_eq!(signals.pub_signature_added, 4);
    assert_eq!(signals.fn_signature_added, 8);
}

#[test]
fn every_decision_names_its_rule() {
    let (repo, base) = base();
    repo.write("src/lib.rs", "pub fn shown() {}\n");
    repo.write("docs/guide.md", "# Guide\n\n## New\n");
    repo.write(".github/workflows/ci.yml", "name: ci\n");
    let mid = repo.commit("first round");
    repo.write("scripts/run.sh", "echo\n");
    repo.write("Cargo.toml", "[package]\nname = \"x\"\n");
    let head = repo.commit("second round");
    let report = repo.classify(&format!("{base}..{head}"), Some(&mid));
    let decisions: Vec<&Decision> = report
        .baselines
        .iter()
        .chain(report.active_lenses.iter().map(|lens| &lens.decision))
        .chain(&report.invalidated_lenses)
        .chain(&report.newly_activated_lenses)
        .chain(&report.baseline_rerun.baselines)
        .collect();
    assert!(decisions.len() >= 6, "{decisions:?}");
    for decision in decisions {
        assert!(!decision.rule.is_empty(), "{decision:?}");
        assert!(!decision.expr.is_empty(), "{decision:?}");
    }
    assert!(!report.trivial.rule.is_empty());
    assert!(!report.trivial.reason.is_empty());
}

#[test]
fn a_test_only_or_docs_only_delta_does_not_rerun_the_code_baseline() {
    let (repo, base) = base();
    repo.write("src/lib.rs", "fn private() {\n    let a = 2;\n}\n");
    let mid = repo.commit("round one");
    repo.write("crates/a/tests/it.rs", "fn check() {}\n");
    repo.write("docs/guide.md", "# Guide\n\nmore text\n");
    let head = repo.commit("tests and prose");
    let report = repo.classify(&format!("{base}..{head}"), Some(&mid));
    assert!(!names(&report.baseline_rerun.baselines).contains(&"code-quality"));
    assert!(
        !report.baseline_rerun.value || names(&report.baseline_rerun.baselines) == ["docs-quality"]
    );
}

#[test]
fn a_script_delta_reruns_the_code_baseline() {
    let (repo, base) = base();
    repo.write("scripts/run.sh", "echo one\n");
    let mid = repo.commit("round one");
    repo.write("scripts/run.sh", "echo two\n");
    let head = repo.commit("round two");
    let report = repo.classify(&format!("{base}..{head}"), Some(&mid));
    assert!(report.baseline_rerun.value);
    assert_eq!(names(&report.baseline_rerun.baselines), ["code-quality"]);
    assert_eq!(
        report.baseline_rerun.baselines[0].rule,
        "baseline.code-quality.invalidated_by"
    );
}

#[test]
fn a_file_of_unknown_kind_reruns_everything_by_an_explicit_rule() {
    let (repo, base) = base();
    repo.write("src/lib.rs", "fn private() {\n    let a = 2;\n}\n");
    let mid = repo.commit("round one");
    repo.write("assets/logo.bin", "\u{1}\u{2}");
    let head = repo.commit("round two");
    let report = repo.classify(&format!("{base}..{head}"), Some(&mid));
    assert_eq!(
        report
            .diff
            .files
            .iter()
            .filter(|f| f.kind == "unknown")
            .count(),
        1
    );
    assert!(report.baseline_rerun.value);
    assert!(
        report
            .baseline_rerun
            .baselines
            .iter()
            .all(|decision| decision.rule == UNKNOWN_KIND_RULE)
    );
    assert!(!report.invalidated_lenses.is_empty());
    assert!(
        report
            .invalidated_lenses
            .iter()
            .all(|decision| decision.rule == UNKNOWN_KIND_RULE)
    );
    assert!(!report.trivial.value);
    assert_eq!(report.trivial.rule, "trivial.file-change");
}

#[test]
fn the_delta_names_invalidated_and_newly_activated_lenses() {
    let (repo, base) = base();
    repo.write("Cargo.toml", "[package]\nname = \"x\"\n");
    let mid = repo.commit("round one");
    repo.write(".github/workflows/ci.yml", "name: ci\n");
    let head = repo.commit("round two");
    let report = repo.classify(&format!("{base}..{head}"), Some(&mid));
    assert_eq!(report.round(), 2);
    assert!(names(&report.invalidated_lenses).contains(&"security"));
    assert_eq!(
        report.invalidated_lenses[0].rule,
        "lens.security.invalidated_by"
    );
    assert_eq!(names(&report.newly_activated_lenses), ["devops"]);
    assert_eq!(report.newly_activated_lenses[0].rule, "lens.devops.when");
    assert!(!report.trivial.value);
    assert_eq!(report.trivial.rule, "trivial.hard-lens");
}

#[test]
fn a_ledger_that_lists_the_lenses_replaces_recomputing_them() {
    let (repo, base) = base();
    repo.write("src/lib.rs", "fn private() {\n    let a = 2;\n}\n");
    let mid = repo.commit("round one");
    repo.write("crates/a/tests/it.rs", "fn check() {}\n");
    let head = repo.commit("round two");
    let rules = Rules::builtin();
    let run = |lenses: Vec<String>| {
        classify(&Request {
            directory: &repo.0,
            range: &format!("{base}..{head}"),
            prev: Some(&mid),
            prev_lenses: Some(&lenses),
            rules: &rules,
            kinds: &Kinds::default(),
        })
        .expect("classifies")
    };
    let report = run(vec!["testing".to_owned()]);
    assert_eq!(names(&report.invalidated_lenses), ["testing"]);
    assert!(report.newly_activated_lenses.is_empty());
    let report = run(Vec::new());
    assert!(names(&report.newly_activated_lenses).contains(&"testing"));
}

#[test]
fn renames_removals_and_binaries_are_files_with_a_status() {
    let (repo, base) = base();
    repo.git(&["mv", "docs/guide.md", "docs/manual.md"]);
    repo.write("image.png", "\u{0}\u{1}\u{2}");
    std::fs::remove_file(repo.0.join("src/lib.rs")).expect("remove");
    let head = repo.commit("shuffle");
    let facts = facts(&repo.0, &format!("{base}..{head}"), &Kinds::default()).expect("facts");
    let by = |path: &str| facts.files.iter().find(|f| f.path == path).expect(path);
    assert_eq!(by("docs/manual.md").status.as_str(), "renamed");
    assert_eq!(
        by("docs/manual.md").old_path.as_deref(),
        Some("docs/guide.md")
    );
    assert_eq!(by("src/lib.rs").status.as_str(), "removed");
    assert_eq!(by("src/lib.rs").removed, 3);
    assert_eq!(by("image.png").kind, "unknown");
    assert_eq!(by("image.png").status.as_str(), "added");
}

#[test]
fn a_bad_range_or_a_missing_revision_is_an_error() {
    let (repo, _) = base();
    assert!(matches!(
        repo.classify_with("main", None, &Overrides::default()),
        Err(DiffError::Range(_))
    ));
    assert!(matches!(
        repo.classify_with("nope..main", None, &Overrides::default()),
        Err(DiffError::Git(_))
    ));
    assert!(matches!(
        repo.classify_with("--output=x..main", None, &Overrides::default()),
        Err(DiffError::Range(_))
    ));
}

fn rule(when: Option<&str>, invalidated_by: Option<&str>, hard: Option<bool>) -> RuleOverride {
    RuleOverride {
        when: when.map(str::to_owned),
        invalidated_by: invalidated_by.map(str::to_owned),
        hard,
    }
}

#[test]
fn overrides_replace_and_add_rules_and_kinds() {
    let (repo, base) = base();
    repo.write("src/gen.rs", "fn generated() {}\n");
    let head = repo.commit("generated code");
    let overrides = Overrides {
        lenses: vec![
            ("testing".to_owned(), rule(Some("false"), None, None)),
            (
                "generated".to_owned(),
                rule(
                    Some(r#"diff.files.exists(f, f.kind == "generated")"#),
                    None,
                    Some(true),
                ),
            ),
        ],
        baselines: Vec::new(),
        kinds: vec![("generated".to_owned(), vec!["src/gen.rs".to_owned()])],
    };
    let report = repo
        .classify_with(&format!("{base}..{head}"), None, &overrides)
        .expect("classifies");
    assert!(!lens_names(&report).contains(&"testing"));
    assert_eq!(lens_names(&report), ["generated"]);
    assert!(report.active_lenses[0].hard);
    assert_eq!(report.diff.files[0].kind, "generated");
}

#[test]
fn rules_that_do_not_compile_or_read_unknown_names_are_errors() {
    let (repo, base) = base();
    repo.write("src/lib.rs", "fn private() {\n    let a = 2;\n}\n");
    let head = repo.commit("edit");
    let range = format!("{base}..{head}");
    for when in [
        "diff.files.exists(",
        "issue.fields.x == 1",
        "diff.files",
        "shout(1)",
    ] {
        let overrides = Overrides {
            lenses: vec![("testing".to_owned(), rule(Some(when), None, None))],
            ..Overrides::default()
        };
        let error = repo
            .classify_with(&range, None, &overrides)
            .expect_err(when);
        assert!(matches!(error, DiffError::Rule(_)), "{when}: {error}");
    }
}

#[test]
fn a_rule_that_is_not_boolean_is_an_error_when_evaluated() {
    let (repo, base) = base();
    repo.write("src/lib.rs", "fn private() {\n    let a = 2;\n}\n");
    let head = repo.commit("edit");
    let overrides = Overrides {
        lenses: vec![(
            "testing".to_owned(),
            rule(Some("diff.lines.total"), None, None),
        )],
        ..Overrides::default()
    };
    let error = repo
        .classify_with(&format!("{base}..{head}"), None, &overrides)
        .expect_err("not a boolean");
    assert!(error.to_string().contains("lens.testing.when"), "{error}");
}

#[test]
fn a_new_rule_needs_a_when_and_a_baseline_is_not_hard() {
    let missing = Overrides {
        lenses: vec![("brand-new".to_owned(), rule(None, None, None))],
        ..Overrides::default()
    };
    assert!(Rules::builtin().with(&missing).is_err());
    let hard = Overrides {
        baselines: vec![("code-quality".to_owned(), rule(None, None, Some(true)))],
        ..Overrides::default()
    };
    assert!(Rules::builtin().with(&hard).is_err());
    let added = Overrides {
        lenses: vec![("brand-new".to_owned(), rule(Some("true"), None, None))],
        ..Overrides::default()
    };
    let rules = Rules::builtin().with(&added).expect("adds");
    assert_eq!(
        rules.lenses.last().expect("lens").invalidated_by,
        "delta.files.size() > 0"
    );
}

#[test]
fn kinds_follow_the_first_matching_glob() {
    let kinds = Kinds::default();
    for (path, kind) in [
        (".github/workflows/ci.yml", "workflow"),
        ("Cargo.lock", "manifest"),
        ("crates/core/Cargo.toml", "manifest"),
        ("crates/core/tests/review.rs", "test"),
        ("src/app.test.ts", "test"),
        ("scripts/release.sh", "script"),
        ("justfile", "script"),
        ("docs/spikes/x.md", "docs"),
        ("README.md", "docs"),
        ("tools.toml", "config"),
        (".github/ISSUE_TEMPLATE/feature.yml", "config"),
        ("crates/core/src/lib.rs", "code"),
        ("assets/logo.png", "unknown"),
    ] {
        assert_eq!(kinds.classify(path), kind, "{path}");
    }
    let custom = Kinds::new(vec![(
        "generated".to_owned(),
        vec!["**/*.gen.rs".to_owned()],
    )]);
    assert_eq!(custom.classify("a/b/x.gen.rs"), "generated");
    assert_eq!(custom.classify("a/b/x.rs"), "code");
}

fn scan(path: &str, added: bool, line: &str) -> Signals {
    let mut signals = Signals::default();
    scan_line(&mut signals, path, added, line);
    signals
}

#[test]
fn signals_read_structural_lines() {
    assert_eq!(
        scan("a.rs", true, "pub fn len(&self) -> usize {").pub_signature_added,
        1
    );
    assert_eq!(
        scan("a.rs", true, "pub fn len(&self) -> usize {").fn_signature_added,
        1
    );
    assert_eq!(
        scan("a.rs", false, "    pub struct Thing {").pub_signature_removed,
        1
    );
    assert_eq!(
        scan("a.rs", true, "pub(crate) fn inner() {}").pub_signature(),
        0
    );
    assert_eq!(
        scan("a.rs", true, "pub(crate) fn inner() {}").fn_signature(),
        1
    );
    assert_eq!(
        scan("a.rs", true, "pub async unsafe fn go() {}").fn_signature(),
        1
    );
    assert_eq!(
        scan("a.rs", true, "    // pub fn commented() {}").fn_signature(),
        0
    );
    assert_eq!(scan("a.rs", true, "let function = 1;").fn_signature(), 0);
    assert_eq!(scan("a.md", true, "## Heading").md_heading_added, 1);
    assert_eq!(scan("a.md", true, "#tag").md_heading(), 0);
    assert_eq!(scan("a.toml", true, "[github.labels]").config_key(), 1);
    assert_eq!(scan("a.toml", false, "key = \"v\"").config_key_removed, 1);
    assert_eq!(scan("a.toml", true, "  indented = 1").config_key(), 0);
    assert_eq!(scan("a.yml", true, "name: ci").config_key(), 1);
    assert_eq!(scan("a.yml", true, "  - run: x").config_key(), 0);
    assert_eq!(scan("a.json", true, "  \"name\": \"x\",").config_key(), 1);
    assert_eq!(scan("a.json", true, "    \"deep\": 1").config_key(), 0);
    assert_eq!(scan("Cargo.lock", true, "name = \"serde\"").config_key(), 0);
    assert_eq!(scan("a.py", true, "def f(): pass").pub_signature(), 0);
}

#[test]
fn a_ledger_is_read_for_two_fields_only() {
    let ledger = read_ledger(
        r#"{"schema":"review-ledger/v1","base":"main","prev_round_sha":"abc123",
            "active_lenses":["security",{"name":"testing"}],"rounds":[],"findings":[]}"#,
    )
    .expect("reads");
    assert_eq!(ledger.prev_round_sha.as_deref(), Some("abc123"));
    assert_eq!(
        ledger.active_lenses,
        Some(vec!["security".to_owned(), "testing".to_owned()])
    );
    let first_round = read_ledger(r#"{"prev_round_sha":null}"#).expect("reads");
    assert_eq!(first_round.prev_round_sha, None);
    assert_eq!(first_round.active_lenses, None);
    for bad in [
        "[]",
        "nope",
        r#"{"prev_round_sha":3}"#,
        r#"{"active_lenses":"x"}"#,
        r#"{"active_lenses":[1]}"#,
    ] {
        assert!(
            matches!(read_ledger(bad), Err(DiffError::Ledger(_))),
            "{bad}"
        );
    }
}

/// Replays real commits of this repository when its history has them (a shallow clone skips).
#[test]
fn real_small_commits_with_a_public_signature_are_not_trivial() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let has = |sha: &str| {
        Command::new("git")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_COMMON_DIR")
            .arg("-C")
            .arg(&root)
            .args(["cat-file", "-e", &format!("{sha}^{{commit}}")])
            .status()
            .is_ok_and(|status| status.success())
    };
    for sha in ["8e0b777", "8e27161"] {
        if !has(sha) || !has(&format!("{sha}~1")) {
            continue;
        }
        let rules = Rules::builtin();
        let report = classify(&Request {
            directory: &root,
            range: &format!("{sha}~1..{sha}"),
            prev: None,
            prev_lenses: None,
            rules: &rules,
            kinds: &Kinds::default(),
        })
        .expect("classifies");
        assert!(!report.trivial.value, "{sha}: {}", report.trivial.reason);
    }
}

/// Commits `path` with `content` on top of the base and classifies the change.
fn change(path: &str, content: &str) -> Report {
    let (repo, base) = base();
    repo.write(path, content);
    let head = repo.commit("change");
    repo.classify(&format!("{base}..{head}"), None)
}

fn fires(lens: &str, path: &str, content: &str) -> bool {
    lens_names(&change(path, content)).contains(&lens)
}

#[test]
fn the_ui_kind_names_markup_and_style_files_and_leaves_code_alone() {
    let kinds = Kinds::default();
    for path in [
        "web/App.tsx",
        "a/b.jsx",
        "x.vue",
        "x.svelte",
        "s.css",
        "s.scss",
        "index.html",
    ] {
        assert_eq!(kinds.classify(path), "ui", "{path}");
    }
    assert_eq!(kinds.classify("web/App.test.tsx"), "test");
    assert_eq!(kinds.classify("src/components/thing.rs"), "code");
    assert_eq!(kinds.classify("web/app.ts"), "code");
}

#[test]
fn ui_files_keep_the_decisions_code_files_had() {
    let report = change("web/App.tsx", "export const a = 1;\n");
    assert!(lens_names(&report).contains(&"testing"));
    assert!(names(&report.baselines).contains(&"code-quality"));
    let (repo, base) = base();
    repo.write("web/App.tsx", "export const a = 1;\n");
    let first = repo.commit("add");
    repo.write("web/App.tsx", "export const a = 2;\n");
    let head = repo.commit("edit");
    let later = repo.classify(&format!("{base}..{head}"), Some(&first));
    assert!(
        later.baseline_rerun.value,
        "a changed ui line reruns code-quality"
    );
    assert!(names(&later.invalidated_lenses).contains(&"testing"));
}

#[test]
fn frontend_fires_on_a_ui_file_and_not_on_a_backend_change() {
    assert!(fires("frontend", "web/App.tsx", "export const a = 1;\n"));
    assert!(fires("frontend", "web/style.css", "a { color: red; }\n"));
    assert!(!fires(
        "frontend",
        "src/lib.rs",
        "fn private() {\n    let a = 2;\n}\n"
    ));
}

#[test]
fn seo_fires_on_page_metadata_and_crawl_files_and_not_on_a_plain_page_edit() {
    assert!(fires("seo", "web/index.html", "<title>Home</title>\n"));
    assert!(fires(
        "seo",
        "web/index.html",
        "<meta name=\"robots\" content=\"noindex\">\n"
    ));
    assert!(fires(
        "seo",
        "web/page.tsx",
        "<link rel=\"canonical\" href=\"/\" />\n"
    ));
    assert!(fires("seo", "public/robots.txt", "User-agent: *\n"));
    assert!(fires("seo", "public/sitemap.xml", "<urlset/>\n"));
    assert!(fires("seo", "vercel.json", "{}\n"));
    assert!(!fires("seo", "web/index.html", "<p>hello</p>\n"));
    assert!(!fires(
        "seo",
        "src/lib.rs",
        "fn private() {\n    let a = 2;\n}\n"
    ));
}

#[test]
fn performance_fires_on_async_io_and_bundler_configs_and_not_on_a_plain_edit() {
    assert!(fires(
        "performance",
        "src/lib.rs",
        "async fn load() {\n    fetch().await;\n}\n"
    ));
    assert!(fires(
        "performance",
        "src/lib.rs",
        "fn load(ids: &[u32]) {\n    for id in ids { query(id); }\n}\n"
    ));
    assert!(fires(
        "performance",
        "vite.config.ts",
        "export default {};\n"
    ));
    assert!(!fires(
        "performance",
        "src/lib.rs",
        "fn private() {\n    let a = 2;\n}\n"
    ));
    assert!(!fires("performance", "src/lib.rs", "    // await later\n"));
}

#[test]
fn observability_fires_on_log_calls_and_telemetry_files_and_not_on_a_plain_edit() {
    assert!(fires(
        "observability",
        "src/lib.rs",
        "fn run() {\n    tracing::warn!(\"slow\");\n}\n"
    ));
    assert!(fires(
        "observability",
        "web/app.ts",
        "console.error(err);\n"
    ));
    assert!(fires("observability", "ops/prometheus.yml", "scrape: 1\n"));
    assert!(fires("observability", "ops/alert-rules.yml", "rule: 1\n"));
    assert!(!fires(
        "observability",
        "src/lib.rs",
        "fn private() {\n    let a = 2;\n}\n"
    ));
    assert!(!fires(
        "observability",
        "src/lib.rs",
        "    // info!(\"x\")\n"
    ));
}

#[test]
fn the_new_lenses_are_never_hard_and_leave_a_small_edit_trivial() {
    let report = change(
        "src/lib.rs",
        "fn private() {\n    tracing::info!(\"x\");\n    let a = 2;\n}\n",
    );
    assert!(lens_names(&report).contains(&"observability"));
    assert!(
        report
            .active_lenses
            .iter()
            .all(|lens| lens.decision.name == "security" || !lens.hard)
    );
    assert!(report.trivial.value, "{}", report.trivial.reason);
}

#[test]
fn a_new_lens_is_invalidated_by_its_own_kind_of_delta_and_not_by_another() {
    let (repo, base) = base();
    repo.write(
        "src/lib.rs",
        "fn private() {\n    tracing::info!(\"x\");\n}\n",
    );
    let first = repo.commit("log");
    repo.write("docs/guide.md", "# Guide\n\ntext more\n");
    let docs = repo.commit("docs");
    let range = format!("{base}..{docs}");
    let quiet = repo.classify(&range, Some(&first));
    assert!(!names(&quiet.invalidated_lenses).contains(&"observability"));
    repo.write(
        "src/lib.rs",
        "fn private() {\n    tracing::info!(\"x\");\n    tracing::warn!(\"y\");\n}\n",
    );
    let head = repo.commit("more logs");
    let loud = repo.classify(&format!("{base}..{head}"), Some(&docs));
    assert!(names(&loud.invalidated_lenses).contains(&"observability"));
}

#[test]
fn the_product_lenses_are_reported_as_prose_judged_with_a_reason() {
    let report = change("src/lib.rs", "fn private() {\n    let a = 2;\n}\n");
    let prose: Vec<&str> = report
        .prose_lenses
        .iter()
        .map(|lens| lens.name.as_str())
        .collect();
    assert_eq!(prose, ["product-owner", "product-manager"]);
    assert!(
        report
            .prose_lenses
            .iter()
            .all(|lens| !lens.reason.is_empty())
    );
    assert!(!lens_names(&report).contains(&"product-owner"));
    assert!(report.to_string().contains("prose-judged lenses"));
}

#[test]
fn a_rule_for_a_product_lens_makes_the_engine_decide_it() {
    let (repo, base) = base();
    repo.write("src/lib.rs", "fn private() {\n    let a = 2;\n}\n");
    let head = repo.commit("edit");
    let overrides = Overrides {
        lenses: vec![(
            "product-owner".to_owned(),
            rule(
                Some(r#"diff.files.exists(f, f.kind == "code")"#),
                None,
                None,
            ),
        )],
        baselines: Vec::new(),
        kinds: Vec::new(),
    };
    let report = repo
        .classify_with(&format!("{base}..{head}"), None, &overrides)
        .expect("classifies");
    assert!(lens_names(&report).contains(&"product-owner"));
    let prose: Vec<&str> = report
        .prose_lenses
        .iter()
        .map(|lens| lens.name.as_str())
        .collect();
    assert_eq!(prose, ["product-manager"]);
}

#[test]
fn overrides_change_the_new_lenses() {
    let (repo, base) = base();
    repo.write("web/App.tsx", "export const a = 1;\n");
    let head = repo.commit("ui");
    let overrides = Overrides {
        lenses: vec![
            ("frontend".to_owned(), rule(Some("false"), None, None)),
            (
                "seo".to_owned(),
                rule(
                    Some(r#"diff.files.exists(f, f.kind == "ui")"#),
                    None,
                    Some(true),
                ),
            ),
        ],
        baselines: Vec::new(),
        kinds: Vec::new(),
    };
    let report = repo
        .classify_with(&format!("{base}..{head}"), None, &overrides)
        .expect("classifies");
    assert!(!lens_names(&report).contains(&"frontend"));
    let seo = report
        .active_lenses
        .iter()
        .find(|lens| lens.decision.name == "seo")
        .expect("seo");
    assert!(seo.hard);
    assert_eq!(seo.decision.rule, "lens.seo.when");
}

#[test]
fn the_content_signals_are_counted_per_line_and_skip_comments() {
    assert_eq!(
        scan("a.rs", true, "tracing::info!(\"x\");").log_call_added,
        1
    );
    assert_eq!(scan("a.ts", false, "console.error(e)").log_call_removed, 1);
    assert_eq!(scan("a.rs", true, "// info!(\"x\")").log_call(), 0);
    assert_eq!(scan("a.md", true, "tracing::info!").log_call(), 0);
    assert_eq!(scan("a.html", true, "<title>x</title>").meta_tag_added, 1);
    assert_eq!(
        scan("a.html", false, "<meta property=\"og:title\">").meta_tag_removed,
        1
    );
    assert_eq!(scan("a.rs", true, "let og = 1;").meta_tag(), 0);
    assert_eq!(scan("a.rs", true, "x.await?;").async_io_added, 1);
    assert_eq!(
        scan("a.py", true, "for u in us: requests.get(u)").async_io(),
        1
    );
    assert_eq!(
        scan("a.rs", true, "for x in xs { total += x; }").async_io(),
        0
    );
    assert!(!scan("a.rs", true, "tracing::info!(\"x\");\n").any());
    assert!(!scan("a.html", true, "<title>x</title>").any());
}
