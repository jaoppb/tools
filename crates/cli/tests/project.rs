//! The command line tests for `tools project create` and `tools project cards|settings check|sync`.
#![cfg(feature = "project")]

use tools::cli::{Invocation, UsageError, parse as parse_command_line};
use tools::project::cli::{Arguments, Part};
use tools_core::application::{Mode, SettingsMode};

fn parse(words: &[&str]) -> Result<Arguments, UsageError> {
    group(
        &std::iter::once("cards")
            .chain(words.iter().copied())
            .collect::<Vec<_>>(),
    )
}

fn group(words: &[&str]) -> Result<Arguments, UsageError> {
    let command_line = ["tools", "project"]
        .into_iter()
        .chain(words.iter().copied())
        .map(str::to_owned);
    match parse_command_line(command_line)? {
        Invocation::Project(arguments) => Ok(arguments),
        _ => unreachable!("a project command line parses to the project group"),
    }
}

#[test]
fn a_noun_and_a_verb_are_required() {
    let failure = group(&[]).expect_err("a bare group is not a run");
    assert_eq!(failure.exit_code(), 2);
    let failure = parse(&[]).expect_err("a bare noun is not a run");
    assert_eq!(failure.exit_code(), 2);
    let failure = group(&["settings"]).expect_err("a bare noun is not a run");
    assert_eq!(failure.exit_code(), 2);
}

#[test]
fn the_old_verbs_are_removed_and_name_their_replacement() {
    for verb in ["check", "sync"] {
        let failure = group(&[verb, "--project", "1"]).expect_err("removed");
        assert_eq!(failure.exit_code(), 2);
        let text = failure.to_string();
        assert!(
            text.contains(&format!("tools project cards {verb}")),
            "{text}"
        );
        assert!(
            text.contains(&format!("tools project settings {verb}")),
            "{text}"
        );
    }
}

#[test]
fn settings_parse_both_verbs() {
    let check = group(&["settings", "check"]).expect("valid");
    assert_eq!(check.part(), Part::Settings);
    assert_eq!(check.settings_mode(), SettingsMode::Check);
    let sync = group(&["settings", "sync", "--project", "10"]).expect("valid");
    assert_eq!(sync.settings_mode(), SettingsMode::Apply);
    let explain = group(&["settings", "check", "--explain", "1"]).expect_err("cards only");
    assert!(explain.to_string().contains("--explain"));
}

#[test]
fn create_is_a_project_verb_with_a_dry_run_and_no_project_flag() {
    let create = group(&["create"]).expect("valid");
    assert_eq!(create.part(), Part::Settings);
    assert!(create.creates());
    assert!(!create.dry_run());
    assert!(group(&["create", "--dry-run"]).expect("valid").dry_run());
    let project = group(&["create", "--project", "3"]).expect_err("no number");
    assert!(project.to_string().contains("--project"));
    assert!(group(&["cards", "create"]).is_err(), "cards cannot create");
    let moved = group(&["settings", "create"]).expect_err("create moved to the group");
    assert_eq!(moved.exit_code(), 2);
    assert!(!group(&["settings", "sync"]).expect("valid").creates());
}

#[test]
fn create_resolves_the_declaration_without_a_project_and_the_file_to_write() {
    let config = config_file(
        "create",
        "[github.repository]\nowner = \"jaoppb\"\nname = \"tools\"\n\n[github.project]\ntitle = \"Tools\"\n",
    );
    let path = config.to_str().expect("a utf-8 path");
    let (target, spec, repos, file) = group(&["create", "--config", path])
        .expect("valid")
        .resolve_create()
        .expect("resolves");
    assert_eq!(target.project(), None);
    assert_eq!(spec.number, None);
    assert_eq!(spec.title.as_deref(), Some("Tools"));
    assert_eq!(repos.len(), 1);
    assert_eq!(file, config);

    let failure = group(&["settings", "check", "--config", path])
        .expect("valid")
        .resolve_settings()
        .expect_err("no Project yet");
    assert!(
        failure.to_string().contains("tools project create"),
        "{failure}"
    );
}

#[test]
fn cards_is_the_card_moves() {
    assert_eq!(parse(&["check"]).expect("valid").part(), Part::Cards);
}

#[test]
fn settings_resolve_the_declared_project_and_the_targets_to_link() {
    let config = config_file(
        "settings",
        "[github.repository]\nowner = \"jaoppb\"\nname = \"tools\"\n\n[github.project]\nnumber = 10\ntitle = \"Tools\"\n",
    );
    let path = config.to_str().expect("a utf-8 path");
    let (target, spec, repos) = group(&["settings", "check", "--config", path])
        .expect("valid")
        .resolve_settings()
        .expect("resolves");
    assert_eq!(target.project(), Some(10));
    assert_eq!(spec.title.as_deref(), Some("Tools"));
    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].name(), "tools");

    let (_, spec, repos) = group(&[
        "settings",
        "check",
        "--config",
        path,
        "--project",
        "11",
        "--repo",
        "a",
        "--repo",
        "b",
    ])
    .expect("valid")
    .resolve_settings()
    .expect("resolves");
    assert_eq!(spec.number, Some(11));
    assert_eq!(repos.len(), 2);
}

#[test]
fn settings_without_a_project_table_say_what_to_add() {
    let config = config_file(
        "nosettings",
        "[github.repository]\nowner = \"jaoppb\"\nname = \"tools\"\n",
    );
    let text = group(&[
        "settings",
        "check",
        "--config",
        config.to_str().expect("utf-8"),
    ])
    .expect("valid")
    .resolve_settings()
    .expect_err("nothing declared")
    .to_string();
    assert!(text.contains("no [github.project]"), "{text}");
}

#[test]
fn sync_means_apply() {
    let arguments = parse(&["sync"]).expect("sync is valid");
    assert_eq!(arguments.mode(), Mode::Apply);
}

#[test]
fn check_means_preview() {
    let arguments = parse(&["check"]).expect("check is valid");
    assert_eq!(arguments.mode(), Mode::Preview);
}

#[test]
fn an_unknown_flag_is_a_usage_error_naming_it() {
    let failure = parse(&["sync", "--force"]).expect_err("--force is unknown");
    assert!(failure.to_string().contains("--force"));
    assert_eq!(failure.exit_code(), 2);
    let dry_run = parse(&["sync", "--dry-run"]).expect_err("--dry-run is gone");
    assert!(dry_run.to_string().contains("--dry-run"));
    let extra = parse(&["check", "now"]).expect_err("a second argument is unknown");
    assert!(extra.to_string().contains("now"));
}

#[test]
fn help_is_not_an_error_and_exits_with_zero() {
    let help = parse(&["check", "--help"]).expect_err("--help stops the run");
    assert_eq!(help.exit_code(), 0);
    assert!(help.to_string().contains("tools project cards check"));
}

#[test]
fn accepts_target_overrides_and_config() {
    assert!(
        parse(&[
            "sync",
            "--owner",
            "jaoppb",
            "--repo",
            "tools",
            "--project",
            "1"
        ])
        .is_ok()
    );
    assert!(parse(&["check", "--config", "tools.toml"]).is_ok());
    let config = config_file(
        "multi",
        "[github.repository]\nowner = \"jaoppb\"\nname = \"app\"\n\n[workflow]\nextends = \"builtin:tools\"\n",
    );
    let multi = parse(&[
        "check",
        "--config",
        config.to_str().expect("a utf-8 path"),
        "--owner",
        "jaoppb",
        "--repo",
        "app",
        "--repo",
        "web",
        "--project",
        "1",
    ])
    .expect("multiple repo flags parse");
    let (target, workflow) = multi.resolve().expect("resolves multi-repo target");
    assert_eq!(target.repos().len(), 2);
    assert_eq!(workflow.statuses().iter().count(), 5);
}

fn config_file(name: &str, text: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("tools-57-cli-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temp dir");
    let path = dir.join("tools.toml");
    std::fs::write(&path, text).expect("the config is written");
    path
}

#[test]
fn without_a_workflow_block_the_run_says_what_to_add() {
    let config = config_file(
        "bare",
        "[github.repository]\nowner = \"jaoppb\"\nname = \"app\"\n\n[github.project]\nnumber = 1\n",
    );
    let arguments = parse(&[
        "check",
        "--config",
        config.to_str().expect("a utf-8 path"),
        "--owner",
        "jaoppb",
        "--repo",
        "app",
        "--project",
        "1",
    ])
    .expect("the flags parse");
    let failure = arguments.resolve().expect_err("no workflow");
    let text = failure.to_string();
    assert!(text.contains("no [workflow] block"), "{text}");
    assert!(text.contains("builtin:cosmo"), "{text}");
}

#[test]
fn a_missing_project_is_reported_before_a_missing_workflow() {
    let config = config_file(
        "noproject",
        "[github.repository]\nowner = \"jaoppb\"\nname = \"app\"\n",
    );
    let arguments = parse(&["check", "--config", config.to_str().expect("a utf-8 path")])
        .expect("the flags parse");
    let text = arguments.resolve().expect_err("no project").to_string();
    assert!(text.contains("project number is required"), "{text}");
}

#[test]
fn explain_names_an_issue_on_check_only() {
    let arguments = parse(&["check", "--explain", "repo#57"]).expect("check explains");
    assert_eq!(arguments.explain(), Some("repo#57"));
    assert_eq!(parse(&["check"]).expect("valid").explain(), None);
    let failure = parse(&["sync", "--explain", "57"]).expect_err("sync does not explain");
    assert!(failure.to_string().contains("--explain"));
}
