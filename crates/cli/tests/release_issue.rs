//! `tools release issue`: the command line, and runs of the binary against throwaway repositories
//! (a bare `origin`, a clone holding `tools.toml` and a manifest, and a fake `gh` on the `PATH`
//! that logs its calls, request bodies included, and answers from environment variables).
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
fn issue_takes_a_target_and_its_options() {
    let parsed = arguments(&[
        "issue",
        "minor",
        "--rc",
        "--base",
        "release/v0.3",
        "--parent",
        "4",
        "--dry-run",
    ]);
    let issue = parsed.issue().expect("the issue verb");
    assert_eq!(issue.target(), "minor");
    assert_eq!(issue.base(), Some("release/v0.3"));
    assert_eq!(issue.parent(), Some("4"));
    assert!(issue.rc() && issue.dry_run());
    let plain = arguments(&["issue", "final"]);
    let issue = plain.issue().expect("the issue verb");
    assert_eq!(
        (issue.base(), issue.parent(), issue.rc(), issue.dry_run()),
        (None, None, false, false)
    );
    assert!(arguments(&["check"]).issue().is_none());
    assert!(parse(["tools", "release", "issue"].map(str::to_owned)).is_err());
}

const GH: &str = r#"#!/bin/sh
body=""
items="$GH_ITEMS"
if [ -z "$items" ]; then items='{"data":{"repository":{"issue":{"projectItems":{"nodes":[]}}}}}'; fi
parent="$GH_PARENT"
if [ -z "$parent" ]; then parent='{"id":70,"node_id":"I_7","number":7,"title":"parent","state":"open"}'; fi
case " $* " in *" --input "*) body=$(cat) ;; esac
{ printf '%s\n' "$@"; [ -n "$body" ] && printf 'BODY=%s\n' "$body"; printf -- '--end--\n'; } >> "$GH_LOG"
case "$*" in
  "auth status") exit "${GH_AUTH_EXIT:-0}" ;;
  *"--slurp"*) printf '%s' "${GH_ISSUES:-[[]]}" ;;
  *"sub_issues"*)
    if [ -n "$GH_LINK_FAIL" ]; then echo "link refused" >&2; exit 1; fi
    echo '{}' ;;
  *"-X POST repos/o/n/issues --input"*)
    if [ -n "$GH_CREATE_FAIL" ]; then echo "create refused" >&2; exit 1; fi
    echo '{"id":900,"node_id":"I_900","number":50,"title":"t","html_url":"https://github.com/o/n/issues/50"}' ;;
  *"/labels --input"*|*"-X PATCH"*) echo '{}' ;;
  "api repos/o/n/issues/"*)
    if [ -n "$GH_PARENT_MISSING" ]; then echo "HTTP 404: Not Found" >&2; exit 1; fi
    printf '%s' "$parent" ;;
  "api graphql"*)
    case "$*" in
      *"milestones(first"*) printf '%s' "$GH_MILESTONES" ;;
      *projectItems*) printf '%s' "$items" ;;
      *StatusField*) printf '%s' '{"data":{"repositoryOwner":{"projectV2":{"id":"P_1","field":{"id":"F_1","options":[]}}}}}' ;;
      *addProjectV2ItemById*)
        if [ -n "$GH_CARD_FAIL" ]; then echo "card refused" >&2; exit 1; fi
        printf '%s' '{"data":{"addProjectV2ItemById":{"item":{"id":"IT_1"}}}}' ;;
    esac ;;
esac
"#;

const MANIFEST: &str = "{\n  \"name\": \"app\",\n  \"version\": \"VERSION\"\n}\n";

/// `[release]` with the bump issue declared and a project on the board.
const RELEASE: &str = "[github.project]\nnumber = 10\n\n[release.version]\nfile = \"package.json\"\nformat = \"json\"\nkey = \"version\"\n\n[release.issue]\nlabels = [\"type:chore\", \"area:tooling\"]\n";

/// The same without a board.
const NO_BOARD: &str = "[release.version]\nfile = \"package.json\"\nformat = \"json\"\nkey = \"version\"\n\n[release.issue]\nlabels = [\"type:chore\", \"area:tooling\"]\n";

/// The live milestone `title` (number 5) in `state`, with these open issues.
fn milestone(title: &str, state: &str, issues: &[(u64, &str)]) -> String {
    let nodes: Vec<String> = issues
        .iter()
        .map(|(number, name)| format!("{{\"number\":{number},\"title\":\"{name}\"}}"))
        .collect();
    format!(
        "{{\"data\":{{\"repository\":{{\"milestones\":{{\"pageInfo\":{{\"hasNextPage\":false,\"endCursor\":null}},\"nodes\":[{{\"number\":5,\"title\":\"{title}\",\"description\":\"\",\"state\":\"{state}\",\"issues\":{{\"totalCount\":{},\"nodes\":[{}]}},\"pullRequests\":{{\"totalCount\":0,\"nodes\":[]}}}}]}}}}}}}}",
        issues.len(),
        nodes.join(",")
    )
}

fn open_milestone(title: &str) -> String {
    milestone(title, "OPEN", &[])
}

/// A page of open issues holding one issue.
fn listed(number: u64, title: &str, body: &str, labels: &[&str], milestone: Option<u64>) -> String {
    let labels: Vec<String> = labels
        .iter()
        .map(|label| format!("{{\"name\":\"{label}\"}}"))
        .collect();
    let milestone = milestone.map_or_else(
        || "null".to_owned(),
        |number| format!("{{\"number\":{number},\"title\":\"v0.7.0\"}}"),
    );
    format!(
        "{{\"id\":{},\"node_id\":\"I_{number}\",\"number\":{number},\"title\":\"{title}\",\"body\":\"{body}\",\"state\":\"open\",\"labels\":[{}],\"milestone\":{milestone},\"html_url\":\"https://github.com/o/n/issues/{number}\"}}",
        number + 1000,
        labels.join(",")
    )
}

fn pages(issues: &[String]) -> String {
    format!("[[{}]]", issues.join(","))
}

const MARKER: &str = "<!-- tools:release-issue version=0.7.0 -->";
const TITLE: &str = "chore: bump version to 0.7.0";

/// An item of the board, so the issue has a card.
const CARD: &str = "{\"data\":{\"repository\":{\"issue\":{\"projectItems\":{\"nodes\":[{\"id\":\"IT_9\",\"project\":{\"number\":10}}]}}}}}";

struct Case {
    root: PathBuf,
}

impl Case {
    /// A clone of a bare `origin` holding `release` as the `[release]` part of `tools.toml` and a
    /// `package.json` at `version`, pushed to `main`.
    fn new(name: &str, release: &str, version: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "tools-issue-{}-{}-{name}",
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
        case.put("package.json", &MANIFEST.replace("VERSION", version));
        git(&case.work(), &["add", "."]);
        git(&case.work(), &["commit", "--quiet", "-m", "init"]);
        git(&case.work(), &["push", "--quiet", "-u", "origin", "main"]);
        case
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn put(&self, file: &str, text: &str) {
        let target = self.work().join(file);
        std::fs::create_dir_all(target.parent().expect("parent")).expect("dirs");
        std::fs::write(target, text).expect("write");
    }

    fn gh_log(&self) -> String {
        std::fs::read_to_string(self.root.join("gh.log")).unwrap_or_default()
    }

    /// Whether `gh` was asked to write anything.
    fn wrote(&self) -> bool {
        self.gh_log().contains("-X\n") || self.gh_log().contains("addProjectV2ItemById")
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
        let milestone = open_milestone("v0.7.0");
        let mut command = Command::new(env!("CARGO_BIN_EXE_tools"));
        command
            .args(["release", "issue"])
            .args(words)
            .current_dir(self.work())
            .envs(git_env())
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .env("PATH", search)
            .env("GH_LOG", self.root.join("gh.log"))
            .env("GH_MILESTONES", milestone)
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

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(dir)
        .envs(git_env())
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        .status()
        .expect("runs git");
    assert!(status.success(), "git {args:?} failed");
}

/// The request body `gh` was sent for the call whose arguments start with `call` (joined by
/// newlines), `None` when it was not made.
fn body_of(log: &str, call: &str) -> Option<String> {
    log.split("--end--\n")
        .find(|entry| entry.starts_with(call))
        .map(|entry| {
            entry
                .lines()
                .find_map(|line| line.strip_prefix("BODY="))
                .unwrap_or_default()
                .to_owned()
        })
}

const CREATE: &str = "api\n-X\nPOST\nrepos/o/n/issues\n";

#[test]
fn a_new_issue_is_filed_with_its_labels_milestone_marker_and_card() {
    let case = Case::new("create", RELEASE, "0.6.0");
    let run = case.run(&["minor"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        run.output,
        "version=0.7.0\ntag=v0.7.0\nmilestone=v0.7.0\nissue=50\nurl=https://github.com/o/n/issues/50\ncreated=true\n"
    );
    let log = case.gh_log();
    assert!(log.starts_with("auth\nstatus\n--end--\n"), "{log}");
    let body = body_of(&log, CREATE).expect("the issue was created");
    assert!(
        body.contains("\"title\":\"chore: bump version to 0.7.0\""),
        "{body}"
    );
    assert!(
        body.contains("\"labels\":[\"type:chore\",\"area:tooling\"]"),
        "{body}"
    );
    assert!(body.contains("\"milestone\":5"), "{body}");
    assert!(
        body.contains(&format!("\\n\\n{MARKER}\"")),
        "the marker ends the body: {body}"
    );
    assert!(
        body.contains("Release `v0.7.0` from `main` (currently `0.6.0`)"),
        "{body}"
    );
    let created = log.find(CREATE).expect("created");
    let card = log.find("addProjectV2ItemById").expect("a card is added");
    assert!(created < card, "the card follows the issue");
    assert!(log.contains("content=I_900"), "{log}");
    assert!(
        run.stderr.contains("tools release bump minor --issue 50"),
        "{}",
        run.stderr
    );
}

#[test]
fn an_open_issue_with_the_marker_or_the_exact_title_is_reused() {
    let by_marker = pages(&[listed(
        60,
        "renamed by hand",
        &format!("text\\n\\n{MARKER}"),
        &["type:chore", "area:tooling"],
        Some(5),
    )]);
    let by_title = pages(&[listed(
        61,
        TITLE,
        "no marker here",
        &["type:chore", "area:tooling"],
        Some(5),
    )]);
    let unrelated = pages(&[listed(62, "another", "other", &[], None)]);
    for (name, issues, number, created) in [
        ("marker", by_marker, "60", false),
        ("title", by_title, "61", false),
        ("unrelated", unrelated, "50", true),
    ] {
        let case = Case::new(name, RELEASE, "0.6.0");
        let run = case.run_with(
            &["minor"],
            &[("GH_ISSUES", issues.as_str()), ("GH_ITEMS", CARD)],
        );
        assert_eq!(run.code, 0, "{name}: {run:?}");
        assert!(
            run.output.contains(&format!("issue={number}\n")),
            "{name}: {run:?}"
        );
        assert!(
            run.output.contains(&format!("created={created}\n")),
            "{name}: {run:?}"
        );
        assert_eq!(
            case.gh_log().contains(CREATE),
            created,
            "{name}: {}",
            case.gh_log()
        );
    }
}

#[test]
fn a_candidate_a_final_and_the_release_share_one_issue() {
    for (version, words) in [
        ("0.6.0", &["minor", "--rc"][..]),
        ("0.7.0-rc.1", &["rc"]),
        ("0.7.0-rc.2", &["final"]),
        ("0.6.0", &["0.7.0"]),
    ] {
        let case = Case::new("shared", RELEASE, version);
        let mut all = words.to_vec();
        all.push("--dry-run");
        let run = case.run(&all);
        assert_eq!(run.code, 0, "{words:?}: {run:?}");
        assert!(
            run.stderr.contains(&format!("Title:     {TITLE}")),
            "{words:?}: {}",
            run.stderr
        );
        assert!(run.stderr.contains(MARKER), "{words:?}: {}", run.stderr);
        assert!(
            run.output
                .contains("version=0.7.0\ntag=v0.7.0\nmilestone=v0.7.0\n"),
            "{run:?}"
        );
    }
    let case = Case::new("version-line", RELEASE, "0.7.0-rc.1");
    let run = case.run(&["rc", "--dry-run"]);
    assert!(
        run.stderr
            .contains("Version:   0.7.0-rc.1 -> 0.7.0-rc.2 (tag v0.7.0-rc.2)"),
        "{}",
        run.stderr
    );
}

#[test]
fn reuse_completes_what_is_missing_and_edits_nothing_else() {
    let case = Case::new("complete", RELEASE, "0.6.0");
    let issues = pages(&[listed(61, TITLE, "hand written", &["type:chore"], None)]);
    let run = case.run_with(&["minor"], &[("GH_ISSUES", issues.as_str())]);
    assert_eq!(run.code, 0, "{run:?}");
    let log = case.gh_log();
    assert!(!log.contains(CREATE), "{log}");
    assert_eq!(
        body_of(&log, "api\n-X\nPOST\nrepos/o/n/issues/61/labels\n").as_deref(),
        Some("{\"labels\":[\"area:tooling\"]}"),
        "only the missing label is added: {log}"
    );
    assert_eq!(
        body_of(&log, "api\n-X\nPATCH\nrepos/o/n/issues/61\n").as_deref(),
        Some("{\"milestone\":5}"),
        "the patch sets the milestone and nothing else (no title, no body): {log}"
    );
    assert!(
        log.contains("addProjectV2ItemById") && log.contains("content=I_61"),
        "{log}"
    );
    assert!(run.output.contains("issue=61\n") && run.output.contains("created=false\n"));

    let case = Case::new("complete-nothing", RELEASE, "0.6.0");
    let issues = pages(&[listed(
        61,
        TITLE,
        "x",
        &["type:chore", "area:tooling", "extra"],
        Some(5),
    )]);
    let run = case.run_with(
        &["minor"],
        &[("GH_ISSUES", issues.as_str()), ("GH_ITEMS", CARD)],
    );
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        !case.wrote(),
        "a complete issue triggers no write: {}",
        case.gh_log()
    );
}

#[test]
fn reuse_refuses_another_milestone_another_parent_or_several_matches() {
    let case = Case::new("conflict", RELEASE, "0.6.0");
    let other = pages(&[listed(
        61,
        TITLE,
        "x",
        &["type:chore", "area:tooling"],
        Some(9),
    )]);
    let run = case.run_with(&["minor"], &[("GH_ISSUES", other.as_str())]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("#61 is in milestone"), "{}", run.stderr);
    assert!(!case.wrote(), "{}", case.gh_log());

    let child = listed(61, TITLE, "x", &["type:chore", "area:tooling"], Some(5)).replace(
        "\"html_url\"",
        "\"parent_issue_url\":\"https://api.github.com/repos/o/n/issues/3\",\"html_url\"",
    );
    let issues = pages(&[child]);
    let run = case.run_with(
        &["minor", "--parent", "7"],
        &[("GH_ISSUES", issues.as_str()), ("GH_ITEMS", CARD)],
    );
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("sub-issue of #3, not of #7"),
        "{}",
        run.stderr
    );
    assert!(!case.wrote());

    let two = pages(&[
        listed(61, TITLE, "x", &[], None),
        listed(62, "edited", &format!("y\\n\\n{MARKER}"), &[], None),
    ]);
    let run = case.run_with(&["minor"], &[("GH_ISSUES", two.as_str())]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("#61 ") && run.stderr.contains("#62 edited"),
        "both are listed: {}",
        run.stderr
    );
    assert!(!case.wrote());
}

#[test]
fn a_dry_run_reads_everything_and_writes_nothing() {
    let case = Case::new("dry", RELEASE, "0.6.0");
    let busy = milestone("v0.7.0", "OPEN", &[(237, "feat: pkgver"), (280, "docs")]);
    let run = case.run_with(&["minor", "--dry-run"], &[("GH_MILESTONES", busy.as_str())]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(!case.wrote(), "{}", case.gh_log());
    for line in [
        "Dry run: nothing is filed or changed.",
        "Version:   0.6.0 -> 0.7.0 (tag v0.7.0)",
        "Base:      main",
        "Milestone: v0.7.0 (2 open items)",
        "  #237 feat: pkgver",
        "  #280 docs",
        "Labels:    type:chore, area:tooling",
        "Parent:    none",
        "Board:     project 10 (card would be added)",
        "Issue:     would be filed",
        "Title:     chore: bump version to 0.7.0",
        "Body:",
    ] {
        assert!(
            run.stderr.contains(line),
            "`{line}` is missing: {}",
            run.stderr
        );
    }
    assert!(run.stderr.contains(MARKER));
    assert_eq!(run.output, "version=0.7.0\ntag=v0.7.0\nmilestone=v0.7.0\n");

    let issues = pages(&[listed(61, TITLE, "x", &["type:chore"], Some(5))]);
    let run = case.run_with(&["minor", "--dry-run"], &[("GH_ISSUES", issues.as_str())]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.stderr
            .contains("Issue:     reuses #61 (adds: area:tooling, board card)"),
        "{}",
        run.stderr
    );
    assert!(run.output.contains("issue=61\n") && run.output.contains("created=false\n"));
    assert!(!case.wrote());

    let full = pages(&[listed(
        61,
        TITLE,
        "x",
        &["type:chore", "area:tooling"],
        Some(5),
    )]);
    let run = case.run_with(
        &["minor", "--dry-run"],
        &[("GH_ISSUES", full.as_str()), ("GH_ITEMS", CARD)],
    );
    assert!(
        run.stderr
            .contains("Issue:     reuses #61 (nothing to add)"),
        "{}",
        run.stderr
    );

    let closed = milestone("v0.7.0", "CLOSED", &[]);
    let run = case.run_with(
        &["minor", "--dry-run"],
        &[("GH_MILESTONES", closed.as_str())],
    );
    assert_eq!(run.code, 2, "a dry run refuses like the real one: {run:?}");
}

#[test]
fn the_version_comes_from_origin_at_the_base_whatever_is_checked_out() {
    let case = Case::new("maintenance", RELEASE, "0.6.0");
    let work = case.work();
    git(&work, &["switch", "--quiet", "-c", "release/v0.3"]);
    case.put("package.json", &MANIFEST.replace("VERSION", "0.3.0"));
    git(&work, &["commit", "--quiet", "-am", "0.3.0"]);
    git(&work, &["push", "--quiet", "origin", "release/v0.3"]);
    git(&work, &["switch", "--quiet", "main"]);
    case.put("stray.txt", "dirty");
    let reply = open_milestone("v0.3.1");
    let run = case.run_with(
        &["patch", "--base", "release/v0.3", "--dry-run"],
        &[("GH_MILESTONES", reply.as_str())],
    );
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.stderr
            .contains("Version:   0.3.0 -> 0.3.1 (tag v0.3.1)"),
        "{}",
        run.stderr
    );
    assert!(
        run.stderr.contains("Base:      release/v0.3"),
        "{}",
        run.stderr
    );
    assert!(
        run.stderr
            .contains("--base release/v0.3 --issue <this issue>")
            && run.stderr.contains("Close this issue by hand"),
        "the maintenance body: {}",
        run.stderr
    );
    let reply = open_milestone("v0.6.1");
    let main = case.run_with(
        &["patch", "--dry-run"],
        &[("GH_MILESTONES", reply.as_str())],
    );
    assert!(main.stderr.contains("0.6.0 -> 0.6.1"), "{}", main.stderr);
    assert!(
        !main.stderr.contains("Close this issue by hand"),
        "{}",
        main.stderr
    );
}

#[test]
fn an_existing_tag_or_a_bad_target_refuses_before_anything_is_filed() {
    let case = Case::new("tag", RELEASE, "0.6.0");
    git(&case.work(), &["tag", "v0.7.0"]);
    let run = case.run(&["minor"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("tag 'v0.7.0' already exists"),
        "{}",
        run.stderr
    );
    for (words, needle) in [
        (&["bogus"][..], "invalid target"),
        (&["0.6.0"], "must be greater than the current version"),
        (&["rc"], "not a release candidate"),
        (&["minor", "--parent", "x"], "not an issue number"),
    ] {
        let run = case.run(words);
        assert_eq!(run.code, 2, "{words:?}: {run:?}");
        assert!(run.stderr.contains(needle), "{words:?}: {}", run.stderr);
    }
    let run = case.run_with(&["patch"], &[("GH_AUTH_EXIT", "1")]);
    assert!(run.stderr.contains("gh auth login"), "{}", run.stderr);
    assert!(!case.wrote(), "{}", case.gh_log());
}

#[test]
fn the_milestone_must_exist_and_be_open_both_live_and_declared() {
    let refused = |case: &Case, env: &[(&str, &str)], needle: &str| {
        let run = case.run_with(&["minor"], env);
        assert_eq!(run.code, 2, "{needle}: {run:?}");
        assert!(run.stderr.contains(needle), "{needle}: {}", run.stderr);
        assert!(!case.wrote(), "nothing is filed: {}", case.gh_log());
    };
    let case = Case::new("no-live", RELEASE, "0.6.0");
    let none = milestone("v9.9.9", "OPEN", &[]);
    refused(
        &case,
        &[("GH_MILESTONES", none.as_str())],
        "milestone v0.7.0 does not exist",
    );
    let closed = milestone("v0.7.0", "CLOSED", &[]);
    refused(
        &case,
        &[("GH_MILESTONES", closed.as_str())],
        "milestone v0.7.0 is closed",
    );

    let declared = |items: &str| format!("{RELEASE}\n[github.milestones]\nitems = [{items}]\n");
    let case = Case::new(
        "no-entry",
        &declared("{ title = \"v0.6.0\", state = \"closed\" }"),
        "0.6.0",
    );
    refused(&case, &[], "no item titled 'v0.7.0'");
    let case = Case::new(
        "declared-closed",
        &declared("{ title = \"v0.7.0\", state = \"closed\" }"),
        "0.6.0",
    );
    refused(&case, &[], "declares milestone v0.7.0 as closed");
    let case = Case::new(
        "declared-open",
        &declared("{ title = \"v0.7.0\" }"),
        "0.6.0",
    );
    assert_eq!(case.run(&["minor"]).code, 0);
}

#[test]
fn other_open_items_of_the_milestone_are_listed_but_do_not_refuse() {
    let case = Case::new("open-items", RELEASE, "0.6.0");
    let busy = milestone("v0.7.0", "OPEN", &[(12, "Fix it")]);
    let run = case.run_with(&["minor"], &[("GH_MILESTONES", busy.as_str())]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(run.stderr.contains("#12 Fix it"), "{}", run.stderr);
    assert!(case.gh_log().contains(CREATE));
}

#[test]
fn the_parent_flag_overrides_the_config_and_is_linked() {
    let configured = format!("{RELEASE}parent = 3\n");
    let case = Case::new("parent", &configured, "0.6.0");
    let run = case.run(&["minor", "--parent", "7"]);
    assert_eq!(run.code, 0, "{run:?}");
    let log = case.gh_log();
    assert_eq!(
        body_of(&log, "api\n-X\nPOST\nrepos/o/n/issues/7/sub_issues\n").as_deref(),
        Some("{\"sub_issue_id\":900}"),
        "{log}"
    );
    assert!(!log.contains("issues/3/sub_issues"), "{log}");
    let created = log.find(CREATE).expect("created");
    assert!(created < log.find("sub_issues").expect("linked"));

    let run = case.run(&["minor", "--dry-run"]);
    assert!(run.stderr.contains("Parent:    #3"), "{}", run.stderr);

    let closed =
        "{\"id\":70,\"node_id\":\"I_7\",\"number\":7,\"title\":\"p\",\"state\":\"closed\"}";
    let case = Case::new("parent-closed", RELEASE, "0.6.0");
    let run = case.run_with(&["minor", "--parent", "7"], &[("GH_PARENT", closed)]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("parent #7 is closed"), "{}", run.stderr);
    assert!(!case.wrote(), "refused before filing: {}", case.gh_log());
    let run = case.run_with(&["minor", "--parent", "7"], &[("GH_PARENT_MISSING", "1")]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("parent #7 is not an issue"),
        "{}",
        run.stderr
    );
    assert!(!case.wrote());
}

#[test]
fn without_a_board_there_is_a_notice_and_no_card() {
    let case = Case::new("no-board", NO_BOARD, "0.6.0");
    let run = case.run(&["minor"]);
    assert_eq!(run.code, 0, "{run:?}");
    assert!(
        run.stderr
            .contains("no [github.project]: no board card is added"),
        "{}",
        run.stderr
    );
    assert!(!case.gh_log().contains("addProjectV2ItemById"));
    assert!(case.gh_log().contains(CREATE));
    let dry = case.run(&["minor", "--dry-run"]);
    assert!(
        dry.stderr
            .contains("Board:     none ([github.project] is not declared)"),
        "{}",
        dry.stderr
    );
}

#[test]
fn a_failed_step_names_the_issue_and_a_rerun_completes_it() {
    let case = Case::new("half", RELEASE, "0.6.0");
    let run = case.run_with(&["minor"], &[("GH_CARD_FAIL", "1")]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains(
            "#50 https://github.com/o/n/issues/50 was filed, but adding the board card failed"
        ) && run.stderr.contains("card refused")
            && run.stderr.contains("Run the command again"),
        "{}",
        run.stderr
    );
    let filed = pages(&[listed(
        50,
        TITLE,
        &format!("body\\n\\n{MARKER}"),
        &["type:chore", "area:tooling"],
        Some(5),
    )]);
    let before = case.gh_log().matches(CREATE).count();
    let run = case.run_with(&["minor"], &[("GH_ISSUES", filed.as_str())]);
    assert_eq!(run.code, 0, "{run:?}");
    assert_eq!(
        case.gh_log().matches(CREATE).count(),
        before,
        "no second issue"
    );
    assert!(run.output.contains("issue=50\n") && run.output.contains("created=false\n"));
    assert!(
        case.gh_log().contains("content=I_50"),
        "the card is added on the rerun"
    );

    let configured = format!("{RELEASE}parent = 7\n");
    let case = Case::new("half-link", &configured, "0.6.0");
    let run = case.run_with(&["minor"], &[("GH_LINK_FAIL", "1")]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr
            .contains("was filed, but linking the parent failed"),
        "{}",
        run.stderr
    );
    assert!(
        !case.gh_log().contains("addProjectV2ItemById"),
        "the card follows the link"
    );
}

#[test]
fn the_config_decides_the_text_and_is_checked_before_anything_is_filed() {
    let case = Case::new(
        "no-table",
        "[release.version]\nfile = \"package.json\"\nformat = \"json\"\nkey = \"version\"\n",
        "0.6.0",
    );
    let run = case.run(&["minor"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("declare the labels of the bump issue"),
        "{}",
        run.stderr
    );

    let file = format!(
        "{NO_BOARD}title = \"Release {{tag}} ({{milestone}})\"\nbody_file = \"docs/issue.md\"\n"
    );
    let case = Case::new("file", &file, "0.6.0");
    let run = case.run(&["minor"]);
    assert_eq!(run.code, 2, "a missing body file refuses: {run:?}");
    assert!(
        run.stderr.contains("cannot read the issue body"),
        "{}",
        run.stderr
    );
    assert!(!case.wrote());

    case.put(
        "docs/issue.md",
        "Ship {version} from {base}, was {previous}.\n",
    );
    let run = case.run(&["minor"]);
    assert_eq!(run.code, 0, "{run:?}");
    let body = body_of(&case.gh_log(), CREATE).expect("created");
    assert!(
        body.contains("\"title\":\"Release v0.7.0 (v0.7.0)\""),
        "{body}"
    );
    assert!(
        body.contains("Ship 0.7.0 from main, was 0.6.0.\\n\\n<!-- tools:release-issue"),
        "{body}"
    );

    case.put("docs/issue.md", "closes #{issue}");
    let run = case.run(&["minor"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(
        run.stderr.contains("unknown placeholder {issue}"),
        "{}",
        run.stderr
    );
    case.put("docs/issue.md", "  \n");
    let run = case.run(&["minor"]);
    assert_eq!(run.code, 2, "{run:?}");
    assert!(run.stderr.contains("must not be blank"), "{}", run.stderr);
}
