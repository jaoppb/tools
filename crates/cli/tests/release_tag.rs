//! `tools release tag`: the 24 cases of the former `scripts/tests/release-tag.test.sh`, ported
//! (exit codes follow the release verbs: 1 refuses, 2 cannot complete; the pre-release case now
//! uses `-beta.1`, since release candidates are tagged), and the release-candidate cases.
//!
//! Each case runs the binary in a clone of a throwaway bare `origin`, committing `Cargo.toml`
//! revisions and pushing them to `main`.
#![cfg(feature = "release")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const ZERO: &str = "0000000000000000000000000000000000000000";

/// A fresh bare `origin` and a clone per case; the clone holds `tools.toml` (untracked).
struct Case {
    root: PathBuf,
}

#[derive(Debug)]
struct Run {
    code: i32,
    stdout: String,
    stderr: String,
    output: String,
}

impl Case {
    fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "tools-release-tag-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("clean");
        }
        std::fs::create_dir_all(&root).expect("dir");
        let case = Self { root };
        let origin = case.root.join("origin.git");
        case.git_in(
            &case.root,
            &[
                "init",
                "--quiet",
                "--bare",
                "--initial-branch=main",
                path(&origin),
            ],
        );
        case.git_in(
            &case.root,
            &["clone", "--quiet", path(&origin), path(&case.work())],
        );
        std::fs::write(
            case.work().join("tools.toml"),
            "[github.repository]\nowner = \"o\"\nname = \"n\"\n\n[release.version]\nsource = \"builtin:cargo\"\n",
        )
        .expect("tools.toml");
        case
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn output_file(&self) -> PathBuf {
        self.root.join("output")
    }

    fn git_in(&self, dir: &Path, args: &[&str]) -> String {
        let output = git_command(dir).args(args).output().expect("runs git");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    fn git(&self, args: &[&str]) -> String {
        self.git_in(&self.work(), args)
    }

    /// Commits a `Cargo.toml` with this workspace version (`""` omits the key) and the extra
    /// lines, pushes it to `main` and returns the commit.
    fn commit_version(&self, version: &str, extra: &[&str]) -> String {
        let mut text = String::from("[workspace]\nmembers = []\n\n[workspace.package]\n");
        if !version.is_empty() {
            text.push_str(&format!("version = \"{version}\"\n"));
        }
        text.push_str("edition = \"2024\"\n");
        for line in extra {
            text.push_str(line);
            text.push('\n');
        }
        std::fs::write(self.work().join("Cargo.toml"), text).expect("Cargo.toml");
        self.git(&["add", "Cargo.toml"]);
        let message = format!("version {version}");
        self.git(&["commit", "--quiet", "--allow-empty", "-m", &message]);
        self.git(&["push", "--quiet", "origin", "HEAD:main"]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// Tags HEAD (annotated or lightweight) and pushes the tag.
    fn tag_head(&self, tag: &str, annotated: bool) {
        if annotated {
            self.git(&["tag", "-a", tag, "-m", tag]);
        } else {
            self.git(&["tag", tag]);
        }
        self.git(&["push", "--quiet", "origin", tag]);
    }

    fn break_origin(&self) {
        let missing = self.root.join("missing.git");
        self.git(&["remote", "set-url", "origin", path(&missing)]);
    }

    /// The commit `tag` points at on origin (peeled), empty when it does not exist.
    fn remote_tag(&self, tag: &str) -> String {
        let peeled = format!("refs/tags/{tag}^{{}}");
        let direct = format!("refs/tags/{tag}");
        let listing = self.git(&["ls-remote", "--tags", "origin", &direct, &peeled]);
        let mut found = String::new();
        for line in listing.lines() {
            let (commit, name) = line.split_once('\t').expect("ls-remote line");
            if name == peeled || (name == direct && found.is_empty()) {
                found = commit.to_owned();
            }
        }
        found
    }

    /// Runs `tools release tag <words>` in the clone, inside GitHub Actions.
    fn run(&self, words: &[&str]) -> Run {
        self.run_as(words, true)
    }

    fn run_as(&self, words: &[&str], github: bool) -> Run {
        std::fs::write(self.output_file(), "").expect("output file");
        let mut command = Command::new(env!("CARGO_BIN_EXE_tools"));
        command
            .args(["release", "tag"])
            .args(words)
            .current_dir(self.work())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_COMMITTER_NAME", "local")
            .env("GIT_COMMITTER_EMAIL", "local@example.com")
            .env("GITHUB_OUTPUT", self.output_file());
        if github {
            command.env("GITHUB_ACTIONS", "true");
        } else {
            command.env_remove("GITHUB_ACTIONS");
        }
        let output = command.output().expect("runs tools");
        Run {
            code: output.status.code().expect("exit code"),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            output: std::fs::read_to_string(self.output_file()).expect("output file"),
        }
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn git_command(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE");
    command
}

fn path(path: &Path) -> &str {
    path.to_str().expect("utf-8 path")
}

fn released(tag: &str, prerelease: bool) -> String {
    format!("tag={tag}\nprerelease={prerelease}\n")
}

#[track_caller]
fn expect(run: &Run, code: i32, output: &str, log: &str) {
    assert_eq!(run.code, code, "{run:?}");
    assert_eq!(run.output, output, "{run:?}");
    assert!(run.stderr.contains(log), "expected log '{log}': {run:?}");
}

// --- push ---------------------------------------------------------------------------------

#[test]
fn push_a_version_bump_is_tagged_and_released() {
    let case = Case::new("bump");
    let before = case.commit_version("0.2.0", &[]);
    let after = case.commit_version("0.3.0", &[]);
    let run = case.run(&["push", &before, &after]);
    expect(
        &run,
        0,
        &released("v0.3.0", false),
        &format!("::notice::Tagged {after} as v0.3.0"),
    );
    assert_eq!(case.remote_tag("v0.3.0"), after);
    assert_eq!(case.git(&["cat-file", "-t", "refs/tags/v0.3.0"]), "tag");
    assert_eq!(
        case.git(&[
            "for-each-ref",
            "--format=%(taggername) %(taggeremail) %(contents:subject)",
            "refs/tags/v0.3.0"
        ]),
        "github-actions[bot] <41898282+github-actions[bot]@users.noreply.github.com> v0.3.0"
    );
}

#[test]
fn push_a_multi_commit_push_is_compared_end_to_end_and_tags_its_head() {
    let case = Case::new("multi");
    let before = case.commit_version("0.2.0", &[]);
    case.commit_version("0.3.0", &[]);
    let after = case.commit_version("0.3.0", &["# later edit"]);
    let run = case.run(&["push", &before, &after]);
    expect(&run, 0, &released("v0.3.0", false), "Tagged");
    assert_eq!(case.remote_tag("v0.3.0"), after);
}

#[test]
fn push_a_manifest_change_without_a_version_change_never_tags_a_missing_tag() {
    let case = Case::new("unchanged-missing");
    let before = case.commit_version("0.3.0", &[]);
    let after = case.commit_version("0.3.0", &["# dependency bump"]);
    let run = case.run(&["push", &before, &after]);
    expect(&run, 0, "", "although tag v0.3.0 is missing");
    assert_eq!(case.remote_tag("v0.3.0"), "");
}

#[test]
fn push_an_unchanged_version_with_its_tag_present_does_nothing() {
    let case = Case::new("unchanged-present");
    let before = case.commit_version("0.3.0", &[]);
    case.tag_head("v0.3.0", true);
    let after = case.commit_version("0.3.0", &["# dependency bump"]);
    let run = case.run(&["push", &before, &after]);
    expect(&run, 0, "", "nothing to release");
    assert_eq!(case.remote_tag("v0.3.0"), before);
}

#[test]
fn push_an_all_zero_before_never_tags() {
    let case = Case::new("zero");
    let after = case.commit_version("0.3.0", &[]);
    let run = case.run(&["push", ZERO, &after]);
    expect(&run, 0, "", "::warning::Cannot compare");
    assert_eq!(case.remote_tag("v0.3.0"), "");
}

#[test]
fn push_an_unknown_before_never_tags() {
    let case = Case::new("unknown");
    let after = case.commit_version("0.3.0", &[]);
    let run = case.run(&["push", "1111111111111111111111111111111111111111", &after]);
    expect(&run, 0, "", "::warning::Cannot compare");
    assert_eq!(case.remote_tag("v0.3.0"), "");
}

#[test]
fn push_a_before_without_a_version_counts_as_a_change() {
    let case = Case::new("before-none");
    let before = case.commit_version("", &[]);
    let after = case.commit_version("0.3.0", &[]);
    let run = case.run(&["push", &before, &after]);
    expect(&run, 0, &released("v0.3.0", false), "Tagged");
    assert_eq!(case.remote_tag("v0.3.0"), after);
}

#[test]
fn push_a_head_without_a_version_never_tags() {
    let case = Case::new("after-none");
    let before = case.commit_version("0.3.0", &[]);
    let after = case.commit_version("", &[]);
    let run = case.run(&["push", &before, &after]);
    expect(
        &run,
        0,
        "",
        "Cargo.toml has no workspace.package.version or package.version; not tagging",
    );
}

#[test]
fn push_a_pre_release_other_than_a_release_candidate_is_not_tagged() {
    let case = Case::new("beta");
    let before = case.commit_version("0.2.0", &[]);
    let after = case.commit_version("0.3.0-beta.1", &[]);
    let run = case.run(&["push", &before, &after]);
    expect(&run, 0, "", "is not a release version");
    assert_eq!(case.remote_tag("v0.3.0-beta.1"), "");
}

#[test]
fn push_a_changed_version_whose_tag_already_exists_is_left_alone() {
    let case = Case::new("exists");
    let first = case.commit_version("0.3.0", &[]);
    case.tag_head("v0.3.0", true);
    let before = case.commit_version("0.2.0", &[]);
    let after = case.commit_version("0.3.0", &[]);
    let run = case.run(&["push", &before, &after]);
    expect(&run, 0, "", "already exists");
    assert_eq!(case.remote_tag("v0.3.0"), first);
}

#[test]
fn push_a_failed_tag_query_on_origin_fails_without_tagging() {
    let case = Case::new("query-fails");
    let before = case.commit_version("0.3.0", &[]);
    let after = case.commit_version("0.4.0", &[]);
    case.break_origin();
    let run = case.run(&["push", &before, &after]);
    expect(&run, 2, "", "::error::Could not query tags on origin");
    assert_eq!(case.git(&["tag", "--list", "v0.4.0"]), "");
}

#[test]
fn push_a_failed_tag_query_on_origin_fails_even_when_the_version_is_unchanged() {
    let case = Case::new("query-fails-unchanged");
    let before = case.commit_version("0.4.0", &[]);
    let after = case.commit_version("0.4.0", &["# dependency bump"]);
    case.break_origin();
    let run = case.run(&["push", &before, &after]);
    expect(&run, 2, "", "Could not query tags on origin");
}

// --- dispatch -----------------------------------------------------------------------------

#[test]
fn dispatch_a_missing_tag_defaults_to_head() {
    let case = Case::new("d-head");
    case.commit_version("0.2.0", &[]);
    let head = case.commit_version("0.3.0", &[]);
    let run = case.run(&["dispatch", "v0.3.0"]);
    expect(&run, 0, &released("v0.3.0", false), "Tagged");
    assert_eq!(case.remote_tag("v0.3.0"), head);
}

#[test]
fn dispatch_a_missing_tag_is_created_at_an_explicit_older_ref() {
    let case = Case::new("d-older");
    let bump = case.commit_version("0.3.0", &[]);
    case.commit_version("0.3.0", &["# dependency bump"]);
    let run = case.run(&["dispatch", "v0.3.0", &bump]);
    expect(&run, 0, &released("v0.3.0", false), "Tagged");
    assert_eq!(case.remote_tag("v0.3.0"), bump);
}

#[test]
fn dispatch_a_ref_may_be_a_branch_known_only_as_a_remote_tracking_ref() {
    let case = Case::new("d-remote-branch");
    let bump = case.commit_version("0.3.0", &[]);
    case.git(&["push", "--quiet", "origin", "HEAD:release"]);
    case.git(&["update-ref", "refs/remotes/origin/release", &bump]);
    case.commit_version("0.3.1", &[]);
    let run = case.run(&["dispatch", "v0.3.0", "release"]);
    expect(&run, 0, &released("v0.3.0", false), "Tagged");
    assert_eq!(case.remote_tag("v0.3.0"), bump);
}

#[test]
fn dispatch_a_ref_whose_version_differs_from_the_tag_fails_without_tagging() {
    let case = Case::new("d-differs");
    case.commit_version("0.2.0", &[]);
    let run = case.run(&["dispatch", "v0.3.0"]);
    expect(&run, 1, "", "does not match v0.3.0");
    assert_eq!(case.remote_tag("v0.3.0"), "");
}

#[test]
fn dispatch_an_unresolvable_ref_fails_without_tagging() {
    let case = Case::new("d-unresolvable");
    case.commit_version("0.3.0", &[]);
    let run = case.run(&["dispatch", "v0.3.0", "no-such-ref"]);
    expect(&run, 1, "", "Cannot resolve 'no-such-ref'");
    assert_eq!(case.remote_tag("v0.3.0"), "");
}

#[test]
fn dispatch_a_malformed_tag_fails() {
    let case = Case::new("d-malformed");
    case.commit_version("0.3.0", &[]);
    let run = case.run(&["dispatch", "0.3.0"]);
    expect(&run, 1, "", "does not match 'v<major>.<minor>.<patch>'");
    assert_eq!(case.remote_tag("0.3.0"), "");
}

#[test]
fn dispatch_an_existing_tag_without_ref_is_released_as_it_is() {
    let case = Case::new("d-existing");
    let bump = case.commit_version("0.3.0", &[]);
    case.tag_head("v0.3.0", true);
    case.commit_version("0.3.1", &[]);
    let run = case.run(&["dispatch", "v0.3.0"]);
    expect(&run, 0, &released("v0.3.0", false), "already exists");
    assert_eq!(case.remote_tag("v0.3.0"), bump);
}

#[test]
fn dispatch_an_existing_lightweight_tag_with_its_own_commit_as_ref_is_released() {
    let case = Case::new("d-lightweight");
    let bump = case.commit_version("0.3.0", &[]);
    case.tag_head("v0.3.0", false);
    let run = case.run(&["dispatch", "v0.3.0", &bump]);
    expect(&run, 0, &released("v0.3.0", false), "releasing it");
}

#[test]
fn dispatch_an_existing_annotated_tag_with_its_commit_as_ref_is_released() {
    let case = Case::new("d-annotated");
    let bump = case.commit_version("0.3.0", &[]);
    case.tag_head("v0.3.0", true);
    let run = case.run(&["dispatch", "v0.3.0", &bump]);
    expect(&run, 0, &released("v0.3.0", false), "releasing it");
}

#[test]
fn dispatch_an_existing_tag_is_never_moved_to_another_ref() {
    let case = Case::new("d-never-moved");
    let bump = case.commit_version("0.3.0", &[]);
    case.tag_head("v0.3.0", true);
    let head = case.commit_version("0.3.0", &["# dependency bump"]);
    let run = case.run(&["dispatch", "v0.3.0", &head]);
    expect(&run, 1, "", "a tag is never moved");
    assert_eq!(case.remote_tag("v0.3.0"), bump);
}

#[test]
fn dispatch_a_failed_tag_query_on_origin_fails_without_releasing() {
    let case = Case::new("d-query-fails");
    case.commit_version("0.3.0", &[]);
    case.break_origin();
    let run = case.run(&["dispatch", "v0.3.0"]);
    expect(&run, 2, "", "Could not query tags on origin");
}

// --- usage --------------------------------------------------------------------------------

#[test]
fn usage_unknown_or_incomplete_commands_exit_2() {
    let case = Case::new("usage");
    assert_eq!(case.run(&["frobnicate"]).code, 2);
    assert_eq!(case.run(&["push", "only-one"]).code, 2);
    assert_eq!(case.run(&[]).code, 2);
}

// --- release candidates -------------------------------------------------------------------

#[test]
fn push_a_first_release_candidate_is_tagged_as_a_pre_release() {
    let case = Case::new("rc-first");
    let before = case.commit_version("0.3.0", &[]);
    let after = case.commit_version("0.4.0-rc.1", &[]);
    let run = case.run(&["push", &before, &after]);
    expect(&run, 0, &released("v0.4.0-rc.1", true), "Tagged");
    assert_eq!(case.remote_tag("v0.4.0-rc.1"), after);
}

#[test]
fn push_the_next_release_candidate_is_tagged() {
    let case = Case::new("rc-next");
    let before = case.commit_version("0.4.0-rc.1", &[]);
    case.tag_head("v0.4.0-rc.1", true);
    let after = case.commit_version("0.4.0-rc.2", &[]);
    let run = case.run(&["push", &before, &after]);
    expect(&run, 0, &released("v0.4.0-rc.2", true), "Tagged");
    assert_eq!(case.remote_tag("v0.4.0-rc.2"), after);
}

#[test]
fn push_a_release_candidate_to_the_final_version_is_a_full_release() {
    let case = Case::new("rc-final");
    let before = case.commit_version("0.4.0-rc.2", &[]);
    let after = case.commit_version("0.4.0", &[]);
    let run = case.run(&["push", &before, &after]);
    expect(&run, 0, &released("v0.4.0", false), "Tagged");
    assert_eq!(case.remote_tag("v0.4.0"), after);
}

#[test]
fn push_a_malformed_release_candidate_is_not_tagged() {
    let case = Case::new("rc-malformed");
    let before = case.commit_version("0.3.0", &[]);
    for version in ["0.4.0-rc.0", "0.4.0-rc1"] {
        let after = case.commit_version(version, &[]);
        let run = case.run(&["push", &before, &after]);
        expect(&run, 0, "", "is not a release version");
    }
}

#[test]
fn dispatch_a_release_candidate_creates_a_pre_release_tag() {
    let case = Case::new("rc-dispatch");
    let head = case.commit_version("0.4.0-rc.1", &[]);
    let run = case.run(&["dispatch", "v0.4.0-rc.1"]);
    expect(&run, 0, &released("v0.4.0-rc.1", true), "Tagged");
    assert_eq!(case.remote_tag("v0.4.0-rc.1"), head);
}

#[test]
fn dispatch_an_existing_release_candidate_is_released_as_a_pre_release() {
    let case = Case::new("rc-dispatch-existing");
    case.commit_version("0.4.0-rc.1", &[]);
    case.tag_head("v0.4.0-rc.1", true);
    let run = case.run(&["dispatch", "v0.4.0-rc.1"]);
    expect(&run, 0, &released("v0.4.0-rc.1", true), "releasing it");
}

#[test]
fn dispatch_a_release_candidate_tag_against_the_final_version_refuses() {
    let case = Case::new("rc-dispatch-final");
    case.commit_version("0.4.0", &[]);
    let run = case.run(&["dispatch", "v0.4.0-rc.1"]);
    expect(
        &run,
        1,
        "",
        "has version '0.4.0', which does not match v0.4.0-rc.1",
    );
    assert_eq!(case.remote_tag("v0.4.0-rc.1"), "");
}

// --- dry run and identity -----------------------------------------------------------------

#[test]
fn a_dry_run_decides_but_creates_pushes_and_outputs_nothing() {
    let case = Case::new("dry");
    let before = case.commit_version("0.3.0", &[]);
    let after = case.commit_version("0.4.0", &[]);
    let run = case.run(&["push", "--dry-run", &before, &after]);
    expect(
        &run,
        0,
        "",
        &format!("Would tag {after} as v0.4.0 (dry run)"),
    );
    assert_eq!(case.remote_tag("v0.4.0"), "");
    assert_eq!(case.git(&["tag", "--list"]), "");

    let run = case.run(&["dispatch", "--dry-run", "v0.4.0"]);
    expect(&run, 0, "", "Would tag");
    assert_eq!(case.remote_tag("v0.4.0"), "");
}

#[test]
fn outside_github_actions_the_tag_is_by_the_git_identity_and_outputs_go_to_stdout() {
    let case = Case::new("local");
    let before = case.commit_version("0.3.0", &[]);
    let after = case.commit_version("0.4.0", &[]);
    let run = case.run_as(&["push", &before, &after], false);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(run.output, "");
    assert_eq!(run.stdout, released("v0.4.0", false));
    assert!(!run.stderr.contains("::"), "{run:?}");
    assert_eq!(
        case.git(&["for-each-ref", "--format=%(taggername)", "refs/tags/v0.4.0"]),
        "local"
    );
}
