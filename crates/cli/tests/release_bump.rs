//! `tools release bump`: the command line, and runs of the binary against throwaway repositories
//! (a bare `origin`, a clone holding `tools.toml`, a manifest, a lockfile and a changelog, and a
//! fake `gh` on the `PATH` that logs its calls).
#![cfg(all(feature = "release", unix))]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use tools::cli::{Invocation, parse};

fn arguments(words: &[&str]) -> tools::release::cli::Arguments {
    let line = ["tools", "release"]
        .into_iter()
        .chain(words.iter().copied())
        .map(str::to_owned);
    match parse(line).expect("parses") {
        Invocation::Release(arguments) => arguments,
        #[allow(unreachable_patterns)]
        _ => unreachable!("a release command line parses to the release group"),
    }
}

#[test]
fn bump_takes_a_target_and_its_options() {
    let parsed = arguments(&[
        "bump",
        "minor",
        "--issue",
        "90",
        "--base",
        "release/v0.3",
        "--date",
        "2026-12-05",
        "--dry-run",
    ]);
    let bump = parsed.bump().expect("the bump verb");
    assert_eq!(bump.target(), "minor");
    assert_eq!(bump.issue(), Some("90"));
    assert_eq!(bump.base(), Some("release/v0.3"));
    assert_eq!(bump.date(), Some("2026-12-05"));
    assert!(bump.dry_run());
    let plain = arguments(&["bump", "1.2.3"]);
    let bump = plain.bump().expect("the bump verb");
    assert_eq!(
        (bump.issue(), bump.base(), bump.dry_run()),
        (None, None, false)
    );
    assert!(arguments(&["check"]).bump().is_none());
}

#[test]
fn bump_needs_a_target() {
    assert!(parse(["tools", "release", "bump"].map(str::to_owned)).is_err());
}

const CHANGELOG: &str = "# Changelog\n\n## [Unreleased]\n\n### Added\n\n- a thing (#2, #3)\n\n## [0.3.0] - 2026-11-06\n\n- old (#1)\n\n[Unreleased]: https://example.com/r/compare/v0.3.0...HEAD\n[0.3.0]: https://example.com/r/compare/v0.2.0...v0.3.0\n";

const RELEASE: &str = "[release.version]\nfile = \"package.json\"\nformat = \"json\"\nkey = \"version\"\nlock = { command = \"cp package.json app.lock\", file = \"app.lock\" }\n\n[release.changelog]\nfile = \"CHANGELOG.md\"\n";

const GH: &str = r#"#!/bin/sh
{ printf '%s\n' "$@"; printf -- '--end--\n'; } >> "$GH_LOG"
case "$1 $2" in
  "auth status") exit "${GH_AUTH_EXIT:-0}" ;;
  "pr create")
    if [ -n "$GH_PR_FAIL" ]; then echo "pr create refused" >&2; exit 1; fi
    echo "https://github.com/o/n/pull/7" ;;
  "stack --help") exit "${GH_STACK_EXIT:-0}" ;;
  "pr view") echo "https://github.com/o/n/pull/8" ;;
  "api graphql")
    if [ -n "$GH_GRAPHQL_FAIL" ]; then echo "graphql refused" >&2; exit 1; fi
    if [ -n "$GH_MILESTONES" ]; then printf '%s' "$GH_MILESTONES"
    else printf '%s' '{"data":{"repository":{"milestones":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[]}}}}'; fi ;;
esac
"#;

struct Case {
    root: PathBuf,
}

impl Case {
    /// A clone of a bare `origin` with `release` as the `[release]` part of `tools.toml`, a
    /// `package.json` at `version`, a tracked `app.lock` and the changelog, pushed to `main`.
    fn new(name: &str, release: &str, version: &str, changelog: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "tools-bump-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("clean");
        }
        std::fs::create_dir_all(root.join("bin")).expect("dir");
        let gh = root.join("bin/gh");
        std::fs::write(&gh, GH).expect("gh");
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let case = Self { root };
        let origin = case.root.join("origin.git");
        git(
            &case.root,
            &[
                "init",
                "--quiet",
                "--bare",
                "--initial-branch=main",
                path(&origin),
            ],
        );
        git(
            &case.root,
            &["clone", "--quiet", path(&origin), path(&case.work())],
        );
        git(&case.work(), &["switch", "--quiet", "-c", "main"]);
        case.put(
            "tools.toml",
            &format!("[github.repository]\nowner = \"o\"\nname = \"n\"\n\n{release}"),
        );
        let manifest = format!(
            "{{\n  \"name\": \"app\",\n  \"version\": \"{version}\",\n  \"dependencies\": {{ \"x\": {{ \"version\": \"1.0.0\" }} }}\n}}\n"
        );
        case.put("package.json", &manifest);
        case.put("app.lock", &manifest);
        case.put("CHANGELOG.md", changelog);
        git(&case.work(), &["add", "."]);
        git(&case.work(), &["commit", "--quiet", "-m", "init"]);
        git(&case.work(), &["push", "--quiet", "-u", "origin", "main"]);
        case
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn put(&self, file: &str, text: &str) {
        std::fs::write(self.work().join(file), text).expect("write");
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.work().join(file)).expect("read")
    }

    fn gh_log(&self) -> String {
        std::fs::read_to_string(self.root.join("gh.log")).unwrap_or_default()
    }

    fn run(&self, words: &[&str]) -> Run {
        self.run_with(words, &[])
    }

    fn run_with(&self, words: &[&str], env: &[(&str, &str)]) -> Run {
        let output_file = self.root.join("output");
        std::fs::write(&output_file, "").expect("output file");
        let search = format!(
            "{}:{}",
            path(&self.root.join("bin")),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut command = Command::new(env!("CARGO_BIN_EXE_tools"));
        command
            .args(["release", "bump"])
            .args(words)
            .current_dir(self.work())
            .envs(git_env())
            // A git hook (pre-push) exports these: the binary must work in the clone, not there.
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .env("PATH", search)
            .env("GH_LOG", self.root.join("gh.log"))
            .env("GITHUB_REPOSITORY", "o/n")
            .env("GITHUB_ACTIONS", "true")
            .env("GITHUB_OUTPUT", &output_file)
            .envs(env.iter().copied());
        let Output { status, stderr, .. } = command.output().expect("runs tools");
        Run {
            code: status.code().expect("exit code"),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
            output: std::fs::read_to_string(&output_file).expect("output file"),
        }
    }

    fn head(&self) -> String {
        capture(&self.work(), &["rev-parse", "HEAD"])
    }

    fn branch(&self) -> String {
        capture(&self.work(), &["branch", "--show-current"])
    }

    fn status(&self) -> String {
        capture(&self.work(), &["status", "--porcelain"])
    }

    fn has_branch(&self, name: &str) -> bool {
        !capture(&self.work(), &["branch", "--list", name]).is_empty()
    }

    fn origin_has_branch(&self, name: &str) -> bool {
        !capture(&self.work(), &["ls-remote", "--heads", "origin", name]).is_empty()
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
    stderr: String,
    output: String,
}

fn path(path: &Path) -> &str {
    path.to_str().expect("utf-8 path")
}

fn git_env() -> Vec<(&'static str, &'static str)> {
    vec![
        ("GIT_AUTHOR_NAME", "t"),
        ("GIT_AUTHOR_EMAIL", "t@example.com"),
        ("GIT_COMMITTER_NAME", "t"),
        ("GIT_COMMITTER_EMAIL", "t@example.com"),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_CONFIG_NOSYSTEM", "1"),
    ]
}

fn git_command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command
        .args(args)
        .current_dir(dir)
        .envs(git_env())
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE");
    command
}

fn git(dir: &Path, args: &[&str]) {
    let status = git_command(dir, args).status().expect("runs git");
    assert!(status.success(), "git {args:?} failed");
}

fn capture(dir: &Path, args: &[&str]) -> String {
    let output = git_command(dir, args).output().expect("runs git");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

const ROTATED: &str = "# Changelog\n\n## [Unreleased]\n\n## [0.4.0] - 2026-12-05\n\n### Added\n\n- a thing (#2, #3)\n\n## [0.3.0] - 2026-11-06\n\n- old (#1)\n\n[Unreleased]: https://example.com/r/compare/v0.4.0...HEAD\n[0.4.0]: https://example.com/r/compare/v0.3.0...v0.4.0\n[0.3.0]: https://example.com/r/compare/v0.2.0...v0.3.0\n";

#[test]
fn a_bump_commits_the_release_files_pushes_and_opens_the_pull_request() {
    let case = Case::new("full", RELEASE, "0.3.0", CHANGELOG);
    let start = case.head();
    let run = case.run(&["minor", "--issue", "90", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        run.output,
        "version=0.4.0\nprevious=0.3.0\ntag=v0.4.0\nbranch=chore/90\npr=https://github.com/o/n/pull/7\n"
    );
    assert_eq!(case.branch(), "chore/90");
    assert_eq!(case.status(), "", "nothing is left uncommitted");
    assert_eq!(capture(&case.work(), &["rev-parse", "HEAD~1"]), start);
    assert!(case.read("package.json").contains("\"version\": \"0.4.0\""));
    assert!(
        case.read("package.json")
            .contains("\"x\": { \"version\": \"1.0.0\" }"),
        "a nested version stays"
    );
    assert_eq!(case.read("CHANGELOG.md"), ROTATED);
    let files = capture(
        &case.work(),
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"],
    );
    assert_eq!(files, "CHANGELOG.md\napp.lock\npackage.json");
    let message = capture(&case.work(), &["log", "-1", "--format=%B"]);
    assert!(
        message.starts_with(
            "chore: bump version to 0.4.0 (#90)\n\nBumps the version from 0.3.0 to 0.4.0."
        ),
        "{message}"
    );
    assert!(message.ends_with("Closes #90"), "{message}");
    assert!(case.origin_has_branch("chore/90"));
    let log = case.gh_log();
    assert!(log.starts_with("auth\nstatus\n--end--\n"), "{log}");
    assert!(
        log.contains("pr\ncreate\n--base\nmain\n--head\nchore/90\n--title\nchore: bump version to 0.4.0 (#90)\n--body\nBumps the version from 0.3.0 to 0.4.0. Merging this PR tags v0.4.0 and publishes the release.\n\nCloses #90\n--end--"),
        "{log}"
    );
}

#[test]
fn a_dry_run_checks_everything_and_changes_nothing() {
    let case = Case::new("dry", RELEASE, "0.3.0", CHANGELOG);
    let start = case.head();
    let run = case.run(&["patch", "--issue", "91", "--dry-run"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        run.output,
        "version=0.3.1\nprevious=0.3.0\ntag=v0.3.1\nbranch=chore/91\n"
    );
    assert!(
        run.stderr.contains("including the changelog rotation"),
        "{}",
        run.stderr
    );
    assert!(
        run.stderr
            .contains("PR title: chore: bump version to 0.3.1 (#91)")
    );
    assert_eq!(
        (case.head(), case.branch(), case.status()),
        (start, "main".into(), String::new())
    );
    assert_eq!(case.read("CHANGELOG.md"), CHANGELOG);
    assert!(!case.gh_log().contains("pr\ncreate"));
}

#[test]
fn the_preconditions_are_checked_before_anything_changes() {
    let case = Case::new("pre", RELEASE, "0.3.0", CHANGELOG);
    let refused = |words: &[&str], needle: &str| {
        let run = case.run(words);
        assert_eq!(run.code, 2, "{words:?}: {run:?}");
        assert!(run.stderr.contains(needle), "{words:?}: {}", run.stderr);
        assert_eq!(case.status(), "", "{words:?} left changes");
        assert_eq!(case.branch(), "main");
    };
    refused(&["minor"], "--issue <n> is required");
    refused(&["minor", "--issue", "x9"], "not an issue number");
    refused(
        &["0.3.0", "--issue", "9"],
        "must be greater than the current version 0.3.0",
    );
    refused(&["1.0", "--issue", "9"], "invalid target");
    refused(
        &["minor", "--issue", "9", "--date", "2026-02-30"],
        "not a date",
    );
    refused(
        &["minor", "--issue", "9", "--base", "trunk"],
        "starts from the 'trunk' branch",
    );

    let gh = case.run_with(&["minor", "--issue", "9"], &[("GH_AUTH_EXIT", "1")]);
    assert_eq!(gh.code, 2);
    assert!(gh.stderr.contains("gh auth login"), "{}", gh.stderr);

    git(&case.work(), &["tag", "v0.4.0"]);
    refused(&["minor", "--issue", "9"], "tag 'v0.4.0' already exists");
    git(&case.work(), &["tag", "-d", "v0.4.0"]);

    git(&case.work(), &["branch", "chore/9"]);
    refused(
        &["minor", "--issue", "9"],
        "branch 'chore/9' already exists locally",
    );
    git(&case.work(), &["push", "--quiet", "origin", "chore/9"]);
    git(&case.work(), &["branch", "-D", "chore/9"]);
    refused(
        &["minor", "--issue", "9"],
        "branch 'chore/9' already exists on origin",
    );

    case.put("stray.txt", "x");
    let dirty = case.run(&["minor", "--issue", "10"]);
    assert!(dirty.stderr.contains("not clean"), "{}", dirty.stderr);
    std::fs::remove_file(case.work().join("stray.txt")).expect("rm");

    git(
        &case.work(),
        &["commit", "--quiet", "--allow-empty", "-m", "local"],
    );
    refused(&["minor", "--issue", "10"], "is not at origin/main");
}

#[test]
fn the_changelog_is_checked_before_anything_changes() {
    let empty = CHANGELOG.replace("### Added\n\n- a thing (#2, #3)\n", "<!-- nothing -->\n");
    let case = Case::new("empty", RELEASE, "0.3.0", &empty);
    let run = case.run(&["minor", "--issue", "9"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("CHANGELOG.md Unreleased is empty"),
        "{}",
        run.stderr
    );
    assert_eq!(case.read("package.json").matches("0.3.0").count(), 1);

    let missing = RELEASE.replace("file = \"CHANGELOG.md\"", "file = \"NEWS.md\"");
    let case = Case::new("missing", &missing, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--issue", "9"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("cannot read"), "{}", run.stderr);
}

#[test]
fn a_failing_verify_command_rolls_back() {
    let release = format!("{RELEASE}\n[release.bump]\nverify = [\"true\", \"exit 4\"]\n");
    let case = Case::new("verify", &release, "0.3.0", CHANGELOG);
    let start = case.head();
    let run = case.run(&["minor", "--issue", "9"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("`exit 4` failed"), "{}", run.stderr);
    assert!(run.stderr.contains("back on 'main'"), "{}", run.stderr);
    assert_eq!(
        (case.head(), case.branch(), case.status()),
        (start, "main".into(), String::new())
    );
    assert!(!case.has_branch("chore/9"));
    assert!(!case.origin_has_branch("chore/9"));
}

#[test]
fn a_file_the_bump_does_not_commit_fails_and_rolls_back() {
    let release = RELEASE.replace(
        "cp package.json app.lock\", file = \"app.lock\"",
        "cp package.json app.lock && echo x > other.txt\", file = \"app.lock\"",
    );
    let case = Case::new("other", &release, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--issue", "9"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("does not commit: other.txt"),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("lock.file"), "{}", run.stderr);
    assert_eq!(
        case.status(),
        "?? other.txt",
        "tracked files are restored, untracked ones kept"
    );
    assert_eq!(case.read("CHANGELOG.md"), CHANGELOG);
}

#[test]
fn verify_makes_the_push_skip_the_hook_and_templates_without_issue_need_none() {
    let release = format!(
        "{RELEASE}\n[release.bump]\nbranch = \"release/{{version}}\"\ntitle = \"Release {{version}}\"\nbody = \"From {{previous}} to {{tag}}\"\nverify = [\"true\"]\n"
    );
    let case = Case::new("hook", &release, "0.3.0", CHANGELOG);
    let hook = case.work().join(".git/hooks/pre-push");
    std::fs::write(&hook, "#!/bin/sh\nexit 1\n").expect("hook");
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    let run = case.run(&["major", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(case.origin_has_branch("release/1.0.0"));
    assert!(
        case.gh_log()
            .contains("--title\nRelease 1.0.0\n--body\nFrom 0.3.0 to v1.0.0\n")
    );
}

#[test]
fn push_and_pull_request_failures_are_reported_with_retry_commands() {
    let case = Case::new("push", RELEASE, "0.3.0", CHANGELOG);
    git(
        &case.work(),
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            "/nonexistent/repo.git",
        ],
    );
    let run = case.run(&["minor", "--issue", "9", "--date", "2026-12-05"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr
            .contains("git push of chore/9 failed; no pull request was opened"),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("retry with: git push -u origin chore/9 && gh pr create --base main --head chore/9 --title 'chore: bump version to 0.4.0 (#9)'"), "{}", run.stderr);
    assert_eq!(
        case.branch(),
        "chore/9",
        "the bump commit is kept for the retry"
    );

    let case = Case::new("pr", RELEASE, "0.3.0", CHANGELOG);
    let run = case.run_with(&["minor", "--issue", "9"], &[("GH_PR_FAIL", "1")]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr
            .contains("chore/9 was pushed, but opening the pull request failed"),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("pr create refused"), "{}", run.stderr);
    assert!(
        run.stderr.contains("git push origin --delete chore/9"),
        "{}",
        run.stderr
    );
    assert!(case.origin_has_branch("chore/9"));
}

#[test]
fn base_starts_a_bump_from_a_maintenance_branch() {
    let case = Case::new("base", RELEASE, "0.3.0", CHANGELOG);
    git(&case.work(), &["switch", "--quiet", "-c", "release/v0.3"]);
    git(
        &case.work(),
        &["push", "--quiet", "-u", "origin", "release/v0.3"],
    );
    let run = case.run(&["patch", "--issue", "9", "--base", "release/v0.3"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        case.gh_log()
            .contains("--base\nrelease/v0.3\n--head\nchore/9-v0.3\n")
    );
    assert_eq!(case.branch(), "chore/9-v0.3");
}

#[test]
fn an_explicit_branch_template_is_not_suffixed_on_a_maintenance_base() {
    let release = format!("{RELEASE}\n[release.bump]\nbranch = \"bump/{{version}}\"\n");
    let case = Case::new("explicit", &release, "0.3.0", CHANGELOG);
    git(&case.work(), &["switch", "--quiet", "-c", "release/v0.3"]);
    git(
        &case.work(),
        &["push", "--quiet", "-u", "origin", "release/v0.3"],
    );
    let run = case.run(&["patch", "--issue", "9", "--base", "release/v0.3"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(case.branch(), "bump/0.3.1");
}

/// `main` stays checked out in the case's own work tree; the bump runs in a linked worktree.
fn linked(case: &Case, name: &str, args: &[&str]) -> PathBuf {
    let dir = case.root.join(name);
    // `args` end with the commit-ish; the path goes before it.
    let (commit, flags) = args.split_last().expect("a commit-ish");
    let mut add = vec!["worktree", "add", "--quiet"];
    add.extend(flags);
    add.push(path(&dir));
    add.push(commit);
    git(&case.work(), &add);
    dir
}

fn bump_in(case: &Case, dir: &Path, words: &[&str]) -> Run {
    let output_file = case.root.join("output");
    std::fs::write(&output_file, "").expect("output file");
    let search = format!(
        "{}:{}",
        path(&case.root.join("bin")),
        std::env::var("PATH").unwrap_or_default()
    );
    let Output { status, stderr, .. } = Command::new(env!("CARGO_BIN_EXE_tools"))
        .args(["release", "bump"])
        .args(words)
        .current_dir(dir)
        .envs(git_env())
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .env("PATH", search)
        .env("GH_LOG", case.root.join("gh.log"))
        .env("GITHUB_REPOSITORY", "o/n")
        .env("GITHUB_ACTIONS", "true")
        .env("GITHUB_OUTPUT", &output_file)
        .output()
        .expect("runs tools");
    Run {
        code: status.code().expect("exit code"),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        output: std::fs::read_to_string(&output_file).expect("output file"),
    }
}

#[test]
fn a_bump_runs_from_the_bump_branch_worktree_while_main_is_checked_out_elsewhere() {
    let case = Case::new("linked", RELEASE, "0.3.0", CHANGELOG);
    let start = case.head();
    let dir = linked(&case, "chore-9", &["-b", "chore/9", "origin/main"]);
    let run = bump_in(
        &case,
        &dir,
        &["minor", "--issue", "9", "--date", "2026-12-05"],
    );
    assert_eq!(run.code, 0, "{run:?}");
    assert!(run.output.contains("branch=chore/9\n"), "{run:?}");
    assert_eq!(capture(&dir, &["branch", "--show-current"]), "chore/9");
    assert_eq!(capture(&dir, &["rev-parse", "HEAD~1"]), start);
    assert_eq!(capture(&dir, &["status", "--porcelain"]), "");
    assert_eq!(case.branch(), "main", "the main worktree is untouched");
    assert_eq!(case.head(), start);
    assert!(case.origin_has_branch("chore/9"));
    assert!(case.gh_log().contains("--head\nchore/9\n"));
}

#[test]
fn a_bump_runs_from_a_detached_head_at_origin_main() {
    let case = Case::new("detached", RELEASE, "0.3.0", CHANGELOG);
    let start = case.head();
    let dir = linked(&case, "detached", &["--detach", "origin/main"]);
    let run = bump_in(
        &case,
        &dir,
        &["minor", "--issue", "9", "--date", "2026-12-05"],
    );
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(capture(&dir, &["branch", "--show-current"]), "chore/9");
    assert_eq!(capture(&dir, &["rev-parse", "HEAD~1"]), start);
    assert!(case.origin_has_branch("chore/9"));
}

#[test]
fn a_dry_run_names_the_starting_point() {
    let case = Case::new("describe", RELEASE, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--issue", "9", "--dry-run"]);
    assert!(run.stderr.contains("Start:   'main' at "), "{}", run.stderr);
    let dir = linked(&case, "chore-9", &["-b", "chore/9", "origin/main"]);
    let run = bump_in(&case, &dir, &["minor", "--issue", "9", "--dry-run"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.stderr
            .contains("Start:   the bump branch 'chore/9' at "),
        "{}",
        run.stderr
    );
    assert_eq!(capture(&dir, &["status", "--porcelain"]), "");
}

#[test]
fn starting_points_that_are_not_origin_base_are_refused_unchanged() {
    let case = Case::new("refused", RELEASE, "0.3.0", CHANGELOG);
    // A bump branch with a commit of its own.
    let own = linked(&case, "own", &["-b", "chore/9", "origin/main"]);
    git(&own, &["commit", "--quiet", "--allow-empty", "-m", "mine"]);
    let before = capture(&own, &["rev-parse", "HEAD"]);
    let run = bump_in(&case, &own, &["minor", "--issue", "9"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("'chore/9' is not at origin/main"),
        "{}",
        run.stderr
    );
    assert_eq!(capture(&own, &["rev-parse", "HEAD"]), before);
    assert!(!case.origin_has_branch("chore/9"));

    // A detached HEAD that moved.
    let moved = linked(&case, "moved", &["--detach", "origin/main"]);
    git(
        &moved,
        &["commit", "--quiet", "--allow-empty", "-m", "moved"],
    );
    let run = bump_in(&case, &moved, &["minor", "--issue", "9"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr
            .contains("the detached HEAD is not at origin/main"),
        "{}",
        run.stderr
    );

    // Another branch, and the bump branch of another issue.
    let other = linked(&case, "other", &["-b", "feat/1", "origin/main"]);
    let run = bump_in(&case, &other, &["minor", "--issue", "9"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr
            .contains("starts from the 'main' branch, the bump branch 'chore/9'")
            && run.stderr.contains("currently on 'feat/1'"),
        "{}",
        run.stderr
    );

    // A dirty bump branch.
    let dirty = linked(&case, "dirty", &["-b", "chore/10", "origin/main"]);
    std::fs::write(dirty.join("stray.txt"), "x").expect("stray");
    let run = bump_in(&case, &dirty, &["minor", "--issue", "10"]);
    assert!(run.stderr.contains("not clean"), "{}", run.stderr);
}

#[test]
fn a_detached_start_refuses_an_existing_bump_branch_and_a_pushed_branch_must_be_at_the_base() {
    let case = Case::new("collide", RELEASE, "0.3.0", CHANGELOG);
    git(&case.work(), &["branch", "chore/9"]);
    let dir = linked(&case, "detached", &["--detach", "origin/main"]);
    let run = bump_in(&case, &dir, &["minor", "--issue", "9"]);
    assert!(
        run.stderr
            .contains("branch 'chore/9' already exists locally"),
        "{}",
        run.stderr
    );

    // The bump branch pushed at origin/main is accepted; pushed elsewhere it is refused.
    let at_base = linked(&case, "at-base", &["-b", "chore/10", "origin/main"]);
    git(&at_base, &["push", "--quiet", "origin", "chore/10"]);
    let run = bump_in(
        &case,
        &at_base,
        &["minor", "--issue", "10", "--date", "2026-12-05"],
    );
    assert_eq!(run.code, 0, "{run:?}");

    let ahead = linked(&case, "ahead", &["-b", "chore/11", "origin/main"]);
    git(&ahead, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
    git(&ahead, &["push", "--quiet", "origin", "chore/11"]);
    git(&ahead, &["reset", "--quiet", "--hard", "origin/main"]);
    let run = bump_in(&case, &ahead, &["minor", "--issue", "11"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr
            .contains("branch 'chore/11' already exists on origin"),
        "{}",
        run.stderr
    );
}

#[test]
fn a_failure_rolls_back_to_the_bump_branch_or_the_detached_head() {
    let release = format!("{RELEASE}\n[release.bump]\nverify = [\"exit 4\"]\n");
    let case = Case::new("rollback", &release, "0.3.0", CHANGELOG);
    let start = case.head();

    let dir = linked(&case, "chore-9", &["-b", "chore/9", "origin/main"]);
    let run = bump_in(&case, &dir, &["minor", "--issue", "9"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr
            .contains("back on 'chore/9' at its starting commit"),
        "{}",
        run.stderr
    );
    assert_eq!(capture(&dir, &["branch", "--show-current"]), "chore/9");
    assert_eq!(capture(&dir, &["rev-parse", "HEAD"]), start);
    assert_eq!(capture(&dir, &["status", "--porcelain"]), "");
    assert!(!case.origin_has_branch("chore/9"));

    let detached = linked(&case, "detached", &["--detach", "origin/main"]);
    let run = bump_in(&case, &detached, &["minor", "--issue", "8"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr
            .contains("back on the detached HEAD it started on"),
        "{}",
        run.stderr
    );
    assert_eq!(capture(&detached, &["branch", "--show-current"]), "");
    assert_eq!(capture(&detached, &["rev-parse", "HEAD"]), start);
    assert_eq!(capture(&detached, &["status", "--porcelain"]), "");
    assert!(!case.has_branch("chore/8"));
}

#[test]
fn the_retry_and_discard_hints_match_the_starting_point() {
    let case = Case::new("hints", RELEASE, "0.3.0", CHANGELOG);
    git(
        &case.work(),
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            "/nonexistent/repo.git",
        ],
    );
    let start = case.head();
    let dir = linked(&case, "chore-9", &["-b", "chore/9", "origin/main"]);
    let run = bump_in(&case, &dir, &["minor", "--issue", "9"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains(&format!(
            "or discard the bump with: git reset --hard {start}"
        )),
        "{}",
        run.stderr
    );
    let detached = linked(&case, "detached", &["--detach", "origin/main"]);
    let run = bump_in(&case, &detached, &["minor", "--issue", "8"]);
    assert!(
        run.stderr.contains(&format!(
            "or discard the bump with: git switch --detach {start} && git branch -D chore/8"
        )),
        "{}",
        run.stderr
    );
    let run = case.run(&["minor", "--issue", "7"]);
    assert!(
        run.stderr
            .contains("or discard the bump with: git switch main && git branch -D chore/7"),
        "{}",
        run.stderr
    );
}

#[test]
fn without_a_changelog_or_lock_only_the_manifest_is_committed() {
    let release =
        "[release.version]\nfile = \"package.json\"\nformat = \"json\"\nkey = \"version\"\n";
    let case = Case::new("bare", release, "1.2.3", "not a changelog\n");
    let run = case.run(&["1.3.0", "--issue", "9"]);
    assert_eq!(run.code, 0, "{run:?}");
    let files = capture(
        &case.work(),
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"],
    );
    assert_eq!(files, "package.json");
}

#[test]
fn release_candidates_are_started_and_finished() {
    let case = Case::new("rc", RELEASE, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--rc", "--issue", "9", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.output
            .starts_with("version=0.4.0-rc.1\nprevious=0.3.0\ntag=v0.4.0-rc.1\n"),
        "{}",
        run.output
    );
    assert!(
        case.read("CHANGELOG.md")
            .contains("## [0.4.0-rc.1] - 2026-12-05")
    );

    let rc = "# Changelog\n\n## [Unreleased]\n\n### Fixed\n\n- b (#4)\n\n## [0.4.0-rc.1] - 2026-12-01\n\n### Added\n\n- a thing (#2, #3)\n\n## [0.3.0] - 2026-11-06\n\n- old (#1)\n\n[Unreleased]: https://example.com/r/compare/v0.4.0-rc.1...HEAD\n[0.4.0-rc.1]: https://example.com/r/compare/v0.3.0...v0.4.0-rc.1\n[0.3.0]: https://example.com/r/compare/v0.2.0...v0.3.0\n";
    let case = Case::new("final", RELEASE, "0.4.0-rc.1", rc);
    let refused = case.run(&["patch", "--issue", "9"]);
    assert_eq!(refused.code, 2);
    assert!(
        refused.stderr.contains("is a release candidate"),
        "{}",
        refused.stderr
    );
    let run = case.run(&["final", "--issue", "9", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.output
            .starts_with("version=0.4.0\nprevious=0.4.0-rc.1\ntag=v0.4.0\n"),
        "{}",
        run.output
    );
    assert_eq!(
        case.read("CHANGELOG.md"),
        "# Changelog\n\n## [Unreleased]\n\n## [0.4.0] - 2026-12-05\n\n### Added\n\n- a thing (#2, #3)\n\n### Fixed\n\n- b (#4)\n\n## [0.3.0] - 2026-11-06\n\n- old (#1)\n\n[Unreleased]: https://example.com/r/compare/v0.4.0...HEAD\n[0.4.0]: https://example.com/r/compare/v0.3.0...v0.4.0\n[0.3.0]: https://example.com/r/compare/v0.2.0...v0.3.0\n"
    );
}

const CARGO_RELEASE: &str = "[release.version]\nsource = \"builtin:cargo\"\nlock = { command = \"grep -q '=0.4.0' crates/a/Cargo.toml && cp Cargo.toml app.lock\", file = \"app.lock\" }\n\n[release.changelog]\nfile = \"CHANGELOG.md\"\n";

const CARGO_ROOT: &str = "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/skip\"]\n\n[workspace.package]\nversion = \"0.3.0\"\n\n[workspace.dependencies]\na = { path = \"crates/a\", version = \"=0.3.0\" }\nb = { path = \"crates/b\", version = \"=0.3.0\" }\nforeign = { path = \"crates/foreign\", version = \"=1.2.0\" }\n";

/// A Cargo workspace whose members pin their path dependencies exactly.
fn cargo_case(name: &str, release: &str) -> Case {
    let case = Case::new(name, release, "0.3.0", CHANGELOG);
    case.put("Cargo.toml", CARGO_ROOT);
    for (member, text) in [
        (
            "a",
            "[package]\nname = \"a\"\nversion.workspace = true\n\n[dependencies]\nb = { path = \"../b\", version = \"=0.3.0\" } # keep\n",
        ),
        ("b", "[package]\nname = \"b\"\nversion.workspace = true\n"),
        (
            "skip",
            "[dependencies]\nb = { path = \"../b\", version = \"=0.3.0\" }\n",
        ),
    ] {
        std::fs::create_dir_all(case.work().join("crates").join(member)).expect("dir");
        case.put(&format!("crates/{member}/Cargo.toml"), text);
    }
    git(&case.work(), &["add", "."]);
    git(&case.work(), &["commit", "--quiet", "-m", "workspace"]);
    git(&case.work(), &["push", "--quiet", "origin", "main"]);
    case
}

#[test]
fn a_cargo_bump_moves_the_exact_pins_of_the_workspace_path_dependencies() {
    let case = cargo_case("pins", CARGO_RELEASE);
    let run = case.run(&["minor", "--issue", "90", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    let root = case.read("Cargo.toml");
    assert!(root.contains("version = \"0.4.0\""), "{root}");
    assert!(
        root.contains("a = { path = \"crates/a\", version = \"=0.4.0\" }"),
        "{root}"
    );
    assert!(
        root.contains("b = { path = \"crates/b\", version = \"=0.4.0\" }"),
        "{root}"
    );
    assert!(
        root.contains("version = \"=1.2.0\""),
        "a pin on another version stays"
    );
    assert!(
        case.read("crates/a/Cargo.toml")
            .contains("b = { path = \"../b\", version = \"=0.4.0\" } # keep")
    );
    assert!(
        case.read("crates/skip/Cargo.toml").contains("=0.3.0"),
        "an excluded member is not a workspace member"
    );
    assert!(
        run.stderr.contains("crates/a/Cargo.toml: pinning"),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("foreign \"=1.2.0\""), "{}", run.stderr);
    assert_eq!(case.status(), "");
    let files = capture(
        &case.work(),
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"],
    );
    assert_eq!(
        files,
        "CHANGELOG.md\nCargo.toml\napp.lock\ncrates/a/Cargo.toml"
    );
}

#[test]
fn pins_false_leaves_the_pins_alone() {
    let release = CARGO_RELEASE
        .replace("grep -q '=0.4.0' crates/a/Cargo.toml && ", "")
        .replace("lock = {", "pins = false\nlock = {");
    let case = cargo_case("nopins", &release);
    let run = case.run(&["minor", "--issue", "90", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(case.read("Cargo.toml").contains("version = \"=0.3.0\""));
    assert!(case.read("crates/a/Cargo.toml").contains("=0.3.0"));
}

#[test]
fn an_unsupported_member_pattern_fails_and_rolls_back() {
    let case = cargo_case("pattern", CARGO_RELEASE);
    case.put("Cargo.toml", &CARGO_ROOT.replace("crates/*", "crates/a*"));
    git(&case.work(), &["commit", "--quiet", "-am", "pattern"]);
    git(&case.work(), &["push", "--quiet", "origin", "main"]);
    let run = case.run(&["minor", "--issue", "90"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("`crates/a*` is not supported"),
        "{}",
        run.stderr
    );
    assert_eq!(
        (case.branch(), case.status()),
        ("main".into(), String::new())
    );
}

const ANDROID: &str = "[release.version]\nfile = \"package.json\"\nformat = \"json\"\nkey = \"version\"\nversion_code = { file = \"app/libs.versions.toml\", format = \"toml\", key = \"versions.code\" }\n\n[[release.version.mirrors]]\nfile = \"app/libs.versions.toml\"\nformat = \"toml\"\nkey = \"versions.app\"\n\n[[release.version.mirrors]]\nfile = \"app/meta.json\"\nformat = \"json\"\nkey = \"meta.version\"\n";

const CATALOG: &str = "[versions]\napp = \"0.3.0\" # the app\ncode = 30099\n";

fn android_case(name: &str, catalog: &str) -> Case {
    let case = Case::new(name, ANDROID, "0.3.0", CHANGELOG);
    std::fs::create_dir_all(case.work().join("app")).expect("dir");
    case.put("app/libs.versions.toml", catalog);
    case.put(
        "app/meta.json",
        "{ \"meta\": { \"version\": \"0.3.0\" } }\n",
    );
    git(&case.work(), &["add", "."]);
    git(&case.work(), &["commit", "--quiet", "-m", "android"]);
    git(&case.work(), &["push", "--quiet", "origin", "main"]);
    case
}

#[test]
fn a_bump_writes_every_mirror_and_the_version_code_in_the_same_commit() {
    let case = android_case("android", CATALOG);
    let run = case.run(&["minor", "--issue", "5", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        case.read("app/libs.versions.toml"),
        "[versions]\napp = \"0.4.0\" # the app\ncode = 40099\n"
    );
    assert_eq!(
        case.read("app/meta.json"),
        "{ \"meta\": { \"version\": \"0.4.0\" } }\n"
    );
    let files = capture(
        &case.work(),
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"],
    );
    assert_eq!(files, "app/libs.versions.toml\napp/meta.json\npackage.json");
    assert_eq!(case.status(), "");
}

#[test]
fn a_release_candidate_bump_moves_the_code_below_the_final_release() {
    let case = android_case("android-rc", CATALOG);
    let run = case.run(&["minor", "--rc", "--issue", "5", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(case.read("app/libs.versions.toml").contains("code = 40001"));
}

#[test]
fn a_bump_over_a_drifted_mirror_or_code_is_refused_and_changes_nothing() {
    let drifted = CATALOG.replace("0.3.0", "0.2.0").replace("30099", "20099");
    for dry in [false, true] {
        let case = android_case("android-drift", &drifted);
        let start = case.head();
        let mut words = vec!["minor", "--issue", "5"];
        if dry {
            words.push("--dry-run");
        }
        let run = case.run(&words);
        assert_eq!(run.code, 2, "{run:?}");
        assert!(
            run.stderr.contains("not bumping over out-of-sync targets"),
            "{run:?}"
        );
        assert!(
            run.stderr
                .contains("app/libs.versions.toml (versions.app) is '0.2.0'"),
            "{run:?}"
        );
        assert!(
            run.stderr
                .contains("(versions.code) is 20099 but version 0.3.0 has code 30099"),
            "{run:?}"
        );
        assert_eq!((case.head(), case.status()), (start, String::new()));
        assert!(!case.has_branch("chore/5"));
    }
}

#[test]
fn the_dry_run_lists_the_targets_and_writes_nothing() {
    let case = android_case("android-dry", CATALOG);
    let run = case.run(&["minor", "--issue", "5", "--dry-run"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.stderr.contains("Mirror:  app/meta.json (meta.version)"),
        "{}",
        run.stderr
    );
    assert!(
        run.stderr
            .contains("Code:    app/libs.versions.toml (versions.code) = 40099"),
        "{}",
        run.stderr
    );
    assert_eq!(case.read("app/libs.versions.toml"), CATALOG);
}

#[test]
fn a_new_version_without_a_code_is_refused_before_anything_changes() {
    let case = android_case("android-range", CATALOG);
    let run = case.run(&["0.100.0", "--issue", "5"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("no version code for 0.100.0"),
        "{run:?}"
    );
    assert_eq!(case.status(), "");
}

const WORKFLOW: &str = "jobs:\n  tag:\n    steps:\n      - uses: actions/checkout@v7\n      - name: Tag\n        uses: ./actions/release-tag\n        with:\n          mode: push\n          version: v0.3.0 # pinned\n      - uses: ./actions/release-tag\n        with:\n          version: v0.3.0\n";

fn pins_case(name: &str, workflow: &str) -> Case {
    let release = format!(
        "{RELEASE}\n[[release.bump.pins]]\nfile = \".github/workflows/tag.yml\"\nuses = [\"./actions/release-tag\"]\n"
    );
    let case = Case::new(name, &release, "0.3.0", CHANGELOG);
    std::fs::create_dir_all(case.work().join(".github/workflows")).expect("dir");
    case.put(".github/workflows/tag.yml", workflow);
    git(&case.work(), &["add", "."]);
    git(&case.work(), &["commit", "--quiet", "-m", "workflow"]);
    git(&case.work(), &["push", "--quiet", "origin", "main"]);
    case
}

#[test]
fn the_workflow_pins_move_on_a_second_pull_request_stacked_on_the_bump() {
    let case = pins_case("pins", WORKFLOW);
    let run = case.run(&["minor", "--issue", "90", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        run.output,
        "version=0.4.0\nprevious=0.3.0\ntag=v0.4.0\nbranch=chore/90\npr=https://github.com/o/n/pull/7\npins-pr=https://github.com/o/n/pull/8\n"
    );
    assert_eq!(case.branch(), "chore/90", "back on the bump branch");
    let bump_files = capture(
        &case.work(),
        &[
            "diff-tree",
            "--no-commit-id",
            "--name-only",
            "-r",
            "chore/90",
        ],
    );
    assert!(!bump_files.contains("workflows"), "{bump_files}");
    let pins_files = capture(
        &case.work(),
        &[
            "diff-tree",
            "--no-commit-id",
            "--name-only",
            "-r",
            "chore/90-pins",
        ],
    );
    assert_eq!(pins_files, ".github/workflows/tag.yml");
    assert_eq!(
        capture(
            &case.work(),
            &["show", "chore/90-pins:.github/workflows/tag.yml"]
        ),
        WORKFLOW.replace("v0.3.0", "v0.4.0").trim_end()
    );
    assert_eq!(
        capture(&case.work(), &["rev-parse", "chore/90-pins~1"]),
        capture(&case.work(), &["rev-parse", "chore/90"])
    );
    let log = case.gh_log();
    assert!(
        log.contains("stack\ninit\nchore/90\nchore/90-pins\n--end--"),
        "{log}"
    );
    assert!(
        log.contains("stack\nsubmit\n--auto\n--open\n--end--"),
        "{log}"
    );
    assert!(
        log.contains("pr\nedit\nchore/90-pins\n--title\nchore: pin release workflows to v0.4.0 (#90)\n--body\n"),
        "{log}"
    );
}

#[test]
fn the_pins_pull_request_not_the_bump_closes_the_issue() {
    // The last step of a release is merging the pins, so only that one may close the issue.
    for (name, words, on_pins) in [
        ("closes-final", &["minor"][..], "Closes #90"),
        ("closes-rc", &["minor", "--rc"], "Refs #90"),
    ] {
        let case = pins_case(name, WORKFLOW);
        let mut words = words.to_vec();
        words.extend(["--issue", "90", "--date", "2026-12-05"]);
        let run = case.run(&words);
        assert_eq!(run.code, 0, "{run:?}");
        let message = |branch| capture(&case.work(), &["log", "-1", "--format=%B", branch]);
        let bump = message("chore/90");
        assert!(bump.ends_with("\n\nRefs #90"), "{bump}");
        let pins = message("chore/90-pins");
        assert!(pins.ends_with(&format!("\n\n{on_pins}")), "{pins}");
        let log = case.gh_log();
        assert!(log.contains(&format!("\n\n{on_pins}\n--end--")), "{log}");
    }
}

#[test]
fn declared_pins_need_gh_stack_and_a_workflow_with_a_site() {
    let case = pins_case("nostack", WORKFLOW);
    let start = case.head();
    let run = case.run_with(&["minor", "--issue", "90"], &[("GH_STACK_EXIT", "1")]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("gh extension install github/gh-stack"),
        "{}",
        run.stderr
    );
    assert_eq!(case.head(), start);
    assert!(!case.has_branch("chore/90"));

    let bare = pins_case("nosite", "jobs: {}\n");
    let run = bare.run(&["minor", "--issue", "90"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr
            .contains("no step with `uses` ./actions/release-tag"),
        "{}",
        run.stderr
    );
    assert!(!bare.has_branch("chore/90"));
}

#[test]
fn a_bump_over_disagreeing_pins_is_refused_and_the_dry_run_lists_the_sites() {
    let mixed = pins_case("mixed", &WORKFLOW.replacen("v0.3.0", "v0.2.0", 1));
    let run = mixed.run(&["minor", "--issue", "90"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("the workflow pins disagree"),
        "{}",
        run.stderr
    );
    assert!(!mixed.has_branch("chore/90"));

    let case = pins_case("pins-dry", WORKFLOW);
    let run = case.run(&["minor", "--issue", "90", "--dry-run"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(case.branch(), "main");
    assert_eq!(case.read(".github/workflows/tag.yml"), WORKFLOW);
}

const SECURITY: &str =
    "\n[[release.changelog.required_sections]]\nheading = \"Security status\"\nuntil = \"1.0.0\"\n";

#[test]
fn a_bump_is_refused_before_anything_changes_when_the_release_lacks_a_required_section() {
    let release = format!("{RELEASE}{SECURITY}");
    let case = Case::new("required", &release, "0.3.0", CHANGELOG);
    let start = case.head();
    for words in [
        &["minor", "--issue", "9"][..],
        &["minor", "--issue", "9", "--dry-run"][..],
    ] {
        let run = case.run(words);
        assert_eq!(run.code, 1, "{run:?}");
        assert!(
            run.stderr.contains("has no 'Security status' heading"),
            "{}",
            run.stderr
        );
        assert_eq!(
            (case.head(), case.branch(), case.status()),
            (start.clone(), "main".into(), String::new())
        );
        assert_eq!(case.read("CHANGELOG.md"), CHANGELOG);
        assert!(!case.has_branch("chore/9"));
    }
}

#[test]
fn a_bump_passes_when_unreleased_holds_the_section_or_the_rule_has_ended() {
    let release = format!("{RELEASE}{SECURITY}");
    let with = CHANGELOG.replace(
        "### Added\n",
        "### Security status\n\nnothing known\n\n### Added\n",
    );
    let case = Case::new("required-ok", &release, "0.3.0", &with);
    let run = case.run(&["minor", "--issue", "9", "--dry-run"]);
    assert_eq!(run.code, 0, "{run:?}");
    let case = Case::new("required-ended", &release, "0.3.0", CHANGELOG);
    let run = case.run(&["major", "--issue", "9", "--dry-run"]);
    assert_eq!(run.code, 0, "{run:?}");
}

const MILESTONES: &str = "\n[github.milestones]\nitems = [\n    { title = \"v0.3.0\", description = \"three\", state = \"closed\" }, # shipped\n    { title = \"v0.4.0\", description = \"four\" },\n]\n";

/// A live milestone reply: `title` with one open issue and one open pull request.
fn open_milestone(title: &str) -> String {
    format!(
        "{{\"data\":{{\"repository\":{{\"milestones\":{{\"pageInfo\":{{\"hasNextPage\":false,\"endCursor\":null}},\"nodes\":[{{\"number\":3,\"title\":\"{title}\",\"description\":\"\",\"state\":\"OPEN\",\"issues\":{{\"totalCount\":1,\"nodes\":[{{\"number\":12,\"title\":\"Fix it\"}}]}},\"pullRequests\":{{\"totalCount\":1,\"nodes\":[{{\"number\":13,\"title\":\"Fixes it\"}}]}}}}]}}}}}}}}"
    )
}

fn milestone_case(name: &str, milestones: &str) -> Case {
    Case::new(name, &format!("{RELEASE}{milestones}"), "0.3.0", CHANGELOG)
}

#[test]
fn a_final_bump_closes_the_milestone_in_the_bump_commit() {
    let case = milestone_case("close", MILESTONES);
    let run = case.run(&["minor", "--issue", "90", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(run.stderr.contains("closing milestone v0.4.0"), "{run:?}");
    assert!(
        case.read("tools.toml")
            .contains("{ title = \"v0.4.0\", description = \"four\", state = \"closed\" },"),
        "{}",
        case.read("tools.toml")
    );
    assert!(case.read("tools.toml").contains("state = \"closed\" }"));
    assert!(case.read("tools.toml").contains("# shipped"));
    let files = capture(
        &case.work(),
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"],
    );
    assert_eq!(files, "CHANGELOG.md\napp.lock\npackage.json\ntools.toml");
    assert_eq!(case.status(), "");
}

#[test]
fn a_bump_is_refused_while_the_milestone_has_open_items() {
    let case = milestone_case("open", MILESTONES);
    let before = case.head();
    let reply = open_milestone("v0.4.0");
    let run = case.run_with(
        &["minor", "--issue", "90"],
        &[("GH_MILESTONES", reply.as_str())],
    );
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("milestone v0.4.0 still has open items")
            && run.stderr.contains("#12 Fix it")
            && run.stderr.contains("#13 Fixes it"),
        "{}",
        run.stderr
    );
    assert_eq!(case.head(), before);
    assert_eq!(case.status(), "");
    assert!(!case.origin_has_branch("chore/90"));
    let dry = case.run_with(
        &["minor", "--issue", "90", "--dry-run"],
        &[("GH_MILESTONES", reply.as_str())],
    );
    assert_eq!(dry.code, 2, "a dry run refuses the same: {dry:?}");
}

#[test]
fn a_dry_run_names_the_milestone_it_would_close() {
    let case = milestone_case("dry", MILESTONES);
    let run = case.run(&["minor", "--issue", "90", "--dry-run"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(run.stderr.contains("Milestone: "), "{}", run.stderr);
    assert!(
        run.stderr.contains("closing milestone v0.4.0"),
        "{}",
        run.stderr
    );
    assert_eq!(case.read("tools.toml").matches("closed").count(), 1);
}

#[test]
fn a_release_candidate_changes_no_milestone_and_only_warns() {
    let case = milestone_case("rc-milestone", MILESTONES);
    let reply = open_milestone("v0.4.0");
    let run = case.run_with(
        &["minor", "--rc", "--issue", "90", "--date", "2026-12-05"],
        &[("GH_MILESTONES", reply.as_str())],
    );
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.stderr.contains("still has open items"),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("#12 Fix it"), "{}", run.stderr);
    assert_eq!(case.read("tools.toml").matches("closed").count(), 1);
    let files = capture(
        &case.work(),
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"],
    );
    assert_eq!(files, "CHANGELOG.md\napp.lock\npackage.json");
}

#[test]
fn a_missing_entry_is_an_error_but_a_missing_table_is_a_notice() {
    let case = milestone_case(
        "no-entry",
        "\n[github.milestones]\nitems = [\n    { title = \"v0.3.0\", state = \"closed\" },\n]\n",
    );
    let run = case.run(&["minor", "--issue", "90"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("no item titled 'v0.4.0'"),
        "{}",
        run.stderr
    );
    assert_eq!(case.status(), "");

    let case = Case::new("no-table", RELEASE, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--issue", "90", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.stderr.contains("no milestone is closed"),
        "{}",
        run.stderr
    );
}

#[test]
fn a_failing_milestone_lookup_refuses_the_bump() {
    let case = milestone_case("lookup", MILESTONES);
    let run = case.run_with(&["minor", "--issue", "90"], &[("GH_GRAPHQL_FAIL", "1")]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("cannot check the milestone v0.4.0"),
        "{}",
        run.stderr
    );
    assert_eq!(case.status(), "");
}

#[test]
fn an_already_closed_entry_is_left_as_it_is() {
    let case = milestone_case(
        "closed",
        "\n[github.milestones]\nitems = [\n    { title = \"v0.4.0\", state = \"closed\" },\n]\n",
    );
    let run = case.run(&["minor", "--issue", "90", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(run.stderr.contains("already closed"), "{}", run.stderr);
    let files = capture(
        &case.work(),
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"],
    );
    assert_eq!(files, "CHANGELOG.md\napp.lock\npackage.json");
}

/// A live milestone reply whose open issues are `numbers`, no pull request.
fn milestone_with_issues(title: &str, numbers: &[u64]) -> String {
    let nodes: Vec<String> = numbers
        .iter()
        .map(|number| format!("{{\"number\":{number},\"title\":\"Issue {number}\"}}"))
        .collect();
    format!(
        "{{\"data\":{{\"repository\":{{\"milestones\":{{\"pageInfo\":{{\"hasNextPage\":false,\"endCursor\":null}},\"nodes\":[{{\"number\":3,\"title\":\"{title}\",\"description\":\"\",\"state\":\"OPEN\",\"issues\":{{\"totalCount\":{},\"nodes\":[{}]}},\"pullRequests\":{{\"totalCount\":0,\"nodes\":[]}}}}]}}}}}}}}",
        numbers.len(),
        nodes.join(",")
    )
}

#[test]
fn the_bumps_own_issue_does_not_count_as_an_open_item_of_the_milestone() {
    let case = milestone_case("own-issue", MILESTONES);
    let alone = milestone_with_issues("v0.4.0", &[90]);
    let run = case.run_with(
        &["minor", "--issue", "90", "--date", "2026-12-05"],
        &[("GH_MILESTONES", alone.as_str())],
    );
    assert_eq!(run.code, 0, "the only open item is the bump issue: {run:?}");

    let case = milestone_case("own-and-other", MILESTONES);
    let before = case.head();
    let both = milestone_with_issues("v0.4.0", &[90, 12]);
    let run = case.run_with(
        &["minor", "--issue", "90"],
        &[("GH_MILESTONES", both.as_str())],
    );
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("#12 Issue 12") && !run.stderr.contains("#90 Issue 90"),
        "{}",
        run.stderr
    );
    assert_eq!(case.head(), before);
}

#[test]
fn a_candidate_does_not_warn_about_its_own_issue() {
    let case = milestone_case("own-rc", MILESTONES);
    let alone = milestone_with_issues("v0.4.0", &[90]);
    let run = case.run_with(
        &["minor", "--rc", "--issue", "90", "--date", "2026-12-05"],
        &[("GH_MILESTONES", alone.as_str())],
    );
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        !run.stderr.contains("still has open items"),
        "{}",
        run.stderr
    );
}

#[test]
fn a_candidates_default_body_refers_to_the_shared_issue_and_a_final_closes_it() {
    let case = Case::new("refs", RELEASE, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--rc", "--issue", "90", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    let message = capture(&case.work(), &["log", "-1", "--format=%B"]);
    assert!(message.ends_with("\n\nRefs #90"), "{message}");
    assert!(case.gh_log().contains("\n\nRefs #90\n--end--"));

    let case = Case::new("closes", RELEASE, "0.4.0-rc.1", CHANGELOG);
    let run = case.run(&["final", "--issue", "90", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    let message = capture(&case.work(), &["log", "-1", "--format=%B"]);
    assert!(message.ends_with("\n\nCloses #90"), "{message}");
}

#[test]
fn a_custom_body_can_adopt_the_closes_placeholder() {
    let release =
        format!("{RELEASE}\n[release.bump]\nbody = \"Bump {{version}}. {{closes}} #{{issue}}\"\n");
    let case = Case::new("closes-custom", &release, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--rc", "--issue", "90", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        capture(&case.work(), &["log", "-1", "--format=%B"]).ends_with("Bump 0.4.0-rc.1. Refs #90"),
    );
}

const ARCH_RELEASE: &str = "\n[[release.arch.packages]]\nfile = \"arch/app/PKGBUILD\"\n[release.arch.packages.sums]\nsha256sums = { url = \"https://h/{tag}.tar.gz\" }\n\n[[release.arch.packages]]\nfile = \"arch/app-git/PKGBUILD\"\nkind = \"git\"\n";

const PKGBUILD: &str = "pkgname=app\npkgver=0.3.0\npkgrel=4\nsha256sums=('abc')\n";
const PKGBUILD_GIT: &str = "pkgname=app-git\npkgver=r1\npkgrel=2\n";

fn arch_case(name: &str, pkgbuild: &str, version: &str, changelog: &str) -> Case {
    let case = Case::new(
        name,
        &format!("{RELEASE}{ARCH_RELEASE}"),
        version,
        changelog,
    );
    for (dir, text) in [("app", pkgbuild), ("app-git", PKGBUILD_GIT)] {
        std::fs::create_dir_all(case.work().join("arch").join(dir)).expect("dir");
        case.put(&format!("arch/{dir}/PKGBUILD"), text);
    }
    git(&case.work(), &["add", "."]);
    git(&case.work(), &["commit", "--quiet", "-m", "arch"]);
    git(&case.work(), &["push", "--quiet", "origin", "main"]);
    case
}

#[test]
fn a_final_bump_points_the_release_pkgbuilds_at_the_new_version_in_the_same_commit() {
    let case = arch_case("arch", PKGBUILD, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--issue", "5", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        case.read("arch/app/PKGBUILD"),
        "pkgname=app\npkgver=0.4.0\npkgrel=1\nsha256sums=('abc')\n",
        "pkgver and pkgrel change, the checksums stay for `arch update`"
    );
    assert_eq!(case.read("arch/app-git/PKGBUILD"), PKGBUILD_GIT);
    let files = capture(
        &case.work(),
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"],
    );
    assert_eq!(
        files,
        "CHANGELOG.md\napp.lock\narch/app/PKGBUILD\npackage.json"
    );
    assert_eq!(case.status(), "");
}

#[test]
fn a_release_candidate_bump_leaves_the_pkgbuilds_alone() {
    let case = arch_case("arch-rc", PKGBUILD, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--rc", "--issue", "5", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(case.read("arch/app/PKGBUILD"), PKGBUILD);
    let files = capture(
        &case.work(),
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"],
    );
    assert_eq!(files, "CHANGELOG.md\napp.lock\npackage.json");
}

#[test]
fn an_unchanged_pkgbuild_is_not_committed_and_a_lagging_one_is_rewritten() {
    let at_target = "pkgname=app\npkgver=0.4.0\npkgrel=1\n";
    let case = arch_case("arch-same", at_target, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--issue", "5", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    let files = capture(
        &case.work(),
        &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"],
    );
    assert_eq!(files, "CHANGELOG.md\napp.lock\npackage.json");
    let lagging = "pkgname=app\npkgver=0.1.0\npkgrel=3\n";
    let case = arch_case("arch-lag", lagging, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--issue", "5", "--date", "2026-12-05"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        case.read("arch/app/PKGBUILD"),
        "pkgname=app\npkgver=0.4.0\npkgrel=1\n"
    );
}

#[test]
fn a_pkgbuild_the_bump_cannot_rewrite_refuses_it_before_anything_changes() {
    let case = arch_case(
        "arch-bad",
        "pkgname=app\npkgver=0.3.0\n",
        "0.3.0",
        CHANGELOG,
    );
    let start = case.head();
    let run = case.run(&["minor", "--issue", "5", "--date", "2026-12-05"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("arch/app/PKGBUILD"), "{}", run.stderr);
    assert!(run.stderr.contains("pkgrel"), "{}", run.stderr);
    assert_eq!(case.head(), start);
    assert_eq!(case.status(), "");
    assert!(case.read("package.json").contains("\"version\": \"0.3.0\""));
}

#[test]
fn the_dry_run_lists_the_pkgbuilds_and_writes_nothing() {
    let case = arch_case("arch-dry", PKGBUILD, "0.3.0", CHANGELOG);
    let run = case.run(&["minor", "--issue", "5", "--dry-run"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.stderr
            .contains("Arch:    arch/app/PKGBUILD -> pkgver 0.4.0, pkgrel 1"),
        "{}",
        run.stderr
    );
    assert!(!run.stderr.contains("app-git"), "{}", run.stderr);
    assert_eq!(case.read("arch/app/PKGBUILD"), PKGBUILD);
    let rc = case.run(&["minor", "--rc", "--issue", "5", "--dry-run"]);
    assert!(
        rc.stderr.contains("unchanged (a release candidate"),
        "{}",
        rc.stderr
    );
}
