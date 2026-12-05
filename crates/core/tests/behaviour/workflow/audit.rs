//! `[[workflow.audit]]`: loading, `each`, message templates, the triage gaps,
//! `builtin:tools`, a run without a Project, freezing and `--explain`.

use tools_core::adapters::memory::{MemoryIssues, MemoryProject};
use tools_core::application::Audit;
use tools_core::domain::{IssueTree, Snapshot, TreeIssue};
use tools_core::workflow::{LoadError, RuleResult, Workflow};

use crate::support::audit::{
    blocked_by, epic, in_milestone, lines, lines_under, lines_with, story, survey,
};
use crate::support::{number, status_name};

const BLANK: &str = "[workflow]\nstatuses = [\"Todo\"]\n";

fn load(extra: &str) -> Result<Workflow, LoadError> {
    Workflow::from_toml(&format!("{BLANK}{extra}"))
}

fn audit_rule(when: &str, message: &str) -> String {
    format!("\n[[workflow.audit]]\nid = \"r\"\nwhen = '{when}'\nmessage = \"{message}\"\n")
}

#[test]
fn a_hole_is_name_checked_and_located_at_load() {
    let error = load(&audit_rule("true", "see {nope}")).expect_err("unknown name");
    assert!(
        matches!(error.root(), LoadError::Unknown { name, .. } if name == "nope"),
        "{error}"
    );
    assert_eq!(error.location().map(|(line, _)| line), Some(7));
}

#[test]
fn an_unbalanced_brace_is_a_template_error() {
    for message in ["open { here", "close } here", "empty {} hole"] {
        let error = load(&audit_rule("true", message)).expect_err(message);
        assert!(
            matches!(error.root(), LoadError::Template { .. }),
            "{message}: {error}"
        );
    }
    load(&audit_rule("true", "{{literal}} braces")).expect("doubled braces are text");
}

#[test]
fn it_exists_only_in_a_rule_with_each() {
    let error = load(&audit_rule("it == 1", "x")).expect_err("no each, no it");
    assert!(matches!(error.root(), LoadError::Unknown { name, .. } if name == "it"));
    load("\n[[workflow.audit]]\nid = \"r\"\neach = 'issue.labels'\nwhen = 'it == \"x\"'\nmessage = \"{it}\"\n")
        .expect("each binds it");
    let error = load("\n[workflow.facts]\nit = 'true'\n").expect_err("it is reserved");
    assert!(matches!(error.root(), LoadError::ReservedFact(name) if name == "it"));
}

#[test]
fn a_duplicate_audit_id_is_rejected_and_a_local_one_shadows_the_preset() {
    let twice = format!("{}{}", audit_rule("true", "a"), audit_rule("true", "b"));
    let error = load(&twice).expect_err("duplicate id");
    assert!(matches!(error.root(), LoadError::DuplicateRule(id) if id == "r"));
    let shadow = "\n[[workflow.audit]]\nid = \"no-area\"\nwhen = 'false'\nmessage = \"off\"\n";
    let broken = survey(vec![
        epic(1),
        crate::support::audit::labelled(story(10, 1), &["type:feat"]),
    ]);
    assert_eq!(lines(&broken), ["#10 no-area: no area label"]);
    assert!(lines_with(&broken, shadow).is_empty());
}

#[test]
fn each_reports_one_line_per_matching_element() {
    let blocker = in_milestone(story(11, 2), "v1.1");
    let tree = survey(vec![
        epic(1),
        in_milestone(epic(2), "v1.1"),
        blocked_by(story(10, 1), &[11]),
        blocked_by(story(12, 1), &[11]),
        blocker,
    ]);
    assert_eq!(
        lines(&tree),
        [
            "#11 blocks-earlier-release: blocks #10, which is in an earlier release",
            "#11 blocks-earlier-release: blocks #12, which is in an earlier release",
        ]
    );
}

#[test]
fn a_failing_audit_rule_freezes_the_issue_and_hides_its_other_findings() {
    let extra = "\n[[workflow.audit]]\nid = \"broken\"\nwhen = 'issue.fields.Nope > 1'\nmessage = \"never\"\n";
    let tree = survey(vec![
        epic(1),
        crate::support::audit::labelled(story(10, 1), &["type:feat"]),
    ]);
    let found = lines_with(&tree, extra);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found
            .iter()
            .all(|line| line.contains(" frozen: audit \"broken\" failed: ")),
        "{found:?}"
    );
}

/// Cards with nothing triaged: the cosmo gap rules fire on open cards only.
fn untriaged(effort: Option<u8>) -> Vec<String> {
    let issues = vec![epic(1), story(10, 1)];
    let mut card = tools_core::domain::Card::new(
        number(10),
        tools_core::domain::Standing::new(
            status_name("Backlog"),
            tools_core::domain::Lifecycle::Open,
        ),
    );
    if let Some(points) = effort {
        card = card.with_facts(
            tools_core::domain::Facts::default()
                .with_priority(tools_core::domain::Priority::new("P1"))
                .with_effort(tools_core::domain::Effort::new(points)),
        );
    }
    let epic_card = crate::support::open_card(1, "Backlog");
    let project = MemoryProject::new(Snapshot::new(
        tools_core::domain::Cards::new(vec![epic_card, card]),
        tools_core::domain::Closing::default(),
    ));
    Audit::new(
        MemoryIssues::new(IssueTree::new(issues)),
        Some(project.clone()),
        project,
        crate::support::audit::cosmo_with(""),
    )
    .run()
    .expect("in memory")
    .lines()
    .to_vec()
}

#[test]
fn cosmo_reports_the_triage_gaps_of_an_open_card() {
    assert_eq!(
        untriaged(None),
        [
            "#10 no-priority: needs triage: no Priority",
            "#10 no-effort: needs triage: no Effort",
        ]
    );
    assert_eq!(
        untriaged(Some(13)),
        ["#10 effort-over-limit: Effort 13 is above 8: split the story"]
    );
    assert!(untriaged(Some(8)).is_empty());
}

fn tools() -> Workflow {
    Workflow::from_toml("[workflow]\nextends = \"builtin:tools\"\n").expect("the preset loads")
}

#[test]
fn builtin_tools_has_no_parent_membership_or_gap_rules() {
    assert_eq!(
        tools().audit_ids(),
        [
            "not-one-type",
            "no-area",
            "no-milestone",
            "unreadable-milestone",
            "invalid-milestone-format",
            "blocks-earlier-release",
            "blocked-by-cycle",
        ]
    );
    let orphan = TreeIssue::new(number(10), tools_core::domain::Lifecycle::Open)
        .with_labels(crate::support::audit::labels(&[
            "type:chore",
            "area:tooling",
        ]))
        .with_milestone(tools_core::domain::Milestone::new("v1"));
    let found = lines_under(
        &crate::support::audit::survey_with_members(vec![orphan], &[]),
        tools(),
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn without_a_project_membership_never_fires() {
    let issues = vec![epic(1), story(10, 1)];
    let report = Audit::new(
        MemoryIssues::new(IssueTree::new(issues)),
        None::<MemoryProject>,
        MemoryProject::new(Snapshot::default()),
        crate::support::audit::cosmo_with(""),
    )
    .run()
    .expect("in memory");
    assert!(report.lines().is_empty(), "{:?}", report.lines());
}

#[test]
fn explain_shows_every_audit_rule_and_the_rendered_messages() {
    let tree = vec![
        epic(1),
        in_milestone(epic(2), "v1.1"),
        blocked_by(story(10, 1), &[11]),
        in_milestone(story(11, 2), "v1.1"),
    ];
    let members: Vec<u64> = vec![1, 2, 10, 11];
    let project = MemoryProject::new(Snapshot::new(
        tools_core::domain::Cards::new(
            members
                .iter()
                .map(|raw| crate::support::open_card(*raw, "Backlog"))
                .collect(),
        ),
        tools_core::domain::Closing::default(),
    ));
    let report = Audit::new(
        MemoryIssues::new(IssueTree::new(tree)),
        Some(project.clone()),
        project,
        crate::support::audit::cosmo_with(""),
    )
    .run()
    .expect("in memory");
    let explained = report.explain(|issue| issue.value() == 11);
    let [explain] = explained.as_slice() else {
        panic!("one issue")
    };
    assert_eq!(
        explain.results_of("blocks-earlier-release"),
        [&RuleResult::Fired]
    );
    let text = explain.to_string();
    assert!(text.starts_with("#11: audit\n"), "{text}");
    assert!(
        text.contains("[FIRED      ] blocks-earlier-release[#10]: ")
            && text.contains("=> blocks #10, which is in an earlier release"),
        "{text}"
    );
    assert!(
        text.contains("[no         ] no-area: !has_area => no area label"),
        "{text}"
    );
}
