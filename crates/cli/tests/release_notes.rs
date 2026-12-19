//! `tools release notes`: the command line, and runs of the binary against a throwaway checkout.
#![cfg(feature = "release")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use tools::cli::{Invocation, parse};

fn arguments(words: &[&str]) -> tools::release::notes::cli::Arguments {
    let line = ["tools", "release"]
        .into_iter()
        .chain(words.iter().copied())
        .map(str::to_owned);
    match parse(line).expect("parses") {
        Invocation::Release(tools::release::cli::Arguments::Notes(arguments)) => arguments,
        #[allow(unreachable_patterns)]
        _ => unreachable!("a release notes command line parses to the notes verb"),
    }
}

#[test]
fn notes_takes_a_tag_and_optional_owner_repo_changelog_and_output() {
    let plain = arguments(&["notes", "v1.0.0"]);
    assert_eq!(plain.tag(), "v1.0.0");
    assert_eq!(plain.owner(), None);
    assert!(plain.repos().is_empty());
    assert_eq!(plain.changelog(), None);
    assert_eq!(plain.output(), None);
    let full = arguments(&[
        "notes",
        "v1.0.0",
        "--owner",
        "a",
        "--repo",
        "b",
        "--changelog",
        "C.md",
        "--output",
        "n.md",
    ]);
    assert_eq!(full.owner(), Some("a"));
    assert_eq!(full.repos(), ["b"]);
    assert_eq!(full.changelog(), Some(Path::new("C.md")));
    assert_eq!(full.output(), Some(Path::new("n.md")));
}

const CHANGELOG: &str = "# Changelog\n\n## [Unreleased]\n\n## [1.2.3-rc.1] - 2026-01-01\n\n### Added\n\n- see [the guide](docs/guide.md) and [gone](docs/gone.md)\n\n[Unreleased]: https://github.com/acme/tools/compare/v1.2.3-rc.1...HEAD\n";

/// A fresh checkout directory per case.
fn checkout(name: &str, release: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let root = std::env::temp_dir().join(format!(
        "tools-notes-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    if root.exists() {
        std::fs::remove_dir_all(&root).expect("clean");
    }
    std::fs::create_dir_all(root.join("docs")).expect("dir");
    std::fs::write(root.join("docs/guide.md"), "guide").expect("guide");
    std::fs::write(root.join("CHANGELOG.md"), CHANGELOG).expect("changelog");
    std::fs::write(
        root.join("tools.toml"),
        format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n\n[release.version]\nsource = \"builtin:cargo\"\n{release}"),
    )
    .expect("tools.toml");
    root
}

fn notes(root: &Path, words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tools"))
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .env_remove("GITHUB_REPOSITORY")
        .args(["release", "notes"])
        .args(words)
        .output()
        .expect("runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn prints_a_release_candidate_section_with_absolute_links_and_warns_on_a_missing_target() {
    let root = checkout("rc", "[release.changelog]\nfile = \"CHANGELOG.md\"\n");
    let output = notes(
        &root,
        &["v1.2.3-rc.1", "--owner", "acme", "--repo", "tools"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "### Added\n\n- see [the guide](https://github.com/acme/tools/blob/v1.2.3-rc.1/docs/guide.md) and [gone](https://github.com/acme/tools/blob/v1.2.3-rc.1/docs/gone.md)\n"
    );
    let errors = stderr(&output);
    assert!(errors.contains("docs/gone.md"), "{errors}");
    assert!(!errors.contains("docs/guide.md"), "{errors}");
}

#[test]
fn writes_to_the_output_file_and_workflow_commands_in_github_actions() {
    let root = checkout("file", "[release.changelog]\nfile = \"CHANGELOG.md\"\n");
    let target = root.join("notes.md");
    let output = Command::new(env!("CARGO_BIN_EXE_tools"))
        .current_dir(&root)
        .env("GITHUB_ACTIONS", "true")
        .env("GITHUB_REPOSITORY", "acme/tools")
        .args(["release", "notes", "v1.2.3-rc.1", "--output", "notes.md"])
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert!(
        std::fs::read_to_string(target)
            .expect("notes")
            .contains("https://github.com/acme/tools/blob/v1.2.3-rc.1/docs/guide.md")
    );
    assert!(
        stderr(&output).contains("::warning::"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_missing_section_is_a_refusal() {
    let root = checkout("missing", "[release.changelog]\nfile = \"CHANGELOG.md\"\n");
    let output = notes(&root, &["v1.2.3", "--owner", "acme", "--repo", "tools"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("## [1.2.3]"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_tag_without_the_prefix_is_a_refusal() {
    let root = checkout("prefix", "[release.changelog]\nfile = \"CHANGELOG.md\"\n");
    let output = notes(&root, &["1.2.3-rc.1", "--owner", "acme", "--repo", "tools"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("not a release tag"));
}

#[test]
fn without_a_changelog_setting_the_flag_is_required() {
    let root = checkout("flag", "");
    let refused = notes(
        &root,
        &["v1.2.3-rc.1", "--owner", "acme", "--repo", "tools"],
    );
    assert_eq!(refused.status.code(), Some(2));
    assert!(stderr(&refused).contains("--changelog"));
    let given = notes(
        &root,
        &[
            "v1.2.3-rc.1",
            "--owner",
            "acme",
            "--repo",
            "tools",
            "--changelog",
            "CHANGELOG.md",
        ],
    );
    assert_eq!(given.status.code(), Some(0), "{}", stderr(&given));
}

#[test]
fn a_malformed_repository_is_a_refusal() {
    let root = checkout("repo", "[release.changelog]\nfile = \"CHANGELOG.md\"\n");
    let output = Command::new(env!("CARGO_BIN_EXE_tools"))
        .current_dir(&root)
        .env_remove("GITHUB_ACTIONS")
        .env("GITHUB_REPOSITORY", "nope")
        .args(["release", "notes", "v1.2.3-rc.1"])
        .output()
        .expect("runs");
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("<owner>/<repo>"));
}

#[test]
fn an_owner_slash_name_repo_exits_2_with_the_split_flags() {
    let root = checkout("slash", "[release.changelog]\nfile = \"CHANGELOG.md\"\n");
    let output = notes(&root, &["v1.2.3-rc.1", "--repo", "acme/tools"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout(&output), "");
    assert!(
        stderr(&output).contains("--owner acme --repo tools"),
        "{}",
        stderr(&output)
    );
    let twice = notes(&root, &["v1.2.3-rc.1", "--repo", "a", "--repo", "b"]);
    assert_eq!(twice.status.code(), Some(2));
}

#[test]
fn a_flag_not_given_comes_from_github_repository() {
    let root = checkout("partial", "[release.changelog]\nfile = \"CHANGELOG.md\"\n");
    let run = |words: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_tools"))
            .current_dir(&root)
            .env_remove("GITHUB_ACTIONS")
            .env("GITHUB_REPOSITORY", "acme/tools")
            .args(["release", "notes", "v1.2.3-rc.1"])
            .args(words)
            .output()
            .expect("runs")
    };
    let fork = run(&["--owner", "fork"]);
    assert_eq!(fork.status.code(), Some(0), "{}", stderr(&fork));
    assert!(stdout(&fork).contains("https://github.com/fork/tools/blob/v1.2.3-rc.1/"));
    let renamed = run(&["--repo", "other"]);
    assert_eq!(renamed.status.code(), Some(0), "{}", stderr(&renamed));
    assert!(stdout(&renamed).contains("https://github.com/acme/other/blob/v1.2.3-rc.1/"));
}

const REQUIRED: &str = "[release.changelog]\nfile = \"CHANGELOG.md\"\n\n[[release.changelog.required_sections]]\nheading = \"Security status\"\n";

fn changelog_check(root: &Path, words: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tools"))
        .current_dir(root)
        .env_remove("GITHUB_ACTIONS")
        .args(["release", "changelog", "check"])
        .args(words)
        .output()
        .expect("runs")
}

#[test]
fn changelog_check_takes_a_version_and_an_optional_changelog() {
    let line = [
        "tools",
        "release",
        "changelog",
        "check",
        "v1.0.0",
        "--changelog",
        "C.md",
    ]
    .map(str::to_owned);
    match parse(line).expect("parses") {
        Invocation::Release(tools::release::cli::Arguments::Changelog(arguments)) => {
            assert_eq!(arguments.version(), "v1.0.0");
            assert_eq!(arguments.changelog(), Some(Path::new("C.md")));
        }
        #[allow(unreachable_patterns)]
        _ => unreachable!("parses to the changelog verb"),
    }
}

#[test]
fn changelog_check_refuses_a_section_without_the_required_heading() {
    let root = checkout("req-missing", REQUIRED);
    for version in ["1.2.3-rc.1", "v1.2.3-rc.1"] {
        let output = changelog_check(&root, &[version]);
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        assert!(
            stderr(&output).contains("has no 'Security status' heading"),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn changelog_check_passes_with_the_heading_an_absent_section_or_an_ended_rule() {
    let root = checkout("req-ok", REQUIRED);
    let with = CHANGELOG.replace("### Added", "#### Security status\n\nnone\n\n### Added");
    std::fs::write(root.join("CHANGELOG.md"), with).expect("changelog");
    assert_eq!(
        changelog_check(&root, &["1.2.3-rc.1"]).status.code(),
        Some(0)
    );
    let root = checkout("req-absent", REQUIRED);
    assert_eq!(changelog_check(&root, &["9.9.9"]).status.code(), Some(0));
    let ended = REQUIRED.to_owned() + "until = \"1.0.0\"\n";
    let root = checkout("req-ended", &ended);
    assert_eq!(
        changelog_check(&root, &["1.2.3-rc.1"]).status.code(),
        Some(0)
    );
}

#[test]
fn changelog_check_cannot_run_without_a_release_version_or_a_changelog() {
    let root = checkout("req-bad", REQUIRED);
    assert_eq!(changelog_check(&root, &["nightly"]).status.code(), Some(2));
    let root = checkout("req-nofile", "");
    assert_eq!(
        changelog_check(&root, &["1.2.3-rc.1"]).status.code(),
        Some(2)
    );
}

#[test]
fn notes_refuses_a_section_without_the_required_heading() {
    let root = checkout("notes-req", REQUIRED);
    let output = notes(&root, &["v1.2.3-rc.1", "--owner", "a", "--repo", "b"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("'Security status'"));
}
