//! `tools repo check|sync` against a fake `gh` that withholds what the token may not read: an
//! unread setting or bypass actor list is never taken to match.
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

[github.rulesets]
items = [{ name = "main", include = ["~DEFAULT_BRANCH"], rules = { deletion = true } }]
"#;

const READABLE: &str = r#"{"data":{"repository":{"mergeCommitAllowed":true,"squashMergeAllowed":false,"rebaseMergeAllowed":false,"deleteBranchOnMerge":true,"mergeCommitTitle":"PR_TITLE","mergeCommitMessage":"PR_BODY"}}}"#;
const WITHHELD: &str = r#"{"data":{"repository":{}}}"#;
/// As REST answers a caller without write access: no `bypass_actors`.
const RULESET: &str = r#"{"id":1,"name":"main","target":"branch","enforcement":"active","conditions":{"ref_name":{"include":["~DEFAULT_BRANCH"],"exclude":[]}},"rules":[{"type":"deletion"}]}"#;

struct Case {
    root: PathBuf,
}

impl Case {
    fn new(name: &str, settings: &str, hidden_actors: usize) -> Self {
        let root =
            std::env::temp_dir().join(format!("tools-unreadable-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("tools.toml"), CONFIG).unwrap();
        fs::write(root.join("settings.json"), settings).unwrap();
        fs::write(root.join("ruleset.json"), RULESET).unwrap();
        fs::write(
            root.join("counts.json"),
            format!(
                r#"{{"data":{{"repository":{{"rulesets":{{"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[{{"databaseId":1,"bypassActors":{{"totalCount":{hidden_actors}}}}}]}}}}}}}}"#
            ),
        )
        .unwrap();
        let gh = root.join("gh");
        let dir = root.display();
        fs::write(
            &gh,
            format!(
                "#!/bin/sh\ncase \"$*\" in\n*' -X '*) echo \"$*\" >> '{dir}/writes' ;;\n*bypassActors*) cat '{dir}/counts.json' ;;\n*mergeCommitAllowed*) cat '{dir}/settings.json' ;;\n*rulesets/1*) cat '{dir}/ruleset.json' ;;\n*rulesets*) echo '[[{{\"id\":1}}]]' ;;\n*) exit 9 ;;\nesac\n"
            ),
        )
        .unwrap();
        fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
        Self { root }
    }

    fn run(&self, words: &[&str]) -> (i32, String) {
        let path = format!(
            "{}:{}",
            self.root.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let output = Command::new(env!("CARGO_BIN_EXE_tools"))
            .arg("repo")
            .args(words)
            .arg("--config")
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

    fn wrote(&self) -> bool {
        self.root.join("writes").exists()
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn readable_settings_and_no_hidden_actors_are_in_sync() {
    let case = Case::new("sync", READABLE, 0);
    let (code, text) = case.run(&["check"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("in sync"), "{text}");
}

#[test]
fn withheld_settings_stop_check_and_sync_before_any_write() {
    let case = Case::new("withheld", WITHHELD, 0);
    for words in [&["check"][..], &["sync"], &["settings", "check"]] {
        let (code, text) = case.run(words);
        assert_eq!(code, 2, "{text}");
        assert!(text.contains("allow_squash_merge"), "{text}");
        assert!(text.contains("merge_commit_message"), "{text}");
        assert!(!text.contains("in sync"), "{text}");
    }
    assert!(!case.wrote());
}

#[test]
fn hidden_bypass_actors_are_not_read_as_none() {
    let case = Case::new("actors", READABLE, 2);
    let (code, text) = case.run(&["check"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("2 hidden actor(s)"), "{text}");
}

#[test]
fn skip_audits_the_rest_and_says_what_it_left_out() {
    let case = Case::new("skip", WITHHELD, 2);
    let (code, text) = case.run(&["check", "--skip", "settings"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("not audited (--skip): settings"), "{text}");
    assert!(text.contains("hidden actor"), "{text}");

    let (code, text) = case.run(&["check", "--skip", "rulesets", "--skip", "settings"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("nothing to check"), "{text}");

    for words in [
        &["sync", "--skip", "settings"][..],
        &["rulesets", "check", "--skip", "settings"],
        &["check", "--skip", "nothing"],
    ] {
        assert_eq!(case.run(words).0, 2, "{words:?}");
    }
    assert!(!case.wrote());
}
