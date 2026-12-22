//! `tools repo check` over a milestone the final bump declared closed while GitHub still has it
//! open: the binary runs against a fake `gh` that answers the milestone query.
#![cfg(all(feature = "repo", unix))]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

const ISSUE: &str = r#"{"number":5,"title":"chore: bump version to 0.4.0","body":"by hand"}"#;
const MARKED: &str =
    r#"{"number":5,"title":"release it","body":"x\n\n<!-- tools:release-issue version=0.4.0 -->"}"#;
const OTHER: &str = r#"{"number":6,"title":"Fix it","body":""}"#;

struct Case {
    root: PathBuf,
}

impl Case {
    fn new(name: &str, version: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("tools-pending-close-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("tools.toml"),
            "[github.repository]\nowner = \"o\"\nname = \"n\"\n\n[github.milestones]\nitems = [{ title = \"v0.4.0\", description = \"four\", state = \"closed\" }]\n\n[release.version]\nsource = \"builtin:cargo\"\n",
        )
        .unwrap();
        fs::write(
            root.join("Cargo.toml"),
            format!("[workspace.package]\nversion = \"{version}\"\n"),
        )
        .unwrap();
        Self { root }
    }

    /// Runs `tools repo milestones check` with the live milestone open and holding the items.
    fn check(&self, description: &str, issues: &[&str], pulls: &[&str]) -> (i32, String) {
        let reply = format!(
            r#"{{"data":{{"repository":{{"milestones":{{"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[{{"number":3,"title":"v0.4.0","description":"{description}","state":"OPEN","issues":{{"totalCount":{},"nodes":[{}]}},"pullRequests":{{"totalCount":{},"nodes":[{}]}}}}]}}}}}}}}"#,
            issues.len(),
            issues.join(","),
            pulls.len(),
            pulls.join(",")
        );
        fs::write(self.root.join("reply.json"), reply).unwrap();
        let gh = self.root.join("gh");
        fs::write(
            &gh,
            format!(
                "#!/bin/sh\ncat '{}'\n",
                self.root.join("reply.json").display()
            ),
        )
        .unwrap();
        fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!(
            "{}:{}",
            self.root.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let output = Command::new(env!("CARGO_BIN_EXE_tools"))
            .args(["repo", "milestones", "check", "--config"])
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
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_pending_close_passes_with_a_notice() {
    let case = Case::new("pass", "0.4.0");
    for issues in [&[ISSUE][..], &[MARKED], &[]] {
        let (code, text) = case.check("four", issues, &[]);
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("pending close"), "{text}");
        assert!(text.contains("v0.4.0"), "{text}");
    }
}

#[test]
fn anything_else_open_is_still_drift() {
    let case = Case::new("open", "0.4.0");
    for (issues, pulls) in [
        (&[OTHER][..], &[][..]),
        (&[ISSUE, OTHER], &[]),
        (&[ISSUE, MARKED], &[]),
        (&[], &[ISSUE]),
    ] {
        let (code, text) = case.check("four", issues, pulls);
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("state 'open' -> 'closed'"), "{text}");
    }
}

#[test]
fn only_the_milestone_of_the_checkouts_final_version_may_be_pending() {
    for (name, version) in [("older", "0.5.0"), ("candidate", "0.4.0-rc.1")] {
        let case = Case::new(name, version);
        let (code, text) = case.check("four", &[], &[]);
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("state 'open' -> 'closed'"), "{text}");
    }
}

#[test]
fn a_description_difference_is_still_drift() {
    let case = Case::new("description", "0.4.0");
    let (code, text) = case.check("other", &[], &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("description"), "{text}");
}
