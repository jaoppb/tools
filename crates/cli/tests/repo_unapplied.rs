//! `tools repo sync` against a fake `gh` that accepts a settings write without applying it: the
//! run is only successful when both the reply and a re-read show the declared values (#286).
#![cfg(all(feature = "repo", unix))]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

const CONFIG: &str = r#"
[github.repository]
owner = "o"
name = "n"

[github.repository.settings]
allow_merge_commit = true
allow_squash_merge = false
allow_rebase_merge = false
delete_branch_on_merge = true
merge_commit_title = "PR_TITLE"
merge_commit_message = "PR_BODY"

[github.rulesets]
items = [{ name = "main", include = ["~DEFAULT_BRANCH"], rules = { deletion = true } }]
"#;

/// GraphQL answers before and after the settings took effect.
const OLD: &str = r#"{"data":{"repository":{"mergeCommitAllowed":true,"squashMergeAllowed":true,"rebaseMergeAllowed":false,"deleteBranchOnMerge":true,"mergeCommitTitle":"PR_TITLE","mergeCommitMessage":"PR_BODY"}}}"#;
const NEW: &str = r#"{"data":{"repository":{"mergeCommitAllowed":true,"squashMergeAllowed":false,"rebaseMergeAllowed":false,"deleteBranchOnMerge":true,"mergeCommitTitle":"PR_TITLE","mergeCommitMessage":"PR_BODY"}}}"#;
/// REST replies to the `PATCH`.
const APPLIED: &str = r#"{"allow_merge_commit":true,"allow_squash_merge":false,"allow_rebase_merge":false,"delete_branch_on_merge":true,"merge_commit_title":"PR_TITLE","merge_commit_message":"PR_BODY"}"#;
const IGNORED: &str = r#"{"allow_merge_commit":true,"allow_squash_merge":true,"allow_rebase_merge":false,"delete_branch_on_merge":true,"merge_commit_title":"PR_TITLE","merge_commit_message":"PR_BODY"}"#;

struct Case {
    root: PathBuf,
}

impl Case {
    /// `reply` answers the `PATCH`; `reread` answers the settings query once it was sent.
    fn new(name: &str, reply: &str, reread: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("tools-unapplied-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("tools.toml"), CONFIG).unwrap();
        fs::write(root.join("old.json"), OLD).unwrap();
        fs::write(root.join("reply.json"), reply).unwrap();
        fs::write(root.join("reread.json"), reread).unwrap();
        let gh = root.join("gh");
        let dir = root.display();
        fs::write(
            &gh,
            format!(
                "#!/bin/sh\ncase \"$*\" in\n*'-X PATCH'*) cat >/dev/null; : > '{dir}/patched'; cat '{dir}/reply.json' ;;\n*'-X POST'*) cat >/dev/null; : > '{dir}/posted'; echo '{{}}' ;;\n*mergeCommitAllowed*) if [ -e '{dir}/patched' ]; then cat '{dir}/reread.json'; else cat '{dir}/old.json'; fi ;;\n*rulesets*) echo '[[]]' ;;\n*) exit 9 ;;\nesac\n"
            ),
        )
        .unwrap();
        fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
        Self { root }
    }

    fn sync(&self) -> (i32, String) {
        let path = format!(
            "{}:{}",
            self.root.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let output = Command::new(env!("CARGO_BIN_EXE_tools"))
            .args(["repo", "sync", "--config"])
            .arg(self.root.join("tools.toml"))
            .env("PATH", path)
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        (output.status.code().unwrap_or(-1), text)
    }

    fn created_the_ruleset(&self) -> bool {
        self.root.join("posted").exists()
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn assert_unapplied(case: &Case, field: &str) {
    let (code, text) = case.sync();
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("did not take effect"), "{text}");
    assert!(text.contains(field), "{text}");
    assert!(!text.contains("successfully updated"), "{text}");
    assert!(case.created_the_ruleset(), "{text}");
}

#[test]
fn an_accepted_and_ignored_write_fails_the_sync_after_the_rulesets() {
    let case = Case::new("ignored", IGNORED, OLD);
    assert_unapplied(
        &case,
        "allow_squash_merge: GitHub has 'true', declared 'false'",
    );
}

#[test]
fn a_reply_that_disagrees_fails_even_when_the_reread_matches() {
    let case = Case::new("reply", IGNORED, NEW);
    assert_unapplied(&case, "allow_squash_merge");
}

#[test]
fn a_reread_that_disagrees_fails_even_when_the_reply_matches() {
    let case = Case::new("reread", APPLIED, OLD);
    assert_unapplied(&case, "allow_squash_merge");
}

#[test]
fn a_field_missing_from_the_reply_counts_as_not_applied() {
    let case = Case::new("missing", "{}", NEW);
    assert_unapplied(&case, "merge_commit_message: GitHub returned no value");
}

#[test]
fn an_applied_write_syncs_settings_and_rulesets_in_one_run() {
    let case = Case::new("applied", APPLIED, NEW);
    let (code, text) = case.sync();
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("successfully updated"), "{text}");
    assert!(case.created_the_ruleset(), "{text}");
}
