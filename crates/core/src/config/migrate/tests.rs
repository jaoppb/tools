use super::*;
use crate::config::{ConfigError, load_from_str};

const HEAD: &str = "[github.repository]\nowner = 'o'\nname = 'n'\n";

fn migrated(extra: &str) -> Migration {
    migrate(&format!("{HEAD}{extra}")).expect("migrates")
}

fn loads(text: &str) -> crate::config::Config {
    load_from_str(text).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

#[test]
fn the_default_toggles_become_cosmo_with_a_relaxed_gate() {
    let migration = migrated("[github.issues.rules]\ncycle = true\n");
    let config = loads(&migration.text);
    assert!(migration.text.contains("extends = \"builtin:cosmo\""));
    assert!(
        migration
            .text
            .contains("triaged = \"has_type && has_area && issue.milestone != null\"")
    );
    assert!(migration.text.contains("# Ready gate of the old toggles"));
    assert!(config.workflow().expect("compiles").is_some());
}

#[test]
fn priority_and_effort_on_keep_the_strict_cosmo_gate_untouched() {
    let migration = migrated("[github.issues.rules]\npriority = true\neffort = true\n");
    loads(&migration.text);
    assert!(!migration.text.contains("triaged"));
}

#[test]
fn a_single_enabled_toggle_keeps_only_its_term() {
    let migration = migrated("[github.issues.rules]\neffort = true\n");
    loads(&migration.text);
    assert!(migration.text.contains("has(issue.fields.Effort)"));
    assert!(!migration.text.contains("has(issue.fields.Priority)"));
}

#[test]
fn no_parent_and_no_membership_pick_the_standalone_preset() {
    let migration = migrated("[github.issues.rules]\nmembership = false\nrequire_parent = false\n");
    loads(&migration.text);
    assert!(migration.text.contains("extends = \"builtin:tools\""));
    assert!(!migration.text.contains("triaged"));
    let one_side = migrated("[github.issues.rules]\nmembership = false\n");
    assert!(one_side.text.contains("extends = \"builtin:cosmo\""));
}

#[test]
fn standalone_with_effort_gets_the_limit_the_old_gate_used() {
    let migration =
        migrated("[github.issues.rules]\nmembership = false\nparent = false\neffort = true\n");
    loads(&migration.text);
    assert!(migration.text.contains("effort_limit = 8"));
}

#[test]
fn area_prefixes_and_milestone_format_become_params_only_when_not_default() {
    let custom = migrated(
        "[github.issues.rules]\narea_prefixes = ['area:', 'domain:']\nmilestone_format = 'any'\n",
    );
    loads(&custom.text);
    assert!(
        custom
            .text
            .contains("area_prefix = [\"area:\", \"domain:\"]")
    );
    assert!(custom.text.contains("milestone_format = \"any\""));
    let default =
        migrated("[github.issues.rules]\narea_prefixes = ['area:']\nmilestone_format = 'semver'\n");
    assert!(!default.text.contains("[workflow.params]"));
}

#[test]
fn the_rules_table_goes_and_comments_survive() {
    let migration = migrated(
        "[github.project]\nnumber = 1 # keep me\n\n[github.issues.rules]\nlabels = true # inline\n",
    );
    assert!(migration.text.contains("number = 1 # keep me"));
    assert!(
        !migration.text.contains("[github.issues"),
        "{}",
        migration.text
    );
    assert!(!migration.text.contains("labels = true"));
    loads(&migration.text);
}

#[test]
fn an_off_toggle_shadows_the_preset_audit_rules_it_switched() {
    let migration = migrated(
        "[github.issues.rules]\nrelease = false\ncycle = false\npriority = true\neffort = true\n",
    );
    let config = loads(&migration.text);
    let workflow = config.workflow().expect("compiles").expect("has a block");
    let ids = workflow.audit_ids();
    for id in [
        "parent-earlier-release",
        "blocks-earlier-release",
        "blocked-by-cycle",
    ] {
        assert!(ids.contains(&id), "{id}");
        assert!(
            migration
                .text
                .contains(&format!("id = \"{id}\"\nwhen = \"false\"")),
            "{}",
            migration.text
        );
    }
    assert!(!migration.text.contains("no-priority"));
    assert!(!migration.text.contains("\"no-parent\""));
}

#[test]
fn the_default_gap_toggles_shadow_the_cosmo_gap_rules() {
    let migration = migrated("[github.issues.rules]\n");
    loads(&migration.text);
    for id in ["no-priority", "no-effort", "effort-over-limit"] {
        assert!(migration.text.contains(&format!("id = \"{id}\"")), "{id}");
    }
}

#[test]
fn a_shadow_is_written_only_for_ids_the_preset_ships_and_once() {
    let migration = migrated(
        "[workflow]\nextends = \"builtin:tools\"\n\n[[workflow.audit]]\nid = \"no-area\"\nwhen = 'false'\nmessage = \"mine\"\n\n[github.issues.rules]\nlabels = false\nparent = false\nrequire_parent = false\nmembership = false\n",
    );
    loads(&migration.text);
    assert_eq!(migration.text.matches("\"no-area\"").count(), 1);
    assert!(migration.text.contains("id = \"not-one-type\""));
    assert!(!migration.text.contains("no-parent"));
    assert!(!migration.text.contains("not-in-project"));
}

#[test]
fn a_second_run_changes_nothing() {
    let first = migrated(
        "[github.project]\nnumber = 1\n[github.project.status_mapping]\nBacklog = 'Backlog'\n[github.issues.rules]\neffort = true\n",
    );
    assert!(first.changed());
    let second = migrate(&first.text).expect("migrates");
    assert!(!second.changed());
    assert_eq!(second.text, first.text);
}

#[test]
fn aliases_that_repeat_the_status_name_are_dropped() {
    let migration = migrated(
        "[github.project]\nnumber = 1\n[github.project.status_mapping]\n'In progress' = 'In progress'\n",
    );
    assert!(!migration.text.contains("status_mapping"));
    assert!(migration.text.contains("number = 1"));
    loads(&migration.text);
}

#[test]
fn a_renaming_alias_becomes_a_column_alias_on_the_preset_statuses() {
    let migration = migrated(
        "[workflow]\nextends = 'builtin:tools'\n[github.project.status_mapping]\n'To do' = 'Backlog'\nDone = 'Done'\n",
    );
    assert!(!migration.text.contains("status_mapping"));
    assert!(
        migration
            .text
            .contains("{ name = \"Backlog\", column = \"To do\" }")
    );
    assert!(migration.text.contains("\"In progress\""));
    let workflow = loads(&migration.text)
        .workflow()
        .expect("compiles")
        .expect("declared");
    let statuses = workflow.statuses();
    assert_eq!(statuses.from_column("To do").expect("column"), "Backlog");
    assert!(statuses.from_column("Backlog").is_err());
}

#[test]
fn a_renaming_alias_edits_the_declared_statuses_in_place() {
    let migration = migrated(
        "[workflow]\nstatuses = ['A', 'B']\n[github.project.status_mapping]\nbacklog = 'A'\n",
    );
    assert!(
        migration
            .text
            .contains("{ name = \"A\", column = \"backlog\" }")
    );
    assert!(migration.text.contains("'B'"));
    loads(&migration.text);
}

#[test]
fn a_renaming_alias_with_the_rules_table_uses_the_derived_workflow() {
    let migration = migrated(
        "[github.project.status_mapping]\nDoing = 'In progress'\n[github.issues.rules]\ncycle = true\n",
    );
    assert!(migration.text.contains("column = \"Doing\""));
    loads(&migration.text);
}

#[test]
fn an_alias_that_cannot_be_written_refuses_and_writes_nothing() {
    let no_workflow = migrate(&format!(
        "{HEAD}[github.project.status_mapping]\n'To do' = 'Backlog'\n"
    ))
    .expect_err("no workflow to carry it");
    assert!(matches!(no_workflow, MigrateError::Unaliasable(_)));
    assert!(no_workflow.to_string().contains("\"To do\" = \"Backlog\""));
    let unknown = migrate(&format!(
        "{HEAD}[workflow]\nextends = 'builtin:tools'\n[github.project.status_mapping]\nX = 'Nope'\n"
    ))
    .expect_err("undeclared status");
    assert!(unknown.to_string().contains("does not declare \"Nope\""));
    let shared = migrate(&format!(
        "{HEAD}[workflow]\nextends = 'builtin:tools'\n[github.project.status_mapping]\nX = 'Done'\nY = 'Done'\n"
    ))
    .expect_err("one column per status");
    assert!(matches!(shared, MigrateError::Unaliasable(_)));
}

#[test]
fn migrating_aliases_twice_changes_nothing() {
    let first = migrated(
        "[workflow]\nextends = 'builtin:tools'\n[github.project.status_mapping]\n'To do' = 'Backlog'\n",
    );
    let second = migrate(&first.text).expect("migrates");
    assert!(!second.changed());
}

#[test]
fn an_existing_workflow_keeps_its_block_and_loses_the_rules_table() {
    let text = format!(
        "{HEAD}[workflow]\nextends = \"builtin:tools\"\n[github.issues.rules]\neffort = true\n"
    );
    let migration = migrate(&text).expect("migrates");
    assert!(migration.changed());
    assert_eq!(
        migration.text,
        format!("{HEAD}[workflow]\nextends = \"builtin:tools\"\n")
    );
    loads(&migration.text);
}

#[test]
fn a_wrongly_typed_old_key_is_a_shape_error() {
    let error = migrate(&format!("{HEAD}[github.issues.rules]\neffort = 'yes'\n"))
        .expect_err("a string is not a boolean");
    assert!(matches!(error, MigrateError::Shape(_)));
    assert!(matches!(migrate("= bad"), Err(MigrateError::Syntax(_))));
}

#[test]
fn inspect_reports_every_removed_key_as_pending() {
    let old = inspect(&format!(
        "{HEAD}[github.project.status_mapping]\nDone = 'Done'\n[github.issues.rules]\ncycle = true\n"
    ))
    .expect("parses");
    assert_eq!(old.pending.len(), 2);
    let with_workflow = inspect(&format!(
        "{HEAD}[workflow]\nextends = \"builtin:cosmo\"\n[github.issues.rules]\ncycle = true\n"
    ))
    .expect("parses");
    assert_eq!(with_workflow.pending.len(), 1);
    assert_eq!(inspect(HEAD).expect("parses"), Report::default());
}

#[test]
fn loading_status_mapping_fails_naming_the_command() {
    let error = load_from_str(&format!(
        "{HEAD}[github.project.status_mapping]\nDone = 'Done'\n"
    ))
    .expect_err("removed key");
    assert!(matches!(error, ConfigError::RemovedStatusMapping { .. }));
    assert!(error.to_string().contains("tools config migrate"));
}

#[test]
fn loading_the_rules_table_fails_naming_the_command() {
    let error = load_from_str(&format!("{HEAD}[github.issues.rules]\ncycle = true\n"))
        .expect_err("removed key");
    assert!(matches!(error, ConfigError::RemovedIssuesRules { .. }));
    assert!(error.to_string().contains("tools config migrate"));
}

/// #92: the string shape `area_prefix` had before #58 made it a list.
const STRING_PREFIX: &str = "[workflow]\nextends = \"builtin:tools\"\n\n[workflow.params]\narea_prefix = \"area:\" # the old shape\ntype_prefix = \"type:\"\n";

#[test]
fn a_single_value_where_the_preset_has_a_list_is_pending() {
    let report = inspect(&format!("{HEAD}{STRING_PREFIX}")).expect("parses");
    assert_eq!(
        report.pending,
        ["[workflow.params] area_prefix is a single value where the preset has a list"]
    );
}

#[test]
fn migrate_wraps_it_in_a_list_keeping_its_comment_and_the_file_loads() {
    let migration = migrated(STRING_PREFIX);
    assert!(
        migration
            .text
            .contains("area_prefix = [\"area:\"] # the old shape\n"),
        "{}",
        migration.text
    );
    assert!(migration.text.contains("type_prefix = \"type:\"\n"));
    assert_eq!(
        migration.notes,
        ["[workflow.params] area_prefix -> a list, as the preset ships it"]
    );
    loads(&migration.text);
    let again = migrate(&migration.text).expect("migrates");
    assert!(!again.changed());
    assert!(inspect(&migration.text).expect("parses").pending.is_empty());
}

#[test]
fn an_inline_params_table_is_wrapped_too() {
    let migration =
        migrated("[workflow]\nextends = \"builtin:cosmo\"\nparams = { area_prefix = \"area:\" }\n");
    assert!(
        migration.text.contains("area_prefix = [\"area:\"]"),
        "{}",
        migration.text
    );
    loads(&migration.text);
}

#[test]
fn a_mismatch_a_list_does_not_fix_is_left_to_the_load_error() {
    for (params, extends) in [
        ("started = 3", "builtin:tools"),
        ("type_prefix = [\"type:\"]", "builtin:tools"),
        ("effort_limit = \"8\"", "builtin:cosmo"),
    ] {
        let text =
            format!("{HEAD}[workflow]\nextends = \"{extends}\"\n[workflow.params]\n{params}\n");
        assert!(
            inspect(&text).expect("parses").pending.is_empty(),
            "{params}"
        );
        assert!(!migrate(&text).expect("migrates").changed(), "{params}");
        let error = load_from_str(&text).expect_err(params);
        assert!(
            matches!(error, ConfigError::Workflow { .. }),
            "{params}: {error}"
        );
    }
}

#[test]
fn a_param_without_a_preset_is_never_wrapped() {
    let text = format!(
        "{HEAD}[workflow]\nstatuses = [\"Todo\"]\n[workflow.params]\narea_prefix = \"area:\"\n"
    );
    assert!(inspect(&text).expect("parses").pending.is_empty());
    assert!(!migrate(&text).expect("migrates").changed());
}
