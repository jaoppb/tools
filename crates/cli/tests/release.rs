//! `tools release check`: the command line, and runs of the binary against throwaway repositories
//! (a bare `origin` and a clone holding `tools.toml` and the manifest).
#![cfg(feature = "release")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use tools::cli::{Invocation, parse};

fn arguments(words: &[&str]) -> tools::release::cli::CheckArguments {
    let line = ["tools", "release"]
        .into_iter()
        .chain(words.iter().copied())
        .map(str::to_owned);
    match parse(line).expect("parses") {
        Invocation::Release(tools::release::cli::Arguments::Check(arguments)) => arguments,
        #[allow(unreachable_patterns)]
        _ => unreachable!("a release check command line parses to the check verb"),
    }
}

#[test]
fn check_takes_an_optional_tag_and_the_global_config() {
    let plain = arguments(&["check"]);
    assert_eq!(plain.tag(), None);
    assert_eq!(plain.config(), None);
    let tagged = arguments(&["check", "--tag", "v1.0.0", "--config", "t.toml"]);
    assert_eq!(tagged.tag(), Some("v1.0.0"));
    assert_eq!(tagged.config(), Some(Path::new("t.toml")));
}

#[test]
fn release_needs_a_verb() {
    let line = ["tools", "release"].map(str::to_owned);
    assert!(parse(line).is_err());
}

const CARGO_RELEASE: &str = "[release.version]\nsource = \"builtin:cargo\"\n";

/// A fresh directory per case.
struct Case {
    root: PathBuf,
}

impl Case {
    fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "tools-release-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("clean");
        }
        std::fs::create_dir_all(root.join("work")).expect("dir");
        Self { root }
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn output_file(&self) -> PathBuf {
        self.root.join("output")
    }

    /// A clone of a bare `origin`, with `tools.toml` (`release` is its `[release]` part) and one
    /// manifest file committed and pushed.
    fn repository(&self, release: &str, manifest: (&str, &str)) -> String {
        let origin = self.root.join("origin.git");
        git(
            &self.root,
            &["init", "--quiet", "--bare", "--initial-branch=main"],
            Some(&origin),
        );
        git(
            &self.root,
            &["clone", "--quiet", path(&origin), path(&self.work())],
            None,
        );
        self.write(release, manifest);
        git(&self.work(), &["add", "."], None);
        git(&self.work(), &["commit", "--quiet", "-m", "init"], None);
        git(
            &self.work(),
            &["push", "--quiet", "origin", "HEAD:main"],
            None,
        );
        rev_parse(&self.work())
    }

    fn write(&self, release: &str, (file, text): (&str, &str)) {
        let config = format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n\n{release}");
        std::fs::write(self.work().join("tools.toml"), config).expect("tools.toml");
        if !file.is_empty() {
            let path = self.work().join(file);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
            std::fs::write(path, text).expect("manifest");
        }
    }

    /// Runs the binary in the clone, inside GitHub Actions (outputs to the output file) or not.
    fn run(&self, words: &[&str], github: bool) -> Run {
        std::fs::write(self.output_file(), "").expect("output file");
        let mut command = Command::new(env!("CARGO_BIN_EXE_tools"));
        command
            .arg("release")
            .args(words)
            .current_dir(self.work())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GITHUB_OUTPUT", self.output_file());
        if github {
            command.env("GITHUB_ACTIONS", "true");
        } else {
            command.env_remove("GITHUB_ACTIONS");
        }
        let Output {
            status,
            stdout,
            stderr,
        } = command.output().expect("runs tools");
        Run {
            code: status.code().expect("exit code"),
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
            output: std::fs::read_to_string(self.output_file()).expect("output file"),
        }
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[derive(Debug)]
struct Run {
    code: i32,
    stdout: String,
    stderr: String,
    output: String,
}

fn path(path: &Path) -> &str {
    path.to_str().expect("utf-8 path")
}

fn git(dir: &Path, args: &[&str], extra: Option<&Path>) {
    let mut command = Command::new("git");
    command
        .args(args)
        .args(extra.map(path))
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE");
    let status = command.status().expect("runs git");
    assert!(status.success(), "git {args:?} failed");
}

fn rev_parse(dir: &Path) -> String {
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .output()
        .expect("runs git");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn cargo(version: &str) -> (&'static str, String) {
    (
        "Cargo.toml",
        format!("[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"{version}\"\n"),
    )
}

#[test]
fn check_reports_a_tag_missing_on_origin() {
    let case = Case::new("missing");
    let (file, text) = cargo("0.4.0");
    case.repository(CARGO_RELEASE, (file, &text));
    let run = case.run(&["check"], true);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        run.output,
        "version=0.4.0\ntag=v0.4.0\ntag-exists=false\nprerelease=false\n"
    );
    assert!(
        run.stderr
            .contains("::notice::version 0.4.0 (Cargo.toml: workspace.package.version)"),
        "{run:?}"
    );
    assert!(
        run.stderr.contains("::notice::tag v0.4.0 is not on origin"),
        "{run:?}"
    );
}

#[test]
fn check_reports_the_peeled_commit_of_an_annotated_tag() {
    let case = Case::new("annotated");
    let (file, text) = cargo("0.4.0");
    let commit = case.repository(CARGO_RELEASE, (file, &text));
    git(&case.work(), &["tag", "-a", "v0.4.0", "-m", "v0.4.0"], None);
    git(&case.work(), &["push", "--quiet", "origin", "v0.4.0"], None);
    let run = case.run(&["check"], true);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.output.ends_with("tag-exists=true\nprerelease=false\n"),
        "{run:?}"
    );
    assert!(
        run.stderr
            .contains(&format!("tag v0.4.0 exists on origin at {commit}")),
        "{run:?}"
    );
}

#[test]
fn a_local_tag_does_not_count() {
    let case = Case::new("local");
    let (file, text) = cargo("0.4.0");
    case.repository(CARGO_RELEASE, (file, &text));
    git(&case.work(), &["tag", "v0.4.0"], None);
    let run = case.run(&["check"], true);
    assert!(
        run.output.ends_with("tag-exists=false\nprerelease=false\n"),
        "{run:?}"
    );
}

#[test]
fn outside_github_actions_outputs_go_to_stdout_and_messages_are_plain() {
    let case = Case::new("plain");
    let (file, text) = cargo("0.4.0");
    case.repository(CARGO_RELEASE, (file, &text));
    let run = case.run(&["check"], false);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        run.stdout,
        "version=0.4.0\ntag=v0.4.0\ntag-exists=false\nprerelease=false\n"
    );
    assert_eq!(
        run.output, "",
        "GITHUB_OUTPUT is ignored outside GitHub Actions"
    );
    assert!(!run.stderr.contains("::"), "{run:?}");
    assert!(
        run.stderr.contains("tag v0.4.0 is not on origin"),
        "{run:?}"
    );
}

#[test]
fn check_reads_an_npm_manifest_with_a_custom_prefix() {
    let case = Case::new("npm");
    case.repository(
        "[release]\ntag_prefix = \"web-v\"\n\n[release.version]\nsource = \"builtin:npm\"\nfile = \"web/package.json\"\n",
        (
            "web/package.json",
            "{\n  \"dependencies\": {\"version\": \"9.9.9\"},\n  \"version\": \"2.1.0\"\n}\n",
        ),
    );
    let run = case.run(&["check"], true);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        run.output,
        "version=2.1.0\ntag=web-v2.1.0\ntag-exists=false\nprerelease=false\n"
    );
}

#[test]
fn a_release_candidate_is_reported_as_a_pre_release() {
    let case = Case::new("rc");
    let (file, text) = cargo("0.4.0-rc.1");
    case.repository(CARGO_RELEASE, (file, &text));
    let run = case.run(&["check"], true);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        run.output,
        "version=0.4.0-rc.1\ntag=v0.4.0-rc.1\ntag-exists=false\nprerelease=true\n"
    );
    assert!(!run.stderr.contains("never tagged"), "{run:?}");
}

#[test]
fn another_pre_release_version_is_reported_as_never_tagged() {
    let case = Case::new("pre");
    let (file, text) = cargo("0.4.0-beta.1");
    case.repository(CARGO_RELEASE, (file, &text));
    let run = case.run(&["check"], true);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(!run.output.contains("prerelease"), "{run:?}");
    assert!(
        run.stderr
            .contains("is not a release version (X.Y.Z or X.Y.Z-rc.N): it is never tagged"),
        "{run:?}"
    );
}

#[test]
fn a_failed_tag_query_fails_the_run() {
    let case = Case::new("no-origin");
    let (file, text) = cargo("0.4.0");
    case.repository(CARGO_RELEASE, (file, &text));
    let missing = case.root.join("missing.git");
    git(
        &case.work(),
        &["remote", "set-url", "origin"],
        Some(&missing),
    );
    let run = case.run(&["check"], true);
    assert_eq!(run.code, 2, "{run:?}");
    assert_eq!(run.output, "");
    assert!(
        run.stderr
            .contains("::error::could not query tags on origin"),
        "{run:?}"
    );
}

#[test]
fn the_tag_flag_checks_offline() {
    let case = Case::new("tag");
    // No git repository at all: --tag never queries origin.
    let (file, text) = cargo("0.4.0");
    case.write(CARGO_RELEASE, (file, &text));

    let matching = case.run(&["check", "--tag", "v0.4.0"], true);
    assert_eq!(matching.code, 0, "{matching:?}");
    assert_eq!(
        matching.output,
        "version=0.4.0\ntag=v0.4.0\nprerelease=false\n"
    );
    assert!(
        matching
            .stderr
            .contains("Release tag v0.4.0 matches Cargo.toml version 0.4.0"),
        "{matching:?}"
    );

    let other = case.run(&["check", "--tag", "v0.3.0"], true);
    assert_eq!(other.code, 1, "{other:?}");
    assert_eq!(other.output, "");
    assert!(
        other.stderr.contains(
            "::error::Tag 'v0.3.0' does not match Cargo.toml version '0.4.0' (expected 'v0.4.0')"
        ),
        "{other:?}"
    );

    let unprefixed = case.run(&["check", "--tag", "0.4.0"], true);
    assert_eq!(unprefixed.code, 1, "{unprefixed:?}");
}

#[test]
fn the_tag_flag_accepts_a_release_candidate_and_rejects_other_pre_releases() {
    let case = Case::new("tag-pre");
    let (file, text) = cargo("0.4.0-rc.1");
    case.write(CARGO_RELEASE, (file, &text));
    let run = case.run(&["check", "--tag", "v0.4.0-rc.1"], true);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        run.output,
        "version=0.4.0-rc.1\ntag=v0.4.0-rc.1\nprerelease=true\n"
    );

    let (file, text) = cargo("0.4.0-beta.1");
    case.write(CARGO_RELEASE, (file, &text));
    let run = case.run(&["check", "--tag", "v0.4.0-beta.1"], false);
    assert_eq!(run.code, 1, "{run:?}");
    assert!(
        run.stderr.contains(
            "error: Cargo.toml has version '0.4.0-beta.1', which is not a release version (X.Y.Z or X.Y.Z-rc.N)"
        ),
        "{run:?}"
    );
}

#[test]
fn without_a_release_table_the_run_names_what_to_declare() {
    let case = Case::new("no-release");
    case.write("", ("", ""));
    let run = case.run(&["check"], false);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("tools.toml has no [release] table"),
        "{run:?}"
    );
    assert!(run.stderr.contains("source = \"builtin:cargo\""), "{run:?}");
}

#[test]
fn an_invalid_release_table_fails_at_load() {
    let case = Case::new("invalid");
    case.write("[release.version]\nsource = \"builtin:bun\"\n", ("", ""));
    let run = case.run(&["check"], false);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("invalid [release] block"), "{run:?}");
    assert!(
        run.stderr.contains("unknown version source `builtin:bun`"),
        "{run:?}"
    );
}

#[test]
fn a_missing_manifest_or_version_fails_the_run() {
    let case = Case::new("no-manifest");
    case.write(CARGO_RELEASE, ("", ""));
    let run = case.run(&["check", "--tag", "v1.0.0"], false);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("cannot read"), "{run:?}");

    case.write(CARGO_RELEASE, ("Cargo.toml", "[workspace]\nmembers = []\n"));
    let run = case.run(&["check", "--tag", "v1.0.0"], false);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr
            .contains("Cargo.toml has no workspace.package.version or package.version"),
        "{run:?}"
    );
}

#[test]
fn the_manifest_is_read_next_to_the_given_config() {
    let case = Case::new("config");
    let (file, text) = cargo("1.2.3");
    case.write(CARGO_RELEASE, (file, &text));
    let config = case.work().join("tools.toml");
    let mut command = Command::new(env!("CARGO_BIN_EXE_tools"));
    let output = command
        .args([
            "release",
            "check",
            "--tag",
            "v1.2.3",
            "--config",
            path(&config),
        ])
        .current_dir(&case.root)
        .env_remove("GITHUB_ACTIONS")
        .output()
        .expect("runs tools");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
}

const ANDROID: &str = "[release.version]\nsource = \"builtin:cargo\"\nversion_code = { file = \"app/libs.versions.toml\", format = \"toml\", key = \"versions.code\" }\n\n[[release.version.mirrors]]\nfile = \"app/libs.versions.toml\"\nformat = \"toml\"\nkey = \"versions.app\"\n\n[[release.version.mirrors]]\nfile = \"app/package.json\"\nformat = \"json\"\nkey = \"meta.version\"\n";

fn android(case: &Case, version: &str, catalog: (&str, u64), json: &str) {
    let (file, text) = cargo(version);
    case.write(ANDROID, (file, &text));
    case.write(
        ANDROID,
        (
            "app/libs.versions.toml",
            &format!(
                "[versions]\napp = \"{}\"\ncode = {}\n",
                catalog.0, catalog.1
            )
            .replace("code =", "code ="),
        ),
    );
    case.write(
        ANDROID,
        (
            "app/package.json",
            &format!("{{ \"meta\": {{ \"version\": \"{json}\" }} }}\n"),
        ),
    );
}

#[test]
fn mirrors_and_the_version_code_in_sync_add_the_code_output() {
    let case = Case::new("sync");
    android(&case, "0.5.0-rc.2", ("0.5.0-rc.2", 50_002), "0.5.0-rc.2");
    let run = case.run(&["check", "--tag", "v0.5.0-rc.2"], true);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        run.output,
        "version=0.5.0-rc.2\ntag=v0.5.0-rc.2\nprerelease=true\nversion-code=50002\n"
    );
}

#[test]
fn the_online_check_outputs_the_code_too() {
    let case = Case::new("online");
    let (file, text) = cargo("0.5.0");
    case.repository(ANDROID, (file, &text));
    android(&case, "0.5.0", ("0.5.0", 50_099), "0.5.0");
    let run = case.run(&["check"], false);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.stdout
            .ends_with("prerelease=false\nversion-code=50099\n"),
        "{run:?}"
    );
}

#[test]
fn every_drifted_mirror_and_a_stale_code_fail_the_check_with_exit_1() {
    let case = Case::new("drift");
    android(&case, "0.5.0", ("0.4.0", 40_099), "0.4.9");
    for words in [&["check", "--tag", "v0.5.0"][..], &["check"][..]] {
        let run = case.run(words, true);
        assert_eq!(run.code, 1, "{run:?}");
        assert_eq!(run.output, "");
        assert!(
            run.stderr.contains("::error::app/libs.versions.toml (versions.app) is '0.4.0' but Cargo.toml is '0.5.0'"),
            "{run:?}"
        );
        assert!(
            run.stderr
                .contains("app/package.json (meta.version) is '0.4.9'"),
            "{run:?}"
        );
        assert!(
            run.stderr.contains(
                "app/libs.versions.toml (versions.code) is 40099 but version 0.5.0 has code 50099"
            ),
            "{run:?}"
        );
    }
}

#[test]
fn a_version_that_is_not_a_release_has_no_code_and_fails() {
    let case = Case::new("nocode");
    android(&case, "0.5.0-dev", ("0.5.0-dev", 1), "0.5.0-dev");
    let run = case.run(&["check", "--tag", "v0.5.0"], true);
    assert_eq!(run.code, 1, "{run:?}");
    assert!(run.stderr.contains("no version code is derived"), "{run:?}");
}

#[test]
fn an_unreadable_mirror_or_a_missing_key_exits_2() {
    let case = Case::new("unreadable");
    android(&case, "0.5.0", ("0.5.0", 50_099), "0.5.0");
    std::fs::remove_file(case.work().join("app/package.json")).expect("remove");
    let run = case.run(&["check", "--tag", "v0.5.0"], true);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("package.json"), "{run:?}");
    case.write(ANDROID, ("app/package.json", "{ \"meta\": {} }\n"));
    let run = case.run(&["check", "--tag", "v0.5.0"], true);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("meta.version"), "{run:?}");
}

const PINS: &str = "[release.version]\nsource = \"builtin:cargo\"\n\n[[release.bump.pins]]\nfile = \".github/w.yml\"\nuses = [\"./actions/release-tag\"]\n";

fn pinned(case: &Case, first: &str, second: &str) {
    let (file, text) = cargo("0.5.0");
    case.write(PINS, (file, &text));
    let workflow = format!(
        "steps:\n  - uses: ./actions/release-tag\n    with:\n      version: {first}\n  - uses: ./actions/release-tag\n    with:\n      version: {second}\n"
    );
    case.write(PINS, (".github/w.yml", &workflow));
}

#[test]
fn pins_at_or_behind_the_version_pass_and_a_lagging_one_is_noticed() {
    let case = Case::new("pins-ok");
    pinned(&case, "v0.5.0", "v0.5.0");
    assert_eq!(case.run(&["check", "--tag", "v0.5.0"], true).code, 0);

    let lagging = Case::new("pins-lag");
    let (file, text) = cargo("0.5.0");
    lagging.repository(PINS, (file, &text));
    pinned(&lagging, "v0.4.0", "v0.4.0");
    let run = lagging.run(&["check"], false);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.stderr
            .contains("the workflow pins are at v0.4.0 while the version is 0.5.0"),
        "{run:?}"
    );
}

#[test]
fn disagreeing_ahead_or_unparsable_pins_fail_with_exit_1() {
    for (name, first, second, message) in [
        ("mixed", "v0.5.0", "v0.4.0", "the workflow pins disagree"),
        (
            "ahead",
            "v0.6.0",
            "v0.6.0",
            "pins v0.6.0 but the release version is 0.5.0",
        ),
        (
            "latest",
            "latest",
            "latest",
            "'latest', which is not a release tag",
        ),
    ] {
        let case = Case::new(name);
        pinned(&case, first, second);
        let run = case.run(&["check", "--tag", "v0.5.0"], true);
        assert_eq!(run.code, 1, "{name}: {run:?}");
        assert!(run.stderr.contains(message), "{name}: {run:?}");
    }
}

#[test]
fn a_declared_workflow_without_a_site_exits_2() {
    let case = Case::new("pins-none");
    let (file, text) = cargo("0.5.0");
    case.write(PINS, (file, &text));
    case.write(PINS, (".github/w.yml", "name: x\n"));
    let run = case.run(&["check", "--tag", "v0.5.0"], true);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("no step with `uses`"), "{run:?}");
}
