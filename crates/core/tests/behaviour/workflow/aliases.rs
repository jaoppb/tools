//! Status column aliases: `statuses = [{ name, column }]` (#88).

use tools_core::domain::{Card, Facts, Labels, Lifecycle, Standing};
use tools_core::workflow::{LoadError, Workflow};

use crate::support::{number, snapshot, status_name};
use crate::workflow::support::{Remote, decision, evaluate};

const BOARD: &str = r#"
[workflow]
statuses = ["Backlog", { name = "In progress", column = "Doing" }, "Done"]

[[workflow.status]]
id = "closed"
when = 'issue.state == "closed"'
set = "Done"

[[workflow.status]]
id = "started"
when = 'issue.status == "In progress"'
set = "Done"
"#;

fn card(status: &str) -> Card {
    Card::new(
        number(1),
        Standing::new(status_name(status), Lifecycle::Open),
    )
    .with_facts(Facts::new(Labels::from_names(Vec::<&str>::new())))
}

#[test]
fn a_status_with_a_column_loads_next_to_plain_ones() {
    let workflow = Workflow::from_toml(BOARD).expect("loads");
    let statuses = workflow.statuses();
    assert_eq!(
        statuses.from_column("Doing").expect("column"),
        "In progress"
    );
    assert_eq!(
        statuses.from_column("Backlog").expect("own name"),
        "Backlog"
    );
    assert!(statuses.from_column("In progress").is_err());
}

#[test]
fn rules_see_the_workflow_name_not_the_column() {
    let workflow = Workflow::from_toml(BOARD).expect("loads");
    let board = snapshot(vec![card("In progress")], &[]);
    let evaluation = evaluate(&workflow, &board, &Remote::default());
    let moved = decision(&evaluation, &number(1));
    assert_eq!(
        moved.explain().to_string().lines().next(),
        Some("#1: In progress (Doing) -> Done")
    );
}

#[test]
fn explain_names_the_column_only_for_an_aliased_status() {
    let workflow = Workflow::from_toml(BOARD).expect("loads");
    let board = snapshot(vec![card("Backlog")], &[]);
    let evaluation = evaluate(&workflow, &board, &Remote::default());
    let text = decision(&evaluation, &number(1)).explain().to_string();
    assert_eq!(text.lines().next(), Some("#1: Backlog -> Backlog"));
}

#[test]
fn bad_aliases_are_load_errors() {
    let shared = Workflow::from_toml("[workflow]\nstatuses = [{ name = \"A\", column = \"X\" }, { name = \"B\", column = \"X\" }]\n")
        .expect_err("shared column");
    assert!(matches!(shared.root(), LoadError::DuplicateColumn(column) if column == "X"));
    let taken =
        Workflow::from_toml("[workflow]\nstatuses = [{ name = \"A\", column = \"B\" }, \"B\"]\n")
            .expect_err("alias is another status");
    assert!(matches!(taken.root(), LoadError::ColumnIsStatus { .. }));
    let blank = Workflow::from_toml("[workflow]\nstatuses = [{ name = \"A\", column = \" \" }]\n")
        .expect_err("blank column");
    assert!(matches!(blank.root(), LoadError::BlankColumn(_)));
    Workflow::from_toml("[workflow]\nstatuses = [{ name = \"A\", column = \"A\" }]\n")
        .expect("an alias equal to its own name is a no-op");
}
