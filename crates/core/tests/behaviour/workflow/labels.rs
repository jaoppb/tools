//! The `labels = { add, remove }` action of a status rule (#78).

use tools_core::adapters::memory::MemoryProject;
use tools_core::application::{Mode, Sync};
use tools_core::config::load_from_str;
use tools_core::domain::{Card, Facts, Labels, Lifecycle, Standing};
use tools_core::workflow::{LoadError, Violation, Workflow};

use crate::support::{number, snapshot, status_name};
use crate::workflow::support::{Remote, decision, evaluate};

const DECLARED: &str = r#"
[github.repository]
owner = "o"
name = "n"

[github.labels]
items = [
    { name = "type:chore", color = "ffffff" },
    { name = "type:feat", color = "ffffff" },
    { name = "wip", color = "ffffff" },
]
"#;

const BLANK: &str = "[workflow]\nstatuses = [\"Backlog\", \"Done\"]\n";

fn rules(extra: &str) -> String {
    format!("{DECLARED}\n{BLANK}\n{extra}")
}

fn load(extra: &str) -> Result<Workflow, LoadError> {
    let config = load_from_str(&rules(extra)).map_err(|error| match error {
        tools_core::config::ConfigError::Workflow { source, .. } => *source,
        other => panic!("unexpected {other}"),
    })?;
    Ok(config.workflow().expect("compiles").expect("has a block"))
}

fn card(raw: u64, status: &str, lifecycle: Lifecycle, labels: &[&str]) -> Card {
    Card::new(number(raw), Standing::new(status_name(status), lifecycle))
        .with_facts(Facts::new(Labels::from_names(labels.iter().copied())))
}

const UNTYPED: &str = r#"
[[workflow.status]]
id = "untyped"
when = '!issue.labels.exists(l, l == "type:feat" || l == "type:chore")'
labels = { add = ["type:chore"] }

[[workflow.status]]
id = "closed"
when = 'issue.state == "closed"'
set = "Done"
labels = { remove = ["wip"] }

[[workflow.status]]
id = "rest"
when = 'true'
set = "@current"
"#;

#[test]
fn a_labels_only_rule_does_not_decide_the_status_and_every_match_adds_up() {
    let workflow = load(UNTYPED).expect("loads");
    let board = snapshot(vec![card(1, "Backlog", Lifecycle::Closed, &["wip"])], &[]);
    let evaluation = evaluate(&workflow, &board, &Remote::default());
    let got = decision(&evaluation, &number(1));
    assert_eq!(got.destination().to_string(), "Done");
    assert_eq!(
        got.fired().map(ToString::to_string).as_deref(),
        Some("closed")
    );
    let change = got.labels().expect("labels change");
    assert_eq!(change.added(), ["type:chore"]);
    assert_eq!(change.removed(), ["wip"]);
    assert_eq!(change.result(), ["type:chore"]);
}

#[test]
fn adding_a_present_label_and_removing_an_absent_one_is_no_change() {
    let workflow = load(
        "[[workflow.status]]\nid = \"r\"\nwhen = 'true'\nlabels = { add = [\"type:chore\"], remove = [\"wip\"] }\n",
    )
    .expect("loads");
    let board = snapshot(
        vec![card(1, "Backlog", Lifecycle::Open, &["Type:Chore"])],
        &[],
    );
    let evaluation = evaluate(&workflow, &board, &Remote::default());
    assert!(decision(&evaluation, &number(1)).labels().is_none());
}

#[test]
fn rules_that_add_and_remove_the_same_label_freeze_the_card() {
    let workflow = load(
        "[[workflow.status]]\nid = \"a\"\nwhen = 'true'\nlabels = { add = [\"wip\"] }\n\n\
         [[workflow.status]]\nid = \"b\"\nwhen = 'true'\nset = \"Done\"\nlabels = { remove = [\"wip\"] }\n",
    )
    .expect("loads");
    let board = snapshot(vec![card(1, "Backlog", Lifecycle::Open, &[])], &[]);
    let evaluation = evaluate(&workflow, &board, &Remote::default());
    let got = decision(&evaluation, &number(1));
    assert!(matches!(
        got.violation(),
        Some(Violation::LabelConflict { .. })
    ));
    assert!(got.labels().is_none());
    assert_eq!(got.destination().to_string(), "Backlog");
}

#[test]
fn sync_writes_the_final_set_once_and_a_second_run_has_nothing_to_do() {
    let workflow = load(UNTYPED).expect("loads");
    let board = snapshot(vec![card(1, "Backlog", Lifecycle::Closed, &["wip"])], &[]);
    let mut sync = Sync::new(MemoryProject::new(board), workflow);
    let preview = sync.run(Mode::Preview).expect("reads");
    assert!(preview.pending());
    assert_eq!(
        preview.to_string(),
        "#1 labels +type:chore -wip (untyped, closed)\n\
         #1 Backlog -> Done (closed)\n\
         0 kept, 1 moved, 1 relabeled, 0 frozen (check, nothing written)\n"
    );
    let applied = sync.run(Mode::Apply).expect("writes");
    assert_eq!(applied.relabeled(), 1);
    let after = sync.run(Mode::Preview).expect("reads");
    assert!(!after.pending());
    assert_eq!(after.relabeled(), 0);
}

#[test]
fn explain_shows_the_label_actions_and_the_resulting_change() {
    let workflow = load(UNTYPED).expect("loads");
    let board = snapshot(vec![card(1, "Backlog", Lifecycle::Open, &["wip"])], &[]);
    let evaluation = evaluate(&workflow, &board, &Remote::default());
    let text = decision(&evaluation, &number(1)).explain().to_string();
    assert!(text.contains("labels: +type:chore (untyped)"), "{text}");
    assert!(text.contains("=> labels +type:chore"), "{text}");
    assert!(text.contains("=> set Done, labels -wip"), "{text}");
}

#[test]
fn a_label_that_is_not_declared_is_rejected_where_it_is_written() {
    let error =
        load("[[workflow.status]]\nid = \"r\"\nwhen = 'true'\nlabels = { add = [\"nope\"] }\n")
            .expect_err("undeclared");
    assert!(
        matches!(error.root(), LoadError::UndeclaredLabel { .. }),
        "{error}"
    );
    assert!(error.location().is_some());
}

#[test]
fn naming_a_label_without_any_declared_is_rejected() {
    let toml = format!(
        "{BLANK}\n[[workflow.status]]\nid = \"r\"\nwhen = 'true'\nlabels = {{ add = [\"wip\"] }}\n"
    );
    assert!(load_from_str(&toml).is_err());
}

#[test]
fn a_rule_with_no_action_or_with_one_label_both_ways_is_rejected() {
    let none = load("[[workflow.status]]\nid = \"r\"\nwhen = 'true'\n").expect_err("no action");
    assert!(matches!(none.root(), LoadError::NoAction(_)), "{none}");
    let both = load(
        "[[workflow.status]]\nid = \"r\"\nwhen = 'true'\nlabels = { add = [\"wip\"], remove = [\"wip\"] }\n",
    )
    .expect_err("both ways");
    assert!(
        matches!(both.root(), LoadError::LabelBothWays { .. }),
        "{both}"
    );
}

#[test]
fn the_presets_ship_no_label_action() {
    for name in ["cosmo", "tools"] {
        let workflow = Workflow::from_toml(&format!("[workflow]\nextends = \"builtin:{name}\"\n"))
            .expect("loads");
        let board = snapshot(vec![card(1, "Backlog", Lifecycle::Open, &[])], &[]);
        let evaluation = evaluate(&workflow, &board, &Remote::default());
        assert!(decision(&evaluation, &number(1)).labels().is_none());
    }
}
