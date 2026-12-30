//! `tools agents pr|cleanup|overlap|finish` against a scripted Herdr, code host and repository.

#![cfg(feature = "agents")]

mod agents_support;

use std::path::PathBuf;

use agents_support::{
    FakeForge, FakeGit, FakeHerdr, HEAD, agents, pull_request, recorded, run_in, scratch, task,
};
use tools_core::adapters::agents::StateFile;
use tools_core::application::agents::{
    AgentStatus, Checks, MergeMethod, Mergeable, PullRequest, PullRequestState, StatePort,
};
use tools_core::domain::agents::Task;

/// A run whose task 7 recorded `HEAD` as its verified head.
fn verified(name: &str) -> StateFile {
    let store = recorded(name);
    store
        .update(&mut |run| {
            run.task_mut(7).expect("task 7").head_sha = Some(HEAD.to_owned());
        })
        .expect("state written");
    store
}

fn pr(words: &[&str], store: &StateFile, forge: &FakeForge) -> (String, u8, String) {
    let mut all = vec!["pr"];
    all.extend_from_slice(words);
    agents(&all, &FakeHerdr::default(), store, forge)
}

#[test]
fn a_clean_pull_request_is_merged_pinned_to_the_verified_head() {
    let store = verified("merge");
    let forge = FakeForge::with(pull_request());
    let (text, code, _) = pr(&["check", "7"], &store, &forge);
    assert_eq!(code, 0, "{text}");
    assert!(forge.merges.borrow().is_empty());

    let (text, code, json) = pr(&["merge", "7", "--json"], &store, &forge);
    assert_eq!(code, 0, "{text}");
    let merged = (
        "https://x/pull/1".to_owned(),
        MergeMethod::Squash,
        HEAD.to_owned(),
    );
    assert_eq!(*forge.merges.borrow(), [merged]);
    assert!(json.contains(r#""still_open":[]"#), "{json}");
}

/// What a refusal says, and the change to a clean pull request that causes it.
type Case = (&'static str, fn(&mut PullRequest));

#[test]
fn every_reason_against_merging_stops_the_merge() {
    let store = verified("refused");
    let cases: [Case; 10] = [
        ("a check failed", |pr| pr.checks = Checks::Failed),
        ("checks are pending", |pr| pr.checks = Checks::Pending),
        ("no check is reported", |pr| pr.checks = Checks::None),
        ("conflicts", |pr| pr.mergeable = Mergeable::Conflicting),
        ("has not decided", |pr| pr.mergeable = Mergeable::Unknown),
        ("requested changes", |pr| pr.changes_requested = true),
        ("draft", |pr| pr.draft = true),
        ("is closed", |pr| pr.state = PullRequestState::Closed),
        ("the run's base is main", |pr| pr.base = "next".to_owned()),
        ("does not close #7", |pr| pr.closes = vec![8]),
    ];
    let moved: Case = ("verified was", |pr| pr.head = "fff0000000".to_owned());
    for (reason, change) in cases.into_iter().chain([moved]) {
        let mut found = pull_request();
        change(&mut found);
        let forge = FakeForge::with(found);
        for verb in ["check", "merge"] {
            let (text, code, _) = pr(&[verb, "7"], &store, &forge);
            assert_eq!(code, 1, "{reason}: {text}");
            assert!(text.contains(reason), "{reason}: {text}");
        }
        assert!(forge.merges.borrow().is_empty(), "{reason}");
    }
}

#[test]
fn without_a_recorded_head_only_a_matching_sha_merges() {
    let store = recorded("unverified");
    let forge = FakeForge::with(pull_request());
    for words in [
        &["merge", "7"][..],
        &["merge", "7", "--sha", "abc"],
        &["merge", "7", "--sha", "fff0000"],
    ] {
        let (text, code, _) = pr(words, &store, &forge);
        assert_eq!(code, 1, "{text}");
    }
    assert!(forge.merges.borrow().is_empty());

    let (text, code, _) = pr(&["merge", "7", "--sha", "abc1234"], &store, &forge);
    assert_eq!(code, 0, "{text}");
    assert_eq!(forge.merges.borrow()[0].2, HEAD);
}

#[test]
fn a_pull_request_without_checks_needs_to_be_accepted() {
    let store = verified("no-checks");
    let forge = FakeForge::with(PullRequest {
        checks: Checks::None,
        ..pull_request()
    });
    let (text, code, _) = pr(&["merge", "7", "--allow-no-checks"], &store, &forge);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn wait_looks_again_while_checks_are_pending() {
    let store = verified("wait");
    let forge = FakeForge::with(pull_request());
    let pending = PullRequest {
        checks: Checks::Pending,
        ..pull_request()
    };
    forge
        .earlier
        .borrow_mut()
        .extend([pending.clone(), pending]);
    let (text, code, _) = pr(&["check", "7", "--wait"], &store, &forge);
    assert_eq!(code, 0, "{text}");
    assert!(forge.earlier.borrow().is_empty());
}

#[test]
fn a_merge_that_leaves_an_issue_open_or_is_only_queued_is_not_ok() {
    let store = verified("open-issue");
    let forge = FakeForge {
        left_open: vec![7],
        ..FakeForge::with(pull_request())
    };
    let (text, code, _) = pr(&["merge", "7"], &store, &forge);
    assert_eq!(code, 1);
    assert!(text.contains("still open: #7"), "{text}");

    let forge = FakeForge {
        queues: true,
        ..FakeForge::with(pull_request())
    };
    let (text, code, _) = pr(&["merge", "7"], &store, &forge);
    assert_eq!(code, 1);
    assert!(text.contains("not merged yet"), "{text}");
}

/// A merged task 7 with a worktree and a scratch directory, and the repository it is in.
struct Finished {
    store: StateFile,
    forge: FakeForge,
    git: FakeGit,
    herdr: FakeHerdr,
    temp: PathBuf,
    worktree: String,
    scratch: PathBuf,
}

impl Finished {
    fn new(name: &str) -> Self {
        let temp = scratch(name);
        let worktree = temp.join("worktree");
        let dir = temp.join("scratch");
        for path in [&worktree, &dir] {
            std::fs::create_dir_all(path).expect("dir");
        }
        let worktree = worktree.display().to_string();
        let store = recorded(name);
        let recorded_dir = dir.display().to_string();
        store
            .update(&mut |run| {
                let task = run.task_mut(7).expect("task 7");
                task.workspace = Some("w9".to_owned());
                task.worktree = Some(worktree.clone());
                task.scratch = Some(recorded_dir.clone());
            })
            .expect("state written");
        let forge = FakeForge {
            merged_heads: vec![HEAD.to_owned()],
            ..FakeForge::with(PullRequest {
                state: PullRequestState::Merged,
                ..pull_request()
            })
        };
        let git = FakeGit {
            checked_out: Some("feat/7".to_owned()),
            local: Some(HEAD.to_owned()),
            remote: Some(HEAD.to_owned()),
            ..FakeGit::default()
        };
        Self {
            store,
            forge,
            git,
            herdr: FakeHerdr::default(),
            temp,
            worktree,
            scratch: dir,
        }
    }

    fn cleanup(&self, extra: &[&str]) -> (String, u8) {
        let mut words = vec!["cleanup", "7"];
        words.extend_from_slice(extra);
        let (text, code, _) = run_in(
            &words,
            &self.herdr,
            &self.store,
            &self.forge,
            &self.git,
            self.temp.clone(),
            self.temp.clone(),
        );
        (text, code)
    }

    fn kept_everything(&self) -> bool {
        self.herdr.removed.borrow().is_empty()
            && self.git.did.borrow().is_empty()
            && self.scratch.exists()
            && !task(&self.store).cleaned
    }
}

#[test]
fn cleanup_removes_what_is_proven_merged() {
    let done = Finished::new("cleanup");
    let (text, code) = done.cleanup(&[]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(*done.herdr.removed.borrow(), ["w9"]);
    assert_eq!(
        *done.git.did.borrow(),
        [
            format!("delete feat/7 at {HEAD}"),
            format!("delete origin/feat/7 at {HEAD}"),
        ]
    );
    assert!(!done.scratch.exists());
    assert!(task(&done.store).cleaned);
    let (text, _, json) = agents(&["status", "--json"], &done.herdr, &done.store, &done.forge);
    assert!(!json.contains("task 7:"), "{text} {json}");
}

#[test]
fn cleanup_keeps_a_commit_neither_on_the_base_nor_merged() {
    let mut done = Finished::new("unproven");
    done.git.local = Some("1111111".to_owned());
    let (text, code) = done.cleanup(&[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("kept local branch feat/7: 1111111"), "{text}");
    assert_eq!(
        *done.git.did.borrow(),
        [format!("delete origin/feat/7 at {HEAD}")]
    );

    // On the base is proof enough.
    let mut done = Finished::new("contained");
    done.git.local = Some("2222222".to_owned());
    done.forge.contained = vec!["2222222".to_owned()];
    let (text, code) = done.cleanup(&[]);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn cleanup_removes_nothing_from_a_task_that_is_not_safe_to_clean() {
    let mut dirty = Finished::new("dirty");
    dirty
        .git
        .uncommitted
        .insert(dirty.worktree.clone(), vec!["notes.txt".to_owned()]);
    let mut busy = Finished::new("busy");
    busy.herdr = FakeHerdr::in_states(&[AgentStatus::Working]);
    let unmerged = Finished::new("unmerged");
    *unmerged.forge.pull_request.borrow_mut() = Some(pull_request());
    let mut elsewhere = Finished::new("elsewhere");
    elsewhere.git.checked_out = Some("main".to_owned());
    for (done, reason) in [
        (dirty, "notes.txt"),
        (busy, "is working"),
        (unmerged, "no merged pull request"),
        (elsewhere, "not feat/7"),
    ] {
        let (text, code) = done.cleanup(&[]);
        assert_eq!(code, 1, "{reason}: {text}");
        assert!(text.contains(reason), "{reason}: {text}");
        assert!(done.kept_everything(), "{reason}");
    }

    let mut inside = Finished::new("inside");
    inside.temp = PathBuf::from(&inside.worktree);
    let (text, code) = inside.cleanup(&[]);
    assert_eq!(code, 1, "{text}");
    assert!(inside.kept_everything());
}

#[test]
fn keep_branches_and_a_closed_workspace() {
    let mut done = Finished::new("keep");
    done.herdr.workspace_gone = true;
    let (text, code) = done.cleanup(&["--keep-branches"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        *done.git.did.borrow(),
        [format!("remove worktree {}", done.worktree)]
    );
}

#[test]
fn a_scratch_directory_outside_the_temporary_one_is_left() {
    let done = Finished::new("outside");
    let elsewhere = outside_temp("outside-kept");
    record_scratch(&done, &elsewhere, None);
    let (text, code) = done.cleanup(&[]);
    assert_eq!(code, 1, "{text}");
    assert!(elsewhere.exists(), "{text}");
}

/// A directory outside `/tmp` and `TMPDIR`: in the build's own temporary directory.
fn outside_temp(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn record_scratch(done: &Finished, dir: &std::path::Path, root: Option<&std::path::Path>) {
    let shown = |path: &std::path::Path| path.display().to_string();
    done.store
        .update(&mut |run| {
            let task = run.task_mut(7).expect("task 7");
            task.scratch = Some(shown(dir));
            task.scratch_root = root.map(shown);
        })
        .expect("state written");
}

#[cfg(unix)]
#[test]
fn a_scratch_directory_in_tmp_is_removed_whatever_tmpdir_is() {
    let mut done = Finished::new("other-tmpdir");
    let dir = PathBuf::from(format!("/tmp/tools-agents-{}-shared", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    record_scratch(&done, &dir, None);
    done.temp = done.temp.join("other");
    let (text, code) = done.cleanup(&[]);
    assert_eq!(code, 0, "{text}");
    assert!(!dir.exists(), "{text}");
}

#[test]
fn a_scratch_directory_in_the_temporary_directory_spawn_saw_is_removed() {
    let done = Finished::new("recorded-root");
    let dir = outside_temp("recorded-root/run");
    record_scratch(&done, &dir, dir.parent());
    let (text, code) = done.cleanup(&[]);
    assert_eq!(code, 0, "{text}");
    assert!(!dir.exists(), "{text}");
}

#[test]
fn unused_removes_only_a_worktree_with_no_work() {
    let mut used = Finished::new("used");
    let (text, code) = used.cleanup(&["--unused"]);
    assert_eq!(code, 1, "it has a pull request: {text}");
    used.forge.pull_request = None.into();
    let (text, code) = used.cleanup(&["--unused"]);
    assert_eq!(code, 1, "it has a commit: {text}");
    assert!(used.kept_everything());

    used.forge.contained = vec![HEAD.to_owned()];
    let (text, code) = used.cleanup(&["--unused"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(*used.herdr.removed.borrow(), ["w9"]);
}

#[test]
fn overlap_names_files_two_running_tasks_change() {
    let store = recorded("overlap");
    let worktree = scratch("overlap").display().to_string();
    store
        .update(&mut |run| {
            let task = |id: u64, cleaned: bool| Task {
                id,
                branch: format!("feat/{id}"),
                cleaned,
                ..Task::default()
            };
            run.tasks = vec![
                Task {
                    worktree: Some(worktree.clone()),
                    ..task(7, false)
                },
                task(8, false),
                task(9, true),
            ];
        })
        .expect("state written");
    let mut git = FakeGit {
        local: Some(HEAD.to_owned()),
        ..FakeGit::default()
    };
    for (branch, files) in [
        ("feat/7", &["a.rs", "c.rs"][..]),
        ("feat/8", &["a.rs", "b.rs"]),
        ("feat/9", &["c.rs"]),
    ] {
        let files = files.iter().map(|file| (*file).to_owned()).collect();
        git.changed.insert(branch.to_owned(), files);
    }
    git.uncommitted
        .insert(worktree.clone(), vec!["b.rs".to_owned()]);
    let temp = std::env::temp_dir();
    let (text, code, json) = run_in(
        &["overlap", "--json"],
        &FakeHerdr::default(),
        &store,
        &FakeForge::default(),
        &git,
        temp.clone(),
        temp,
    );
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        json.trim(),
        r#"{"overlaps":[{"file":"a.rs","tasks":[7,8]},{"file":"b.rs","tasks":[7,8]}]}"#
    );
}

/// Runs `finish 7` with `body` from a worktree in the state of `git`.
fn finish(
    name: &str,
    body: &str,
    git: &FakeGit,
    forge: &FakeForge,
    herdr: &FakeHerdr,
) -> (StateFile, String, u8) {
    let store = recorded(name);
    let file = scratch(name).join("body.md");
    std::fs::write(&file, body).expect("body");
    let words = [
        "finish",
        "7",
        "--title",
        "feat: a thing (#7)",
        "--body-file",
        file.to_str().expect("utf-8"),
        "--checks",
        "just check ok",
    ];
    let temp = std::env::temp_dir();
    let (text, code, _) = run_in(&words, herdr, &store, forge, git, temp.clone(), temp);
    (store, text, code)
}

fn on_branch() -> FakeGit {
    FakeGit {
        checked_out: Some("feat/7".to_owned()),
        ..FakeGit::default()
    }
}

#[test]
fn finish_pushes_opens_the_pull_request_and_reports_done() {
    let (git, forge) = (on_branch(), FakeForge::default());
    let herdr = FakeHerdr::in_states(&[AgentStatus::Idle]);
    let (store, text, code) = finish("finish", "Closes #7", &git, &forge, &herdr);
    assert_eq!(code, 0, "{text}");
    assert_eq!(*git.did.borrow(), ["push feat/7"]);
    assert_eq!(*forge.written.borrow(), ["opened: Closes #7"]);
    let prompts = herdr.prompts.borrow();
    assert_eq!(prompts[0].0, "w1:p1");
    for part in ["[DONE 7]", "https://x/pull/2", HEAD, "just check ok"] {
        assert!(prompts[0].1.contains(part), "{}", prompts[0].1);
    }
    assert_eq!(task(&store).head_sha.as_deref(), Some(HEAD));
}

#[test]
fn finish_updates_an_open_pull_request() {
    let (git, forge) = (on_branch(), FakeForge::with(pull_request()));
    let herdr = FakeHerdr::in_states(&[AgentStatus::Idle]);
    let (_, text, code) = finish("update", "Fixes #7", &git, &forge, &herdr);
    assert_eq!(code, 0, "{text}");
    assert_eq!(*forge.written.borrow(), ["edited: Fixes #7"]);
}

#[test]
fn finish_publishes_nothing_it_has_a_reason_against() {
    let dirty = || {
        let mut git = on_branch();
        let here = std::env::temp_dir().display().to_string();
        git.uncommitted.insert(here, vec!["x.rs".to_owned()]);
        git
    };
    let behind = FakeGit {
        behind: true,
        ..on_branch()
    };
    let rejected = FakeGit {
        push_rejected: true,
        ..on_branch()
    };
    for (name, body, git, reason) in [
        ("f-dirty", "Closes #7", dirty(), "x.rs"),
        ("f-behind", "Closes #7", behind, "behind origin/main"),
        ("f-rejected", "Closes #7", rejected, "rejected"),
        ("f-keyword", "Refs #7", on_branch(), "Closes #7"),
        ("f-branch", "Closes #7", FakeGit::default(), "worktree of"),
    ] {
        let forge = FakeForge::default();
        let herdr = FakeHerdr::in_states(&[AgentStatus::Idle]);
        let (_, text, code) = finish(name, body, &git, &forge, &herdr);
        assert_eq!(code, 1, "{name}: {text}");
        assert!(text.contains(reason), "{name}: {text}");
        assert!(git.did.borrow().is_empty(), "{name}");
        assert!(forge.written.borrow().is_empty(), "{name}");
        assert!(herdr.typed_nothing(), "{name}");
    }

    let store = recorded("f-missing");
    let (text, code, _) = agents(
        &["finish", "7"],
        &FakeHerdr::default(),
        &store,
        &FakeForge::default(),
    );
    assert_eq!(code, 1);
    for flag in ["--title", "--body-file", "--checks"] {
        assert!(text.contains(flag), "{text}");
    }
}

#[test]
fn finish_says_to_run_again_when_done_is_not_delivered() {
    let (git, forge) = (on_branch(), FakeForge::default());
    let herdr = FakeHerdr::in_states(&[AgentStatus::Blocked]);
    let (_, text, code) = finish("undelivered", "Closes #7", &git, &forge, &herdr);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("run finish again"), "{text}");
    assert!(herdr.typed_nothing());
}
