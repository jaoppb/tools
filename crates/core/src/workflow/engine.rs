//! Dependency-ordered evaluation: parents first, cycles frozen, one pass.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::panic::AssertUnwindSafe;
use std::rc::Rc;

use cel::{Context, Program, Value};

use crate::domain::{IssueNumber, Snapshot, StatusName, Statuses};
use crate::workflow::audit::{Audit, AuditExplain, AuditTrace, IssueAudit};
use crate::workflow::config::{AuditRule, Rule, RuleId, Set, Workflow};
use crate::workflow::contain::contain;
use crate::workflow::explain::{Explain, RuleResult, RuleTrace};
use crate::workflow::helpers;
use crate::workflow::schema::ELEMENT;
use crate::workflow::subject::{FieldValue, ParentResolver, ResolveError, Subject};
use crate::workflow::template;

/// Why an issue was frozen: no status change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// The issue is in a parent cycle.
    Cycle,
    /// A parent could not be fetched.
    ParentUnreadable {
        /// The parent that could not be read.
        parent: IssueNumber,
        /// Why.
        error: ResolveError,
    },
    /// A parent is frozen, so its derived facts do not exist: the child
    /// cannot be evaluated either.
    ParentFrozen {
        /// The frozen parent.
        parent: IssueNumber,
    },
    /// A fact or a `when` failed to evaluate.
    Eval {
        /// `fact "x"` or `rule "x"`.
        origin: String,
        /// The interpreter's message.
        message: String,
    },
    /// Matching rules add and remove the same label of one issue.
    LabelConflict {
        /// The label.
        label: String,
        /// The rule that adds it.
        adder: String,
        /// The rule that removes it.
        remover: String,
    },
    /// The interpreter panicked while evaluating a fact or a `when`: a bug of
    /// the interpreter, contained to this issue.
    Panic {
        /// `fact "x"` or `rule "x"`.
        origin: String,
        /// The panic's message.
        message: String,
    },
}

impl fmt::Display for Violation {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cycle => out.write_str("the issue is in a parent cycle"),
            Self::ParentUnreadable { parent, error } => {
                write!(out, "parent {parent} cannot be read: {error}")
            }
            Self::LabelConflict {
                label,
                adder,
                remover,
            } => write!(
                out,
                "rule {adder:?} adds label {label:?} and rule {remover:?} removes it"
            ),
            Self::ParentFrozen { parent } => write!(out, "parent {parent} is frozen"),
            Self::Eval { origin, message } => write!(out, "{origin} failed: {message}"),
            Self::Panic { origin, message } => {
                write!(out, "{origin} panicked in the interpreter: {message}")
            }
        }
    }
}

/// The label changes a run makes to one card: only the labels that differ from
/// its current ones (adding a present label or removing an absent one is no
/// change).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LabelChange {
    added: Vec<String>,
    removed: Vec<String>,
    rules: Vec<RuleId>,
    result: Vec<String>,
}

impl LabelChange {
    /// Labels the card gets.
    #[must_use]
    pub fn added(&self) -> &[String] {
        &self.added
    }

    /// Labels the card loses.
    #[must_use]
    pub fn removed(&self) -> &[String] {
        &self.removed
    }

    /// The rules that matched and act on labels.
    #[must_use]
    pub fn rules(&self) -> &[RuleId] {
        &self.rules
    }

    /// The card's labels after the change.
    #[must_use]
    pub fn result(&self) -> &[String] {
        &self.result
    }

    /// Whether nothing changes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty()
    }
}

impl fmt::Display for LabelChange {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts: Vec<String> = self.added.iter().map(|label| format!("+{label}")).collect();
        parts.extend(self.removed.iter().map(|label| format!("-{label}")));
        let rules: Vec<&str> = self.rules.iter().map(RuleId::as_str).collect();
        write!(out, "{} ({})", parts.join(" "), rules.join(", "))
    }
}

/// GitHub compares label names without regard to case.
fn contains(labels: &[String], name: &str) -> bool {
    labels.iter().any(|label| label.eq_ignore_ascii_case(name))
}

/// What a run does with one card. Diagnostics (the trace) are separate: see
/// [`Decision::explain`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The card changes status.
    Move {
        /// The status it has.
        from: StatusName,
        /// The status it gets.
        to: StatusName,
        /// The rule that decided.
        rule: RuleId,
    },
    /// The card stays where it is. `rule` is the rule that fired, if any did.
    Keep {
        /// The rule that decided, if one fired.
        rule: Option<RuleId>,
    },
    /// The card is not evaluated and does not change.
    Frozen {
        /// Why.
        cause: Violation,
    },
}

/// The decision for one Project card: the trace says everything.
#[derive(Debug, Clone)]
pub struct Decision {
    explain: Explain,
}

impl Decision {
    /// The issue.
    #[must_use]
    pub const fn number(&self) -> &IssueNumber {
        &self.explain.number
    }

    /// The status the card has now.
    #[must_use]
    pub const fn current(&self) -> &StatusName {
        &self.explain.current
    }

    /// The status the card should have; its current one when frozen.
    #[must_use]
    pub const fn destination(&self) -> &StatusName {
        &self.explain.destination
    }

    /// The id of the rule that fired, if one did.
    #[must_use]
    pub fn fired(&self) -> Option<&RuleId> {
        self.explain
            .rules
            .iter()
            .find(|rule| rule.result == RuleResult::Fired && rule.sets)
            .map(|rule| &rule.id)
    }

    /// The label changes of this card, `None` when there are none (or the card
    /// is frozen).
    #[must_use]
    pub const fn labels(&self) -> Option<&LabelChange> {
        self.explain.labels.as_ref()
    }

    /// What the run does with this card.
    #[must_use]
    pub fn outcome(&self) -> Outcome {
        if let Some(cause) = self.violation() {
            return Outcome::Frozen {
                cause: cause.clone(),
            };
        }
        let rule = self.fired().cloned();
        match (rule, self.current() == self.destination()) {
            (Some(rule), false) => Outcome::Move {
                from: self.current().clone(),
                to: self.destination().clone(),
                rule,
            },
            (rule, _) => Outcome::Keep { rule },
        }
    }

    /// Why the card is frozen, if it is.
    #[must_use]
    pub const fn violation(&self) -> Option<&Violation> {
        self.explain.violation.as_ref()
    }

    /// The full trace.
    #[must_use]
    pub const fn explain(&self) -> &Explain {
        &self.explain
    }
}

/// The decisions of a run, in Project order.
#[derive(Debug, Clone, Default)]
pub struct Evaluation(Vec<Decision>);

impl Evaluation {
    /// The decisions in Project order.
    pub fn iter(&self) -> impl Iterator<Item = &Decision> {
        self.0.iter()
    }

    /// The decision for `number`, if it is a Project card.
    #[must_use]
    pub fn decision(&self, number: &IssueNumber) -> Option<&Decision> {
        self.0.iter().find(|decision| decision.number() == number)
    }
}

/// Evaluates a [`Workflow`] over a snapshot.
pub struct Engine<'a> {
    workflow: &'a Workflow,
    resolver: &'a dyn ParentResolver,
}

impl<'a> Engine<'a> {
    /// An engine for `workflow` that fetches missing parents with `resolver`.
    #[must_use]
    pub const fn new(workflow: &'a Workflow, resolver: &'a dyn ParentResolver) -> Self {
        Self { workflow, resolver }
    }

    /// The decision for every card of `snapshot`.
    #[must_use]
    pub fn evaluate(&self, snapshot: &Snapshot) -> Evaluation {
        let cards: Vec<Subject> = snapshot
            .cards()
            .map(|card| Subject::from_card(card, snapshot))
            .collect();
        let mut run = Run::new(self.workflow, self.resolver, &cards, false);
        Evaluation(
            cards
                .iter()
                .map(|subject| run.node(subject).decision.clone())
                .collect(),
        )
    }

    /// The audit of every subject, in the order given: the facts and the
    /// status rules as [`Engine::evaluate`] computes them, then every audit
    /// rule. Graph fields (`blocking`, `blocker_cycle`, a blocker's
    /// `milestone`) are computed over `subjects`.
    #[must_use]
    pub fn audit(&self, subjects: &[Subject]) -> Audit {
        let mut run = Run::new(self.workflow, self.resolver, subjects, true);
        Audit::new(
            subjects
                .iter()
                .map(|subject| {
                    let node = run.node(subject);
                    let explain = node.decision.explain();
                    IssueAudit::new(AuditExplain {
                        number: subject.number.clone(),
                        facts: explain.facts.clone(),
                        rules: node.audit.clone(),
                        violation: explain
                            .violation
                            .clone()
                            .or_else(|| node.audit_failure.clone()),
                    })
                })
                .collect(),
        )
    }
}

/// What the engine knows about the subjects of a run as a set: the inverse
/// of the blocked-by links and the blocked-by cycles among open issues.
#[derive(Default)]
struct Graph {
    milestone: HashMap<IssueNumber, Option<String>>,
    closed: HashMap<IssueNumber, bool>,
    blocking: HashMap<IssueNumber, Vec<IssueNumber>>,
    cycle: HashMap<IssueNumber, Vec<IssueNumber>>,
}

impl Graph {
    fn of(subjects: &[Subject]) -> Self {
        let mut graph = Self::default();
        for subject in subjects {
            graph
                .milestone
                .insert(subject.number.clone(), subject.milestone.clone());
            graph.closed.insert(subject.number.clone(), subject.closed);
        }
        for subject in subjects {
            for (blocker, _) in &subject.blockers {
                if graph.closed.contains_key(blocker) {
                    graph
                        .blocking
                        .entry(blocker.clone())
                        .or_default()
                        .push(subject.number.clone());
                }
            }
        }
        for blocked in graph.blocking.values_mut() {
            blocked.sort();
            blocked.dedup();
        }
        graph.cycle = cycles(subjects, &graph.closed);
        graph
    }

    fn is_open(&self, number: &IssueNumber) -> bool {
        self.closed.get(number) == Some(&false)
    }
}

/// For every open subject on a blocked-by cycle, the members of its cycle in
/// order. A closed issue ends a chain, and so does one outside the set.
fn cycles(
    subjects: &[Subject],
    closed: &HashMap<IssueNumber, bool>,
) -> HashMap<IssueNumber, Vec<IssueNumber>> {
    let open = |number: &IssueNumber| closed.get(number) == Some(&false);
    let edges: HashMap<&IssueNumber, Vec<&IssueNumber>> = subjects
        .iter()
        .filter(|subject| !subject.closed)
        .map(|subject| {
            let next = subject
                .blockers
                .iter()
                .map(|(blocker, _)| blocker)
                .filter(|blocker| open(blocker))
                .collect();
            (&subject.number, next)
        })
        .collect();
    let reach: HashMap<&IssueNumber, BTreeSet<&IssueNumber>> = edges
        .keys()
        .map(|start| {
            let mut seen = BTreeSet::new();
            let mut pending = vec![*start];
            while let Some(current) = pending.pop() {
                for next in edges.get(current).into_iter().flatten() {
                    if seen.insert(*next) {
                        pending.push(*next);
                    }
                }
            }
            (*start, seen)
        })
        .collect();
    reach
        .iter()
        .filter(|(start, reached)| reached.contains(*start))
        .map(|(start, reached)| {
            let members = reached
                .iter()
                .filter(|other| reach.get(*other).is_some_and(|back| back.contains(*start)))
                .map(|member| (*member).clone())
                .collect();
            ((*start).clone(), members)
        })
        .collect()
}

/// One issue once evaluated.
struct Node {
    /// The `issue` value with derived facts and `next`, as a child sees it.
    value: Value,
    decision: Decision,
    /// The audit rules, when the run audits.
    audit: Vec<AuditTrace>,
    /// Why an audit rule froze the issue, if one did.
    audit_failure: Option<Violation>,
}

impl Node {
    fn frozen(&self) -> bool {
        self.decision.violation().is_some()
    }
}

/// What was evaluated before an issue froze.
#[derive(Default)]
struct Partial {
    facts: Vec<(String, Value)>,
    rules: Vec<RuleTrace>,
}

struct Run<'a> {
    workflow: &'a Workflow,
    resolver: &'a dyn ParentResolver,
    subjects: HashMap<IssueNumber, Result<Subject, ResolveError>>,
    cyclic: HashSet<IssueNumber>,
    walked: HashSet<IssueNumber>,
    nodes: HashMap<IssueNumber, Rc<Node>>,
    /// The functions, registered once; each issue gets a child scope.
    root: Context<'static, 'static>,
    graph: Graph,
    /// Whether the audit rules run too.
    audit: bool,
}

impl<'a> Run<'a> {
    /// A run over `subjects` with their parent chains loaded.
    fn new(
        workflow: &'a Workflow,
        resolver: &'a dyn ParentResolver,
        subjects: &[Subject],
        audit: bool,
    ) -> Self {
        let mut run = Self::bare(workflow, resolver);
        run.graph = Graph::of(subjects);
        run.audit = audit;
        for subject in subjects {
            run.subjects
                .insert(subject.number.clone(), Ok(subject.clone()));
        }
        for subject in subjects {
            run.walk_chain(&subject.number);
        }
        run
    }

    fn bare(workflow: &'a Workflow, resolver: &'a dyn ParentResolver) -> Self {
        Self {
            workflow,
            resolver,
            subjects: HashMap::new(),
            cyclic: HashSet::new(),
            walked: HashSet::new(),
            nodes: HashMap::new(),
            root: root_context(),
            graph: Graph::default(),
            audit: false,
        }
    }

    /// Loads the parent chain of `start`, fetching what the Project lacks, and
    /// records the issues that sit on a parent cycle.
    fn walk_chain(&mut self, start: &IssueNumber) {
        let mut path: Vec<IssueNumber> = Vec::new();
        let mut current = start.clone();
        loop {
            if let Some(at) = path.iter().position(|seen| *seen == current) {
                self.cyclic.extend(path[at..].iter().cloned());
                break;
            }
            if self.walked.contains(&current) {
                break;
            }
            let subject = self
                .subjects
                .entry(current.clone())
                .or_insert_with(|| self.resolver.fetch(&current));
            let parent = subject
                .as_ref()
                .ok()
                .and_then(|subject| subject.parent.clone());
            path.push(current);
            match parent {
                Some(parent) => current = parent,
                None => break,
            }
        }
        self.walked.extend(path);
    }

    fn node(&mut self, subject: &Subject) -> Rc<Node> {
        if let Some(node) = self.nodes.get(&subject.number) {
            return Rc::clone(node);
        }
        let node = Rc::new(self.compute(subject));
        self.nodes.insert(subject.number.clone(), Rc::clone(&node));
        node
    }

    fn compute(&mut self, subject: &Subject) -> Node {
        let current = subject
            .status
            .clone()
            .unwrap_or_else(|| self.workflow.statuses.default_status().clone());
        if self.cyclic.contains(&subject.number) {
            return self.frozen(subject, &current, Violation::Cycle, Partial::default());
        }
        let parent = match self.parent_value(subject) {
            Ok(parent) => parent,
            Err(violation) => {
                return self.frozen(subject, &current, violation, Partial::default());
            }
        };
        self.evaluate(subject, &current, parent)
    }

    /// The parent as a child sees it: `null` without a parent, otherwise the
    /// parent node's value; a parent that cannot be read or is frozen freezes
    /// the child.
    fn parent_value(&mut self, subject: &Subject) -> Result<Value, Violation> {
        let Some(parent) = &subject.parent else {
            return Ok(Value::Null);
        };
        let loaded = match self.subjects.get(parent) {
            Some(Ok(loaded)) => loaded.clone(),
            Some(Err(error)) => return Err(unreadable(parent, error.clone())),
            // `walk_chain` loads every parent before a node is computed.
            None => unreachable!("parent {parent} was not loaded by walk_chain"),
        };
        let node = self.node(&loaded);
        if node.frozen() {
            return Err(Violation::ParentFrozen {
                parent: parent.clone(),
            });
        }
        Ok(node.value.clone())
    }

    fn evaluate(&self, subject: &Subject, current: &StatusName, parent: Value) -> Node {
        let mut map = issue_map(subject, current, &self.graph);
        map.insert("parent".to_owned(), parent);
        let mut context = self.root.new_inner_scope();
        context.add_variable_from_value("issue", map.clone());
        context.add_variable_from_value("params", self.workflow.params.clone());
        context.add_variable_from_value("repo", repo_map(subject));
        let (facts, failure) = self.eval_facts(&mut context);
        if let Some(violation) = failure {
            let partial = Partial {
                facts,
                rules: Vec::new(),
            };
            return self.frozen(subject, current, violation, partial);
        }
        let (rules, outcome) = self.eval_rules(&context);
        let matched = match outcome {
            Ok(matched) => matched,
            Err(violation) => {
                return self.frozen(subject, current, violation, Partial { facts, rules });
            }
        };
        let labels = match label_change(&matched.labelling, &subject.labels) {
            Ok(labels) => labels,
            Err(violation) => {
                return self.frozen(subject, current, violation, Partial { facts, rules });
            }
        };
        let next = match matched.status.and_then(|rule| rule.set.as_ref()) {
            Some(Set::Status(status)) => status.clone(),
            _ => current.clone(),
        };
        let (audit, audit_failure) = if self.audit {
            self.eval_audits(&context)
        } else {
            (Vec::new(), None)
        };
        for (name, value) in &facts {
            map.insert(name.clone(), value.clone());
        }
        map.insert("next".to_owned(), Value::from(next.as_str()));
        Node {
            value: map.into(),
            decision: decision(
                &self.workflow.statuses,
                subject,
                current,
                &next,
                Partial { facts, rules },
                labels,
                None,
            ),
            audit,
            audit_failure,
        }
    }

    /// Evaluates every audit rule in order, until one fails. Returns every
    /// rule's trace and the violation that stopped them.
    fn eval_audits(&self, context: &Context<'_, '_>) -> (Vec<AuditTrace>, Option<Violation>) {
        let mut traces = Vec::new();
        for (index, rule) in self.workflow.audits.iter().enumerate() {
            if let Err(failure) = eval_audit(rule, context, &mut traces) {
                traces.extend(self.workflow.audits[index + 1..].iter().map(unreached));
                let violation = failure.violation(format!("audit {:?}", rule.id.as_str()));
                return (traces, Some(violation));
            }
        }
        (traces, None)
    }

    /// Evaluates the derived facts in dependency order, adding each to
    /// `context`. Returns the facts done and the violation that stopped them.
    fn eval_facts(
        &self,
        context: &mut Context<'_, '_>,
    ) -> (Vec<(String, Value)>, Option<Violation>) {
        let mut facts: Vec<(String, Value)> = Vec::new();
        for (name, expr) in &self.workflow.facts {
            match execute(expr.program(), context) {
                Ok(value) => {
                    context.add_variable_from_value(name.as_str(), value.clone());
                    facts.push((name.clone(), value));
                }
                Err(failure) => return (facts, Some(failure.violation(format!("fact {name:?}")))),
            }
        }
        (facts, None)
    }

    /// Evaluates the rules in order. The first firing rule with a `set` decides
    /// the status; once it has, only rules with `labels` are still evaluated,
    /// because every firing rule's labels apply. Stops at the first failure.
    fn eval_rules(
        &self,
        context: &Context<'_, '_>,
    ) -> (Vec<RuleTrace>, Result<Matched<'_>, Violation>) {
        let mut traces: Vec<RuleTrace> = self
            .workflow
            .rules
            .iter()
            .map(|rule| RuleTrace {
                id: rule.id.clone(),
                when: rule.when.source().to_owned(),
                action: describe(rule),
                sets: rule.set.is_some(),
                result: RuleResult::NotReached,
            })
            .collect();
        let mut matched = Matched::default();
        for (rule, trace) in self.workflow.rules.iter().zip(&mut traces) {
            if matched.status.is_some() && rule.labels.is_none() {
                continue;
            }
            let failure = match execute(rule.when.program(), context) {
                Ok(Value::Bool(true)) => {
                    trace.result = RuleResult::Fired;
                    if rule.set.is_some() && matched.status.is_none() {
                        matched.status = Some(rule);
                    }
                    if rule.labels.is_some() {
                        matched.labelling.push(rule);
                    }
                    continue;
                }
                Ok(Value::Bool(false)) => {
                    trace.result = RuleResult::NotMatched;
                    continue;
                }
                Ok(other) => Failure::Error(format!("expected bool, got {other:?}")),
                Err(failure) => failure,
            };
            trace.result = RuleResult::Error(failure.to_string());
            let violation = failure.violation(format!("rule {:?}", rule.id.as_str()));
            return (traces, Err(violation));
        }
        (traces, Ok(matched))
    }

    /// A node that changes nothing: `next` is the current status.
    fn frozen(
        &self,
        subject: &Subject,
        current: &StatusName,
        violation: Violation,
        partial: Partial,
    ) -> Node {
        let mut map = issue_map(subject, current, &self.graph);
        map.insert("parent".to_owned(), Value::Null);
        map.insert("next".to_owned(), Value::from(current.as_str()));
        let audit = if self.audit {
            self.workflow.audits.iter().map(unreached).collect()
        } else {
            Vec::new()
        };
        Node {
            value: map.into(),
            decision: decision(
                &self.workflow.statuses,
                subject,
                current,
                current,
                partial,
                None,
                Some(violation),
            ),
            audit,
            audit_failure: None,
        }
    }
}

/// The rules that matched one issue.
#[derive(Default)]
struct Matched<'a> {
    /// The first matching rule with a `set`.
    status: Option<&'a Rule>,
    /// Every matching rule with `labels`, in order.
    labelling: Vec<&'a Rule>,
}

/// `set X` and `labels +a -b`, as the rule is written.
fn describe(rule: &Rule) -> String {
    let mut parts = Vec::new();
    if let Some(set) = &rule.set {
        parts.push(format!("set {set}"));
    }
    if let Some(action) = &rule.labels {
        let changes: Vec<String> = action
            .add
            .iter()
            .map(|label| format!("+{label}"))
            .chain(action.remove.iter().map(|label| format!("-{label}")))
            .collect();
        parts.push(format!("labels {}", changes.join(" ")));
    }
    parts.join(", ")
}

/// What the matching rules change on an issue that has `current` labels.
/// `None` when nothing differs; a violation when one rule adds what another
/// removes.
fn label_change(rules: &[&Rule], current: &[String]) -> Result<Option<LabelChange>, Violation> {
    let mut change = LabelChange::default();
    let mut adders: Vec<(&str, &str)> = Vec::new();
    let mut removers: Vec<(&str, &str)> = Vec::new();
    for rule in rules {
        let Some(action) = &rule.labels else { continue };
        adders.extend(
            action
                .add
                .iter()
                .map(|label| (label.as_str(), rule.id.as_str())),
        );
        removers.extend(
            action
                .remove
                .iter()
                .map(|label| (label.as_str(), rule.id.as_str())),
        );
    }
    for (label, adder) in &adders {
        if let Some((_, remover)) = removers
            .iter()
            .find(|(gone, _)| gone.eq_ignore_ascii_case(label))
        {
            return Err(Violation::LabelConflict {
                label: (*label).to_owned(),
                adder: (*adder).to_owned(),
                remover: (*remover).to_owned(),
            });
        }
        if !contains(current, label) && !contains(&change.added, label) {
            change.added.push((*label).to_owned());
        }
    }
    for (label, _) in &removers {
        if contains(current, label) && !contains(&change.removed, label) {
            change.removed.push((*label).to_owned());
        }
    }
    change.rules = rules.iter().map(|rule| rule.id.clone()).collect();
    change.result = current
        .iter()
        .filter(|label| !contains(&change.removed, label))
        .cloned()
        .chain(change.added.iter().cloned())
        .collect();
    Ok((!change.is_empty()).then_some(change))
}

/// The trace of an audit rule that was not evaluated.
fn unreached(rule: &AuditRule) -> AuditTrace {
    AuditTrace {
        id: rule.id.clone(),
        element: None,
        when: rule.when.source().to_owned(),
        message: rule.message.source().to_owned(),
        result: RuleResult::NotReached,
        rendered: None,
    }
}

/// Evaluates one audit rule, once or once per element of `each`, pushing a
/// trace for each evaluation. Stops at the first failure.
fn eval_audit(
    rule: &AuditRule,
    context: &Context<'_, '_>,
    traces: &mut Vec<AuditTrace>,
) -> Result<(), Failure> {
    let Some(each) = &rule.each else {
        return audit_once(rule, context, None, traces);
    };
    let items = match execute(each.program(), context) {
        Ok(Value::List(items)) => items,
        Ok(other) => Err(Failure::Error(format!(
            "each: expected a list, got {other:?}"
        )))
        .inspect_err(|failure| traces.push(failed(rule, None, failure)))?,
        Err(failure) => {
            Err(failure).inspect_err(|failure| traces.push(failed(rule, None, failure)))?
        }
    };
    for item in items.iter() {
        let mut inner = context.new_inner_scope();
        inner.add_variable_from_value(ELEMENT, item.clone());
        audit_once(rule, &inner, Some(element_label(item)), traces)?;
    }
    Ok(())
}

fn audit_once(
    rule: &AuditRule,
    context: &Context<'_, '_>,
    element: Option<String>,
    traces: &mut Vec<AuditTrace>,
) -> Result<(), Failure> {
    let outcome = match execute(rule.when.program(), context) {
        Ok(Value::Bool(true)) => rule
            .message
            .render(|hole| execute(hole.program(), context))
            .map(Some),
        Ok(Value::Bool(false)) => Ok(None),
        Ok(other) => Err(Failure::Error(format!("expected bool, got {other:?}"))),
        Err(failure) => Err(failure),
    };
    match outcome {
        Ok(rendered) => {
            traces.push(AuditTrace {
                id: rule.id.clone(),
                element,
                when: rule.when.source().to_owned(),
                message: rule.message.source().to_owned(),
                result: if rendered.is_some() {
                    RuleResult::Fired
                } else {
                    RuleResult::NotMatched
                },
                rendered,
            });
            Ok(())
        }
        Err(failure) => {
            traces.push(failed(rule, element, &failure));
            Err(failure)
        }
    }
}

fn failed(rule: &AuditRule, element: Option<String>, failure: &Failure) -> AuditTrace {
    AuditTrace {
        id: rule.id.clone(),
        element,
        when: rule.when.source().to_owned(),
        message: rule.message.source().to_owned(),
        result: RuleResult::Error(failure.to_string()),
        rendered: None,
    }
}

/// How the trace names an element of `each`: its `ref` when it has one.
fn element_label(item: &Value) -> String {
    if let Value::Map(map) = item
        && let Some(Value::String(reference)) = map.map.get(&cel::objects::Key::from("ref"))
    {
        return reference.to_string();
    }
    template::render(item)
}

/// Why an expression has no value.
enum Failure {
    /// The interpreter returned an error.
    Error(String),
    /// The interpreter panicked; this is the panic's message.
    Panic(String),
}

impl Failure {
    fn violation(self, origin: String) -> Violation {
        match self {
            Self::Error(message) => Violation::Eval { origin, message },
            Self::Panic(message) => Violation::Panic { origin, message },
        }
    }
}

/// The text of the rule trace, which marks both kinds as an error.
impl fmt::Display for Failure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Error(message) => out.write_str(message),
            Self::Panic(message) => write!(out, "the interpreter panicked: {message}"),
        }
    }
}

/// Runs `program`, containing a panic of the interpreter. Unwind safe in
/// practice: the execution only reads `program` and `context`, and a child
/// scope of the root context holds every variable it binds, so a panic leaves
/// nothing the rest of the run sees half-updated.
fn execute(program: &Program, context: &Context<'_, '_>) -> Result<Value, Failure> {
    match contain(AssertUnwindSafe(|| program.execute(context))) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => Err(Failure::Error(error.to_string())),
        Err(message) => Err(Failure::Panic(message)),
    }
}

fn decision(
    statuses: &Statuses,
    subject: &Subject,
    current: &StatusName,
    destination: &StatusName,
    partial: Partial,
    labels: Option<LabelChange>,
    violation: Option<Violation>,
) -> Decision {
    Decision {
        explain: Explain {
            number: subject.number.clone(),
            current: current.clone(),
            destination: destination.clone(),
            current_column: aliased(statuses, current),
            destination_column: aliased(statuses, destination),
            facts: partial.facts,
            rules: partial.rules,
            labels,
            violation,
        },
    }
}

/// The board column of `status` when it is not spelled like the status.
fn aliased(statuses: &Statuses, status: &StatusName) -> Option<String> {
    let column = statuses.column_of(status);
    (column != status.as_str()).then(|| column.to_owned())
}

fn unreadable(parent: &IssueNumber, error: ResolveError) -> Violation {
    Violation::ParentUnreadable {
        parent: parent.clone(),
        error,
    }
}

fn issue_map(subject: &Subject, status: &StatusName, graph: &Graph) -> HashMap<String, Value> {
    let fields: HashMap<String, Value> = subject
        .fields
        .iter()
        .map(|(name, value)| (name.clone(), field_value(value)))
        .collect();
    let blockers: Vec<Value> = subject
        .blockers
        .iter()
        .map(|(number, closed)| {
            let blocker: HashMap<String, Value> = HashMap::from([
                ("number".to_owned(), Value::from(number.to_string())),
                ("ref".to_owned(), Value::from(number.to_string())),
                ("state".to_owned(), state(*closed)),
                (
                    "milestone".to_owned(),
                    Value::from(graph.milestone.get(number).cloned().flatten()),
                ),
            ]);
            Value::from(blocker)
        })
        .collect();
    let prs: Vec<Value> = subject
        .prs
        .iter()
        .map(|pull| {
            let pull_map: HashMap<String, Value> = HashMap::from([
                ("number".to_owned(), number_value(pull)),
                ("repo".to_owned(), Value::from(pull.repo().name())),
            ]);
            Value::from(pull_map)
        })
        .collect();
    let blocking: Vec<Value> = graph
        .blocking
        .get(&subject.number)
        .into_iter()
        .flatten()
        .map(|blocked| {
            let entry: HashMap<String, Value> = HashMap::from([
                ("number".to_owned(), number_value(blocked)),
                ("ref".to_owned(), Value::from(blocked.to_string())),
                ("state".to_owned(), state(!graph.is_open(blocked))),
                (
                    "milestone".to_owned(),
                    Value::from(graph.milestone.get(blocked).cloned().flatten()),
                ),
            ]);
            Value::from(entry)
        })
        .collect();
    let cycle: Vec<Value> = graph
        .cycle
        .get(&subject.number)
        .into_iter()
        .flatten()
        .map(|member| Value::from(member.to_string()))
        .collect();
    let in_project = subject.in_project.map_or(Value::Null, Value::Bool);
    HashMap::from([
        ("number".to_owned(), number_value(&subject.number)),
        ("ref".to_owned(), Value::from(subject.number.to_string())),
        ("in_project".to_owned(), in_project),
        ("blocking".to_owned(), Value::from(blocking)),
        ("blocker_cycle".to_owned(), Value::from(cycle)),
        ("state".to_owned(), state(subject.closed)),
        ("status".to_owned(), Value::from(status.as_str())),
        ("labels".to_owned(), Value::from(subject.labels.clone())),
        (
            "milestone".to_owned(),
            Value::from(subject.milestone.clone()),
        ),
        ("fields".to_owned(), Value::from(fields)),
        ("blockers".to_owned(), Value::from(blockers)),
        (
            "blockers_unreadable".to_owned(),
            Value::from(i64::try_from(subject.blockers_unreadable).unwrap_or(i64::MAX)),
        ),
        ("prs".to_owned(), Value::from(prs)),
        (
            "assignees".to_owned(),
            Value::from(subject.assignees.clone()),
        ),
        (
            "linked_branches".to_owned(),
            Value::from(subject.linked_branches.clone()),
        ),
    ])
}

/// The `repo` root: the repository's name and its branches. A bare `repo` in an
/// expression is compiled as `repo.name`.
fn repo_map(subject: &Subject) -> Value {
    Value::from(HashMap::<String, Value>::from([
        ("name".to_owned(), Value::from(subject.number.repo().name())),
        ("branches".to_owned(), Value::from(subject.branches.clone())),
    ]))
}

fn number_value(number: &IssueNumber) -> Value {
    Value::Int(i64::try_from(number.value()).unwrap_or(i64::MAX))
}

fn state(closed: bool) -> Value {
    Value::from(if closed { "closed" } else { "open" })
}

fn field_value(value: &FieldValue) -> Value {
    match value {
        FieldValue::Text(text) => Value::from(text.as_str()),
        FieldValue::Number(number) => Value::Int(*number),
    }
}

fn root_context() -> Context<'static, 'static> {
    let mut context = Context::default();
    // `add_function` refuses only a name the standard library declares. None
    // of these is one, and a refusal would show as an undeclared function in
    // the tests that run every allowed function and the presets (`fold`).
    // `max` and `min` were built in up to cel-interpreter 0.10; `cel` 0.15
    // makes them opt-in, so they are registered to keep the allow-list true.
    context.add_function("max", cel::functions::max).ok();
    context.add_function("min", cel::functions::min).ok();
    context.add_function("fold", helpers::fold).ok();
    context.add_function("release", helpers::release_value).ok();
    context
        .add_function("release_after", helpers::release_after_value)
        .ok();
    context
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use cel::Context;

    use super::{Failure, Run, Violation};
    use crate::domain::IssueNumber;
    use crate::workflow::config::Workflow;
    use crate::workflow::explain::RuleResult;
    use crate::workflow::subject::{ParentResolver, ResolveError, Subject};

    struct NoParents;

    impl ParentResolver for NoParents {
        fn fetch(&self, _: &IssueNumber) -> Result<Subject, ResolveError> {
            Err(ResolveError::NotFound)
        }
    }

    /// A run whose `fold` panics: the loader accepts the helper, and the
    /// interpreter raises the panic from inside `Program::execute`.
    fn panicking<'a>(workflow: &'a Workflow) -> Run<'a> {
        let mut run = Run::bare(workflow, &NoParents);
        let mut root = Context::default();
        root.add_function("fold", |_: Arc<String>| -> String { panic!("boom") })
            .ok();
        run.root = root;
        run
    }

    #[test]
    fn a_panic_in_a_rule_freezes_with_the_rules_before_it_in_the_trace() {
        let workflow = Workflow::from_toml(
            "[workflow]\nstatuses = [\"Todo\"]\n\n[[workflow.status]]\nid = \"first\"\nwhen = 'false'\nset = \"Todo\"\n\n[[workflow.status]]\nid = \"second\"\nwhen = 'fold(\"x\") == \"x\"'\nset = \"Todo\"\n\n[[workflow.status]]\nid = \"third\"\nwhen = 'true'\nset = \"Todo\"\n",
        )
        .expect("loads");
        let run = panicking(&workflow);
        let context = run.root.new_inner_scope();
        let (traces, outcome) = run.eval_rules(&context);
        let results: Vec<&RuleResult> = traces.iter().map(|trace| &trace.result).collect();
        assert_eq!(
            results,
            [
                &RuleResult::NotMatched,
                &RuleResult::Error("the interpreter panicked: boom".to_owned()),
                &RuleResult::NotReached,
            ]
        );
        assert_eq!(
            outcome.map(|matched| matched.status.map(|rule| rule.id.to_string())),
            Err(Violation::Panic {
                origin: "rule \"second\"".to_owned(),
                message: "boom".to_owned(),
            })
        );
    }

    #[test]
    fn a_panic_in_a_fact_freezes_with_the_facts_before_it() {
        let workflow = Workflow::from_toml(
            "[workflow]\nstatuses = [\"Todo\"]\n\n[workflow.facts]\na = 'true'\nb = 'a && fold(\"x\") == \"x\"'\n",
        )
        .expect("loads");
        let run = panicking(&workflow);
        let mut context = run.root.new_inner_scope();
        let (facts, failure) = run.eval_facts(&mut context);
        let names: Vec<&str> = facts.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["a"]);
        assert_eq!(
            failure,
            Some(Violation::Panic {
                origin: "fact \"b\"".to_owned(),
                message: "boom".to_owned(),
            })
        );
    }

    #[test]
    fn a_panic_is_its_own_violation_and_an_error_in_the_trace() {
        let failure = Failure::Panic("not yet implemented".to_owned());
        assert_eq!(
            failure.to_string(),
            "the interpreter panicked: not yet implemented"
        );
        let violation = failure.violation("rule \"r\"".to_owned());
        assert_eq!(
            violation,
            Violation::Panic {
                origin: "rule \"r\"".to_owned(),
                message: "not yet implemented".to_owned(),
            }
        );
        assert_eq!(
            violation.to_string(),
            "rule \"r\" panicked in the interpreter: not yet implemented"
        );
    }

    #[test]
    fn an_error_stays_an_eval_violation() {
        let violation = Failure::Error("no such key".to_owned()).violation("fact \"f\"".to_owned());
        assert_eq!(violation.to_string(), "fact \"f\" failed: no such key");
    }
}
