//! The command line tests for `tools repo [settings|labels|milestones|rulesets] check|sync`.
#![cfg(feature = "repo")]

use tools::cli::{Invocation, UsageError, parse as parse_command_line};
use tools::repo::cli::{Arguments, Entity};
use tools_core::application::RepoSyncMode;

fn parse(words: &[&str]) -> Result<Arguments, UsageError> {
    let command_line = ["tools", "repo"]
        .into_iter()
        .chain(words.iter().copied())
        .map(str::to_owned);
    match parse_command_line(command_line)? {
        Invocation::Repo(arguments) => Ok(arguments),
        _ => unreachable!("a repo command line parses to the repo group"),
    }
}

#[test]
fn a_verb_is_required() {
    let failure = parse(&[]).expect_err("a bare group is not a run");
    assert_eq!(failure.exit_code(), 2);
}

#[test]
fn check_means_check_mode() {
    let arguments = parse(&["check"]).expect("check is valid");
    assert_eq!(arguments.mode(), RepoSyncMode::Check);
}

#[test]
fn sync_means_apply_mode() {
    let arguments = parse(&["sync"]).expect("sync is valid");
    assert_eq!(arguments.mode(), RepoSyncMode::Apply);
}

#[test]
fn dry_run_is_gone() {
    let failure = parse(&["sync", "--dry-run"]).expect_err("--dry-run no longer exists");
    assert_eq!(failure.exit_code(), 2);
    assert!(failure.to_string().contains("--dry-run"));
}

#[test]
fn an_unknown_flag_is_a_usage_error_naming_it() {
    let failure = parse(&["sync", "--unknown-flag"]).expect_err("unknown flag fails");
    assert!(failure.to_string().contains("--unknown-flag"));
    assert_eq!(failure.exit_code(), 2);
}

#[test]
fn help_is_not_an_error_and_exits_with_zero() {
    let help = parse(&["check", "--help"]).expect_err("--help stops the run");
    assert_eq!(help.exit_code(), 0);
    assert!(help.to_string().contains("tools repo check"));
}

#[test]
fn every_entity_is_a_sub_noun_with_both_verbs() {
    for entity in [
        Entity::Settings,
        Entity::Labels,
        Entity::Milestones,
        Entity::Rulesets,
    ] {
        let check = parse(&[entity.noun(), "check"]).expect("valid");
        assert_eq!(check.entity(), Some(entity));
        assert_eq!(check.mode(), RepoSyncMode::Check);
        let sync = parse(&[entity.noun(), "sync", "--repo", "web"]).expect("valid");
        assert_eq!(sync.mode(), RepoSyncMode::Apply);
        assert_eq!(sync.repos(), &["web"]);
        let bare = parse(&[entity.noun()]).expect_err("a bare entity is not a run");
        assert_eq!(bare.exit_code(), 2);
    }
    assert_eq!(parse(&["check"]).expect("valid").entity(), None);
    assert_eq!(parse(&["sync"]).expect("valid").entity(), None);
}

#[test]
fn the_removed_scope_flags_exit_2_naming_the_sub_noun() {
    for verb in ["check", "sync"] {
        for noun in ["settings", "labels", "milestones", "rulesets"] {
            let flag = format!("--{noun}");
            let failure = parse(&[verb, &flag]).expect_err("removed");
            assert_eq!(failure.exit_code(), 2);
            let text = failure.to_string();
            assert!(text.contains(&format!("`{flag}` was removed")), "{text}");
            assert!(
                text.contains(&format!("tools repo {noun} {verb}")),
                "{text}"
            );
        }
        let both = parse(&[verb, "--labels", "--milestones"]).expect_err("removed");
        let text = both.to_string();
        assert!(
            text.contains(&format!("tools repo labels {verb}")),
            "{text}"
        );
        assert!(
            text.contains(&format!("tools repo milestones {verb}")),
            "{text}"
        );
        let project =
            parse(&[verb, "--project"]).expect_err("the Project moved to `tools project settings`");
        assert_eq!(project.exit_code(), 2);
    }
    let on_a_noun = parse(&["labels", "sync", "--labels"]).expect_err("no flags on a sub-noun");
    assert_eq!(on_a_noun.exit_code(), 2);
}

#[test]
fn the_removed_flags_are_hidden_from_the_help() {
    let help = parse(&["sync", "--help"]).expect_err("--help stops the run");
    assert!(!help.to_string().contains("--labels"), "{help}");
    let group = parse(&["--help"])
        .expect_err("--help stops the run")
        .to_string();
    for noun in ["settings", "labels", "milestones", "rulesets"] {
        assert!(group.contains(noun), "{group}");
    }
}

#[test]
fn shared_flags_parse_before_or_after_the_verb() {
    assert!(parse(&["--config", "tools.toml", "--repo", "web", "check"]).is_ok());
    assert!(
        parse(&[
            "check",
            "--config",
            "tools.toml",
            "--repo",
            "web",
            "--org",
            "acme"
        ])
        .is_ok()
    );
}

#[test]
fn accepts_repository_target_and_config_overrides() {
    let arguments = parse(&["sync", "--owner", "my-org", "--repo", "my-repo"])
        .expect("target overrides are valid");
    assert_eq!(arguments.owner(), Some("my-org"));
    assert_eq!(arguments.repos(), &["my-repo"]);
    assert!(parse(&["sync", "--config", "custom-tools.toml"]).is_ok());
}

#[test]
fn accepts_multiple_repo_arguments() {
    let arguments =
        parse(&["sync", "--repo", "repo-a", "--repo", "repo-b"]).expect("multiple --repo is valid");
    assert_eq!(arguments.repos(), &["repo-a", "repo-b"]);
}

#[test]
fn accepts_org_and_multiple_repos() {
    let arguments = parse(&[
        "sync", "--org", "my-org", "--repo", "repo-a", "--repo", "repo-b",
    ])
    .expect("org and multiple repos are valid");
    assert_eq!(arguments.owner(), Some("my-org"));
    assert_eq!(arguments.repos(), &["repo-a", "repo-b"]);
}
