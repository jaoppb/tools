//! Repository rulesets declared in `tools.toml` and diffed against GitHub.
//!
//! The rule types modeled here are authoritative: a modeled rule on GitHub that the config does
//! not declare is drift. Parameters inside a declared rule are partial: one the config leaves out
//! is not compared. Rule types the config does not model are kept and reported, never dropped.

use std::collections::{BTreeMap, BTreeSet};

use crate::domain::repo::{
    DeleteReason, ReconcileHandler, RepoPlanError, RepoSettings, Severity, Unmanaged,
    overlay_by_key, reconcile_by_key, union_names, validate_collection_spec,
};

/// The GitHub App id of GitHub Actions, the source a status check expects by default.
pub const GITHUB_ACTIONS_APP_ID: u64 = 15368;

/// What a ruleset applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesetTarget {
    /// Branches.
    Branch,
    /// Tags.
    Tag,
    /// Pushes (read from GitHub, never declared in `tools.toml`).
    Push,
}

impl std::fmt::Display for RulesetTarget {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Branch => "branch",
            Self::Tag => "tag",
            Self::Push => "push",
        })
    }
}

/// Whether a ruleset is enforced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Enforcement {
    /// Enforced.
    #[default]
    Active,
    /// Evaluated and reported, not enforced.
    Evaluate,
    /// Off.
    Disabled,
}

impl std::fmt::Display for Enforcement {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Active => "active",
            Self::Evaluate => "evaluate",
            Self::Disabled => "disabled",
        })
    }
}

/// A pull request merge method a ruleset allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MergeMethod {
    /// Merge commit.
    Merge,
    /// Squash merge.
    Squash,
    /// Rebase merge.
    Rebase,
}

impl std::fmt::Display for MergeMethod {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Merge => "merge",
            Self::Squash => "squash",
            Self::Rebase => "rebase",
        })
    }
}

impl MergeMethod {
    /// Whether the repository settings allow this merge method.
    #[must_use]
    pub const fn allowed_by(self, settings: &RepoSettings) -> bool {
        match self {
            Self::Merge => settings.allow_merge_commit,
            Self::Squash => settings.allow_squash_merge,
            Self::Rebase => settings.allow_rebase_merge,
        }
    }

    /// The `[github.repository.settings]` key that allows this merge method.
    #[must_use]
    pub const fn setting_key(self) -> &'static str {
        match self {
            Self::Merge => "allow_merge_commit",
            Self::Squash => "allow_squash_merge",
            Self::Rebase => "allow_rebase_merge",
        }
    }
}

/// Who may bypass a ruleset.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct BypassActor {
    /// Actor kind as GitHub spells it (`Integration`, `OrganizationAdmin`, `RepositoryRole`,
    /// `Team`, `DeployKey`).
    pub actor_type: String,
    /// Actor id; `None` where GitHub has none (deploy keys).
    pub actor_id: Option<u64>,
    /// When the actor may bypass (`always`, `pull_request`, `exempt`).
    pub bypass_mode: String,
}

impl std::fmt::Display for BypassActor {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.actor_id {
            Some(id) => write!(formatter, "{}:{id} ({})", self.actor_type, self.bypass_mode),
            None => write!(formatter, "{} ({})", self.actor_type, self.bypass_mode),
        }
    }
}

/// A required status check, matched by context and source app.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct StatusCheck {
    /// The check name (context).
    pub context: String,
    /// The GitHub App that must report it; `None` (only on GitHub) means any source.
    pub integration_id: Option<u64>,
}

impl StatusCheck {
    /// A check reported by GitHub Actions.
    #[must_use]
    pub fn actions(context: impl Into<String>) -> Self {
        Self {
            context: context.into(),
            integration_id: Some(GITHUB_ACTIONS_APP_ID),
        }
    }
}

impl std::fmt::Display for StatusCheck {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.integration_id {
            Some(GITHUB_ACTIONS_APP_ID) => write!(formatter, "{}", self.context),
            Some(id) => write!(formatter, "{} (app {id})", self.context),
            None => write!(formatter, "{} (any app)", self.context),
        }
    }
}

/// The `pull_request` rule; a `None` parameter is not declared (in config) or absent (on GitHub).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PullRequestRule {
    /// Merge methods the rule allows.
    pub allowed_merge_methods: Option<Vec<MergeMethod>>,
    /// Approving reviews required.
    pub required_approving_review_count: Option<u32>,
    /// Whether a new push dismisses approvals.
    pub dismiss_stale_reviews_on_push: Option<bool>,
    /// Whether code owners must review.
    pub require_code_owner_review: Option<bool>,
    /// Whether the last push needs approval by someone else.
    pub require_last_push_approval: Option<bool>,
    /// Whether review threads must be resolved.
    pub required_review_thread_resolution: Option<bool>,
}

/// The `required_status_checks` rule; a `None` parameter is not declared or absent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatusChecksRule {
    /// Whether branches must be up to date before merging.
    pub strict: Option<bool>,
    /// The checks that must pass.
    pub checks: Option<Vec<StatusCheck>>,
}

/// The modeled rules of a ruleset.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RulesetRules {
    /// Forbid creating matching refs.
    pub creation: bool,
    /// Forbid updating matching refs.
    pub update: bool,
    /// Forbid deleting matching refs.
    pub deletion: bool,
    /// Forbid force pushes.
    pub non_fast_forward: bool,
    /// Forbid merge commits.
    pub required_linear_history: bool,
    /// Require signed commits.
    pub required_signatures: bool,
    /// Require a pull request before merging.
    pub pull_request: Option<PullRequestRule>,
    /// Require status checks to pass.
    pub required_status_checks: Option<StatusChecksRule>,
}

/// A ruleset as declared (or as GitHub has it, without its id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRulesetSpec {
    /// Ruleset name, the matching key.
    pub name: String,
    /// What it applies to.
    pub target: RulesetTarget,
    /// Whether it is enforced.
    pub enforcement: Enforcement,
    /// Ref patterns it includes (`~DEFAULT_BRANCH`, `~ALL`, `refs/heads/...`).
    pub include: Vec<String>,
    /// Ref patterns it excludes.
    pub exclude: Vec<String>,
    /// Who may bypass it.
    pub bypass_actors: Vec<BypassActor>,
    /// Its modeled rules.
    pub rules: RulesetRules,
}

/// What the read of a ruleset says about who may bypass it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BypassRead {
    /// The actors are listed in the spec.
    #[default]
    Listed,
    /// GitHub withheld the actors and reported only how many there are.
    Counted(usize),
    /// GitHub withheld the actors and no count was read.
    Unread,
}

/// A repository ruleset read from GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRuleset {
    /// GitHub's ruleset id.
    pub id: u64,
    /// The ruleset's modeled content.
    pub spec: RepoRulesetSpec,
    /// Rule types present on GitHub that `tools.toml` does not model, kept on update.
    pub unmodeled_rules: Vec<String>,
    /// Whether `spec.bypass_actors` is what GitHub has.
    pub bypass_read: BypassRead,
}

/// The `[github.rulesets]` table resolved for one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRulesetsSpec {
    /// Names of rulesets to delete from GitHub.
    pub deprecated: Vec<String>,
    /// Ruleset renames, old name to declared name.
    pub renames: BTreeMap<String, String>,
    /// What to do with rulesets on GitHub that are not declared.
    pub unmanaged: Unmanaged,
    /// Declared rulesets.
    pub items: Vec<RepoRulesetSpec>,
}

impl Default for RepoRulesetsSpec {
    fn default() -> Self {
        Self {
            deprecated: Vec::new(),
            renames: BTreeMap::new(),
            unmanaged: Unmanaged::rulesets(),
            items: Vec::new(),
        }
    }
}

/// A repository's `[github.overrides.<repo>.rulesets]` overlay: items replace the shared item of
/// the same name whole or are appended; `unmanaged` replaces the shared value only when set.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoRulesetsOverlay {
    /// Additional ruleset names to delete.
    pub deprecated: Vec<String>,
    /// Additional or overriding renames.
    pub renames: BTreeMap<String, String>,
    /// Overrides what to do with undeclared rulesets when set.
    pub unmanaged: Option<Unmanaged>,
    /// Additional or overriding rulesets.
    pub items: Vec<RepoRulesetSpec>,
}

impl RepoRulesetsOverlay {
    /// Resolves the effective rulesets specification for a repository.
    ///
    /// # Errors
    ///
    /// Returns [`RepoPlanError::Validation`] when the overlay repeats a ruleset name.
    pub fn apply_to(
        &self,
        base: Option<&RepoRulesetsSpec>,
    ) -> Result<RepoRulesetsSpec, RepoPlanError> {
        let mut spec = base.cloned().unwrap_or_default();
        if let Some(unmanaged) = self.unmanaged {
            spec.unmanaged = unmanaged;
        }
        union_names(&mut spec.deprecated, self.deprecated.clone());
        spec.renames.extend(self.renames.clone());
        overlay_by_key(&mut spec.items, self.items.clone(), |ruleset| &ruleset.name)?;
        Ok(spec)
    }
}

impl RepoRulesetsSpec {
    /// Validates the declared rulesets, and their merge methods against `settings` when given.
    ///
    /// # Errors
    ///
    /// Returns [`RepoPlanError::Validation`] on a duplicate or empty name, a name both declared and
    /// deprecated, a rename chain, cycle or undeclared target, an empty `include`, a branch-only rule on a tag
    /// ruleset, a merge method the settings forbid, or linear history required alongside merge commits.
    pub fn validate(&self, settings: Option<&RepoSettings>) -> Result<(), RepoPlanError> {
        validate_collection_spec(
            self.items.iter().map(|item| item.name.as_str()),
            &self.deprecated,
            &self.renames,
        )?;
        if let Some(name) = self.deprecated.iter().find(|name| {
            self.items
                .iter()
                .any(|item| item.name.eq_ignore_ascii_case(name))
        }) {
            return Err(RepoPlanError::Validation(format!(
                "ruleset '{name}' is both declared in items and listed in deprecated"
            )));
        }
        for item in &self.items {
            item.validate(settings)?;
        }
        Ok(())
    }
}

impl RepoRulesetSpec {
    fn validate(&self, settings: Option<&RepoSettings>) -> Result<(), RepoPlanError> {
        let fail = |message: String| Err(RepoPlanError::Validation(message));
        if self.name.trim().is_empty() {
            return fail("ruleset name cannot be empty".into());
        }
        let name = &self.name;
        if self.include.is_empty() {
            return fail(format!(
                "ruleset '{name}': include must list at least one ref pattern"
            ));
        }
        if self.target == RulesetTarget::Tag {
            for (rule, declared) in [
                ("pull_request", self.rules.pull_request.is_some()),
                (
                    "required_status_checks",
                    self.rules.required_status_checks.is_some(),
                ),
            ] {
                if declared {
                    return fail(format!(
                        "ruleset '{name}': {rule} is a branch rule and GitHub does not allow it on a tag ruleset"
                    ));
                }
            }
        }
        let methods = self
            .rules
            .pull_request
            .as_ref()
            .and_then(|rule| rule.allowed_merge_methods.as_ref());
        if let (Some(methods), Some(settings)) = (methods, settings)
            && let Some(method) = methods.iter().find(|method| !method.allowed_by(settings))
        {
            return fail(format!(
                "ruleset '{name}': pull_request.allowed_merge_methods allows '{method}' but [github.repository.settings] sets {} = false",
                method.setting_key()
            ));
        }
        if self.rules.required_linear_history {
            let merge_allowed = match methods {
                Some(methods) => methods.contains(&MergeMethod::Merge),
                None => settings.is_some_and(|settings| settings.allow_merge_commit),
            };
            if merge_allowed {
                return fail(format!(
                    "ruleset '{name}': required_linear_history forbids merge commits, but merge commits are allowed (drop 'merge' from pull_request.allowed_merge_methods or set allow_merge_commit = false)"
                ));
            }
        }
        Ok(())
    }
}

impl RepoRuleset {
    /// Computes the differences between GitHub's rulesets and the declared ones.
    ///
    /// # Errors
    ///
    /// Returns [`RepoPlanError::Validation`] on a duplicate declared name, and
    /// [`RepoPlanError::HiddenBypassActors`] when a declared ruleset's bypass actors were
    /// withheld and their count does not settle the comparison.
    pub fn diff(
        current: &[Self],
        desired: &RepoRulesetsSpec,
    ) -> Result<Vec<RulesetDiff>, RepoPlanError> {
        let mut diffs = reconcile_by_key(
            current,
            &desired.items,
            &desired.deprecated,
            &desired.renames,
            desired.unmanaged,
            RulesetReconciler,
        )?;
        // Unmodeled rule types are reported on every declared ruleset that has them.
        for item in &desired.items {
            // A ruleset still under its old name (a pending rename) counts as the declared one.
            let matches_item = |name: &str| {
                name.eq_ignore_ascii_case(&item.name)
                    || desired.renames.iter().any(|(from, to)| {
                        to.eq_ignore_ascii_case(&item.name) && name.eq_ignore_ascii_case(from)
                    })
            };
            let Some(existing) = current
                .iter()
                .find(|ruleset| matches_item(&ruleset.spec.name))
            else {
                continue;
            };
            // A count that differs from the declared one is drift (see `changes`) and no
            // actors on either side agree; anything else cannot be told apart.
            let unverifiable = match existing.bypass_read {
                BypassRead::Listed => false,
                BypassRead::Counted(count) => {
                    count > 0 && count == distinct(&item.bypass_actors).len()
                }
                BypassRead::Unread => true,
            };
            if unverifiable {
                return Err(RepoPlanError::HiddenBypassActors {
                    ruleset: existing.spec.name.clone(),
                });
            }
            if !existing.unmodeled_rules.is_empty() {
                diffs.push(RulesetDiff::UnmodeledRules {
                    name: existing.spec.name.clone(),
                    rules: existing.unmodeled_rules.clone(),
                });
            }
        }
        Ok(diffs)
    }
}

struct RulesetReconciler;

impl ReconcileHandler<RepoRuleset, RepoRulesetSpec, RulesetDiff> for RulesetReconciler {
    fn key_current<'a>(&self, item: &'a RepoRuleset) -> &'a str {
        &item.spec.name
    }

    fn key_desired<'a>(&self, item: &'a RepoRulesetSpec) -> &'a str {
        &item.name
    }

    fn diff(&self, current: &RepoRuleset, desired: &RepoRulesetSpec) -> Option<RulesetDiff> {
        let changes = changes(current, desired);
        (!changes.is_empty()).then(|| RulesetDiff::Update {
            id: current.id,
            desired: desired.clone(),
            changes,
        })
    }

    fn create(&self, desired: &RepoRulesetSpec) -> RulesetDiff {
        RulesetDiff::Create(desired.clone())
    }

    fn delete(&self, current: &RepoRuleset, reason: DeleteReason) -> RulesetDiff {
        RulesetDiff::Delete {
            id: current.id,
            name: current.spec.name.clone(),
            reason,
        }
    }

    fn unmanaged(&self, current: &RepoRuleset, severity: Severity) -> RulesetDiff {
        RulesetDiff::Unmanaged {
            name: current.spec.name.clone(),
            severity,
        }
    }
}

/// Renders a list as `[a, b]`, sorted so order never reads as drift.
fn set<T: std::fmt::Display + Ord>(items: &[T]) -> String {
    let sorted: BTreeSet<&T> = items.iter().collect();
    let words: Vec<String> = sorted.iter().map(ToString::to_string).collect();
    format!("[{}]", words.join(", "))
}

fn distinct<T: Ord>(items: &[T]) -> BTreeSet<&T> {
    items.iter().collect()
}

fn same_set<T: Ord>(left: &[T], right: &[T]) -> bool {
    distinct(left) == distinct(right)
}

fn shown<T: std::fmt::Display>(value: Option<&T>) -> String {
    value.map_or_else(|| "unset".to_owned(), ToString::to_string)
}

/// Compares a declared parameter with GitHub's; an undeclared one is not compared.
fn param<T: PartialEq + std::fmt::Display>(
    changes: &mut Vec<String>,
    field: &str,
    current: Option<&T>,
    desired: Option<&T>,
) {
    if let Some(desired) = desired
        && current != Some(desired)
    {
        changes.push(format!("{field} {} -> {desired}", shown(current)));
    }
}

fn list_param<T: std::fmt::Display + Ord>(
    changes: &mut Vec<String>,
    field: &str,
    current: Option<&Vec<T>>,
    desired: Option<&Vec<T>>,
) {
    if let Some(desired) = desired {
        match current {
            Some(current) if same_set(current, desired) => {}
            Some(current) => changes.push(format!("{field} {} -> {}", set(current), set(desired))),
            None => changes.push(format!("{field} unset -> {}", set(desired))),
        }
    }
}

fn flag_rule(changes: &mut Vec<String>, rule: &str, current: bool, desired: bool) {
    match (current, desired) {
        (false, true) => changes.push(format!("add rule {rule}")),
        (true, false) => changes.push(format!("remove rule {rule}")),
        _ => {}
    }
}

/// Human-readable changes from `current` to `desired`, empty when they agree.
fn changes(live: &RepoRuleset, desired: &RepoRulesetSpec) -> Vec<String> {
    let current = &live.spec;
    let mut changes = Vec::new();
    if current.name != desired.name {
        changes.push(format!("name '{}' -> '{}'", current.name, desired.name));
    }
    if current.target != desired.target {
        changes.push(format!("target {} -> {}", current.target, desired.target));
    }
    if current.enforcement != desired.enforcement {
        changes.push(format!(
            "enforcement {} -> {}",
            current.enforcement, desired.enforcement
        ));
    }
    for (field, current, desired) in [
        ("include", &current.include, &desired.include),
        ("exclude", &current.exclude, &desired.exclude),
    ] {
        if !same_set(current, desired) {
            changes.push(format!("{field} {} -> {}", set(current), set(desired)));
        }
    }
    match live.bypass_read {
        BypassRead::Counted(count) if count != distinct(&desired.bypass_actors).len() => {
            changes.push(format!(
                "bypass_actors {count} hidden actor(s) -> {}",
                set(&desired.bypass_actors)
            ));
        }
        BypassRead::Listed if !same_set(&current.bypass_actors, &desired.bypass_actors) => {
            changes.push(format!(
                "bypass_actors {} -> {}",
                set(&current.bypass_actors),
                set(&desired.bypass_actors)
            ));
        }
        _ => {}
    }

    let (now, want) = (&current.rules, &desired.rules);
    flag_rule(&mut changes, "creation", now.creation, want.creation);
    flag_rule(&mut changes, "update", now.update, want.update);
    flag_rule(&mut changes, "deletion", now.deletion, want.deletion);
    flag_rule(
        &mut changes,
        "non_fast_forward",
        now.non_fast_forward,
        want.non_fast_forward,
    );
    flag_rule(
        &mut changes,
        "required_linear_history",
        now.required_linear_history,
        want.required_linear_history,
    );
    flag_rule(
        &mut changes,
        "required_signatures",
        now.required_signatures,
        want.required_signatures,
    );

    match (&now.pull_request, &want.pull_request) {
        (Some(_), None) => changes.push("remove rule pull_request".into()),
        (None, Some(_)) => changes.push("add rule pull_request".into()),
        (Some(now), Some(want)) => {
            list_param(
                &mut changes,
                "pull_request.allowed_merge_methods",
                now.allowed_merge_methods.as_ref(),
                want.allowed_merge_methods.as_ref(),
            );
            param(
                &mut changes,
                "pull_request.required_approving_review_count",
                now.required_approving_review_count.as_ref(),
                want.required_approving_review_count.as_ref(),
            );
            for (field, now, want) in [
                (
                    "pull_request.dismiss_stale_reviews_on_push",
                    now.dismiss_stale_reviews_on_push,
                    want.dismiss_stale_reviews_on_push,
                ),
                (
                    "pull_request.require_code_owner_review",
                    now.require_code_owner_review,
                    want.require_code_owner_review,
                ),
                (
                    "pull_request.require_last_push_approval",
                    now.require_last_push_approval,
                    want.require_last_push_approval,
                ),
                (
                    "pull_request.required_review_thread_resolution",
                    now.required_review_thread_resolution,
                    want.required_review_thread_resolution,
                ),
            ] {
                param(&mut changes, field, now.as_ref(), want.as_ref());
            }
        }
        (None, None) => {}
    }

    match (&now.required_status_checks, &want.required_status_checks) {
        (Some(_), None) => changes.push("remove rule required_status_checks".into()),
        (None, Some(_)) => changes.push("add rule required_status_checks".into()),
        (Some(now), Some(want)) => {
            param(
                &mut changes,
                "required_status_checks.strict",
                now.strict.as_ref(),
                want.strict.as_ref(),
            );
            list_param(
                &mut changes,
                "required_status_checks.checks",
                now.checks.as_ref(),
                want.checks.as_ref(),
            );
        }
        (None, None) => {}
    }
    changes
}

/// A difference or required action for repository rulesets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesetDiff {
    /// Declared but missing on GitHub.
    Create(RepoRulesetSpec),
    /// On GitHub but different from the declaration.
    Update {
        /// GitHub's ruleset id.
        id: u64,
        /// The declaration to apply.
        desired: RepoRulesetSpec,
        /// What differs, one entry per field.
        changes: Vec<String>,
    },
    /// Undeclared with policy `prune`: delete on `sync`.
    Delete {
        /// GitHub's ruleset id.
        id: u64,
        /// Ruleset name.
        name: String,
        /// Why it is deleted.
        reason: DeleteReason,
    },
    /// On GitHub but not declared (reported unless the policy is `ignore` or `prune`).
    Unmanaged {
        /// Ruleset name.
        name: String,
        /// Whether it only warns or fails the run.
        severity: Severity,
    },
    /// A declared ruleset carries rule types `tools.toml` does not model; they are kept on update.
    UnmodeledRules {
        /// Ruleset name.
        name: String,
        /// The unmodeled rule types.
        rules: Vec<String>,
    },
}

impl RulesetDiff {
    /// Whether this is an undeclared ruleset whose policy fails the run.
    #[must_use]
    pub const fn is_unmanaged_error(&self) -> bool {
        matches!(
            self,
            Self::Unmanaged {
                severity: Severity::Error,
                ..
            }
        )
    }

    /// Whether this difference requires an action on GitHub.
    #[must_use]
    pub const fn is_actionable(&self) -> bool {
        matches!(
            self,
            Self::Create(_) | Self::Update { .. } | Self::Delete { .. }
        )
    }

    /// Whether this difference deletes the item on GitHub.
    #[must_use]
    pub const fn is_delete(&self) -> bool {
        matches!(self, Self::Delete { .. })
    }
}

impl std::fmt::Display for RulesetDiff {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Create(ruleset) => write!(
                formatter,
                "ruleset '{}': missing (create, {} on {})",
                ruleset.name,
                ruleset.enforcement,
                set(&ruleset.include)
            ),
            Self::Update {
                desired, changes, ..
            } => write!(
                formatter,
                "ruleset '{}': update {}",
                desired.name,
                changes.join(", ")
            ),
            Self::Delete { name, reason, .. } => {
                write!(formatter, "ruleset '{name}': delete ({reason})")
            }
            Self::Unmanaged { name, severity } => write!(
                formatter,
                "ruleset '{name}' exists on GitHub but is not declared in tools.toml ({severity}); declare it under [github.rulesets].items"
            ),
            Self::UnmodeledRules { name, rules } => write!(
                formatter,
                "ruleset '{name}': keeps rule types tools.toml does not model: {} (warning)",
                rules.join(", ")
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::repo::{MergeCommitMessage, MergeCommitTitle};

    fn main_spec() -> RepoRulesetSpec {
        RepoRulesetSpec {
            name: "main".into(),
            target: RulesetTarget::Branch,
            enforcement: Enforcement::Active,
            include: vec!["~DEFAULT_BRANCH".into(), "refs/heads/release/v0.3".into()],
            exclude: Vec::new(),
            bypass_actors: Vec::new(),
            rules: RulesetRules {
                deletion: true,
                non_fast_forward: true,
                pull_request: Some(PullRequestRule {
                    allowed_merge_methods: Some(vec![MergeMethod::Merge]),
                    required_approving_review_count: Some(0),
                    dismiss_stale_reviews_on_push: Some(true),
                    ..PullRequestRule::default()
                }),
                required_status_checks: Some(StatusChecksRule {
                    strict: Some(true),
                    checks: Some(vec![StatusCheck::actions("A"), StatusCheck::actions("B")]),
                }),
                ..RulesetRules::default()
            },
        }
    }

    /// GitHub's view: every parameter present, plus some the config does not declare.
    fn live(spec: RepoRulesetSpec) -> RepoRuleset {
        RepoRuleset {
            bypass_read: BypassRead::Listed,
            id: 7,
            spec,
            unmodeled_rules: Vec::new(),
        }
    }

    fn rulesets(items: Vec<RepoRulesetSpec>) -> RepoRulesetsSpec {
        RepoRulesetsSpec {
            unmanaged: Unmanaged::Warn,
            items,
            ..RepoRulesetsSpec::default()
        }
    }

    fn settings(merge: bool, squash: bool) -> RepoSettings {
        RepoSettings {
            allow_merge_commit: merge,
            allow_squash_merge: squash,
            allow_rebase_merge: false,
            delete_branch_on_merge: true,
            merge_commit_title: MergeCommitTitle::PrTitle,
            merge_commit_message: MergeCommitMessage::PrBody,
        }
    }

    #[test]
    fn identical_rulesets_have_no_diff_and_order_is_ignored() {
        let mut current = main_spec();
        current.include.reverse();
        if let Some(checks) = current
            .rules
            .required_status_checks
            .as_mut()
            .and_then(|rule| rule.checks.as_mut())
        {
            checks.reverse();
        }
        let diffs = RepoRuleset::diff(&[live(current)], &rulesets(vec![main_spec()])).unwrap();
        assert!(diffs.is_empty(), "{diffs:?}");
    }

    #[test]
    fn undeclared_parameters_are_not_compared() {
        let mut current = main_spec();
        let pull_request = current.rules.pull_request.as_mut().unwrap();
        pull_request.require_code_owner_review = Some(true);
        pull_request.required_review_thread_resolution = Some(true);
        let diffs = RepoRuleset::diff(&[live(current)], &rulesets(vec![main_spec()])).unwrap();
        assert!(diffs.is_empty(), "{diffs:?}");
    }

    #[test]
    fn an_undeclared_modeled_rule_is_drift() {
        let mut current = main_spec();
        current.rules.required_signatures = true;
        current.rules.required_status_checks = Some(StatusChecksRule::default());
        let mut desired = main_spec();
        desired.rules.required_status_checks = None;
        let diffs = RepoRuleset::diff(&[live(current)], &rulesets(vec![desired])).unwrap();
        assert_eq!(diffs.len(), 1);
        assert!(diffs[0].is_actionable());
        assert_eq!(
            diffs[0].to_string(),
            "ruleset 'main': update remove rule required_signatures, remove rule required_status_checks"
        );
    }

    #[test]
    fn declared_parameter_and_field_changes_are_listed() {
        let mut current = main_spec();
        current.enforcement = Enforcement::Evaluate;
        current.bypass_actors = vec![BypassActor {
            actor_type: "RepositoryRole".into(),
            actor_id: Some(5),
            bypass_mode: "always".into(),
        }];
        let pull_request = current.rules.pull_request.as_mut().unwrap();
        pull_request.allowed_merge_methods = Some(vec![MergeMethod::Squash, MergeMethod::Merge]);
        current.rules.required_status_checks = Some(StatusChecksRule {
            strict: None,
            checks: Some(vec![StatusCheck {
                context: "A".into(),
                integration_id: None,
            }]),
        });
        let diffs = RepoRuleset::diff(&[live(current)], &rulesets(vec![main_spec()])).unwrap();
        assert_eq!(
            diffs[0].to_string(),
            "ruleset 'main': update enforcement evaluate -> active, \
             bypass_actors [RepositoryRole:5 (always)] -> [], \
             pull_request.allowed_merge_methods [merge, squash] -> [merge], \
             required_status_checks.strict unset -> true, \
             required_status_checks.checks [A (any app)] -> [A, B]"
        );
    }

    #[test]
    fn missing_rulesets_are_created_and_unmanaged_ones_follow_the_policy() {
        let other = live(RepoRulesetSpec {
            name: "tags".into(),
            target: RulesetTarget::Tag,
            ..main_spec()
        });
        let warn =
            RepoRuleset::diff(std::slice::from_ref(&other), &rulesets(vec![main_spec()])).unwrap();
        assert!(matches!(warn[0], RulesetDiff::Create(_)));
        assert_eq!(
            warn[1],
            RulesetDiff::Unmanaged {
                name: "tags".into(),
                severity: Severity::Warn
            }
        );
        let prune = RepoRuleset::diff(
            &[other],
            &RepoRulesetsSpec {
                unmanaged: Unmanaged::Prune,
                ..RepoRulesetsSpec::default()
            },
        )
        .unwrap();
        assert_eq!(prune[0].to_string(), "ruleset 'tags': delete (unmanaged)");
        assert!(prune[0].is_actionable());
    }

    #[test]
    fn unmodeled_rule_types_are_reported_without_failing() {
        let mut current = live(main_spec());
        current.unmodeled_rules = vec!["code_scanning".into()];
        let diffs = RepoRuleset::diff(&[current], &rulesets(vec![main_spec()])).unwrap();
        assert_eq!(diffs.len(), 1);
        assert!(!diffs[0].is_actionable());
        assert!(!diffs[0].is_unmanaged_error());
        assert_eq!(
            diffs[0].to_string(),
            "ruleset 'main': keeps rule types tools.toml does not model: code_scanning (warning)"
        );
    }

    #[test]
    fn validation_checks_names_include_and_merge_methods() {
        assert!(
            rulesets(vec![main_spec(), main_spec()])
                .validate(None)
                .is_err()
        );
        let mut no_include = main_spec();
        no_include.include.clear();
        assert!(rulesets(vec![no_include]).validate(None).is_err());

        assert!(
            rulesets(vec![main_spec()])
                .validate(Some(&settings(true, false)))
                .is_ok()
        );
        let mut squash = main_spec();
        squash
            .rules
            .pull_request
            .as_mut()
            .unwrap()
            .allowed_merge_methods = Some(vec![MergeMethod::Squash]);
        let error = rulesets(vec![squash.clone()])
            .validate(Some(&settings(true, false)))
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "invalid repository configuration: ruleset 'main': pull_request.allowed_merge_methods allows 'squash' but [github.repository.settings] sets allow_squash_merge = false"
        );
        // Without settings, the agreement check is skipped.
        assert!(rulesets(vec![squash]).validate(None).is_ok());
    }

    #[test]
    fn linear_history_rejects_merge_commits() {
        let mut linear = main_spec();
        linear.rules.required_linear_history = true;
        assert!(rulesets(vec![linear.clone()]).validate(None).is_err());

        linear.rules.pull_request = None;
        assert!(rulesets(vec![linear.clone()]).validate(None).is_ok());
        assert!(
            rulesets(vec![linear.clone()])
                .validate(Some(&settings(true, true)))
                .is_err()
        );
        assert!(
            rulesets(vec![linear])
                .validate(Some(&settings(false, true)))
                .is_ok()
        );
    }

    #[test]
    fn overlay_replaces_by_name_and_overrides_policy() {
        let base = rulesets(vec![main_spec()]);
        let mut replacement = main_spec();
        replacement.enforcement = Enforcement::Evaluate;
        let extra = RepoRulesetSpec {
            name: "release".into(),
            ..main_spec()
        };
        let spec = RepoRulesetsOverlay {
            unmanaged: Some(Unmanaged::Error),
            items: vec![replacement, extra],
            ..RepoRulesetsOverlay::default()
        }
        .apply_to(Some(&base))
        .unwrap();
        assert_eq!(spec.unmanaged, Unmanaged::Error);
        assert_eq!(spec.items.len(), 2);
        assert_eq!(spec.items[0].enforcement, Enforcement::Evaluate);
        assert_eq!(spec.items[1].name, "release");
    }

    #[test]
    fn deprecated_rulesets_are_deleted_and_not_double_reported() {
        let old = live(RepoRulesetSpec {
            name: "legacy".into(),
            ..main_spec()
        });
        let mut spec = rulesets(vec![main_spec()]);
        spec.deprecated = vec!["Legacy".into()];
        let diffs = RepoRuleset::diff(&[old], &spec).unwrap();
        assert!(matches!(diffs[0], RulesetDiff::Create(_)));
        assert!(matches!(
            diffs[1],
            RulesetDiff::Delete {
                id: 7,
                reason: DeleteReason::Deprecated,
                ..
            }
        ));
        assert_eq!(diffs.len(), 2);
        assert!(diffs[1].is_delete());
    }

    #[test]
    fn a_rename_updates_the_existing_ruleset_in_place() {
        let mut old = main_spec();
        old.name = "protect-main".into();
        let mut spec = rulesets(vec![main_spec()]);
        spec.renames = BTreeMap::from([("protect-main".into(), "main".into())]);
        let diffs = RepoRuleset::diff(&[live(old)], &spec).unwrap();
        assert_eq!(diffs.len(), 1);
        assert_eq!(
            diffs[0].to_string(),
            "ruleset 'main': update name 'protect-main' -> 'main'"
        );
        // Both names live is a collision.
        let mut other = main_spec();
        other.name = "protect-main".into();
        let err = RepoRuleset::diff(&[live(main_spec()), live(other)], &spec).unwrap_err();
        assert!(matches!(err, RepoPlanError::Collision(_)), "{err}");
        // A missing source just creates the target.
        let diffs = RepoRuleset::diff(&[], &spec).unwrap();
        assert!(matches!(diffs[0], RulesetDiff::Create(_)));
    }

    #[test]
    fn a_renamed_ruleset_still_reports_its_unmodeled_rules() {
        let mut old = live(RepoRulesetSpec {
            name: "protect-main".into(),
            ..main_spec()
        });
        old.unmodeled_rules = vec!["code_scanning".into()];
        let mut spec = rulesets(vec![main_spec()]);
        spec.renames = BTreeMap::from([("protect-main".into(), "main".into())]);
        let diffs = RepoRuleset::diff(&[old], &spec).unwrap();
        assert!(
            diffs
                .iter()
                .any(|d| matches!(d, RulesetDiff::UnmodeledRules { .. }))
        );
    }

    #[test]
    fn validation_rejects_conflicting_lifecycle_keys() {
        let invalid = |deprecated: &[&str], renames: &[(&str, &str)]| {
            let mut spec = rulesets(vec![main_spec()]);
            spec.deprecated = deprecated.iter().map(|name| (*name).to_owned()).collect();
            spec.renames = renames
                .iter()
                .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
                .collect();
            spec.validate(None).is_err()
        };
        assert!(invalid(&["main"], &[]), "declared and deprecated");
        assert!(invalid(&[], &[("a", "b"), ("b", "main")]), "chain");
        assert!(invalid(&[], &[("a", "nope")]), "undeclared target");
        assert!(invalid(&["a"], &[("a", "main")]), "renamed and deprecated");
        assert!(!invalid(&["old"], &[("a", "main")]));
    }

    #[test]
    fn the_overlay_unions_deprecated_and_merges_renames() {
        let mut base = rulesets(vec![main_spec()]);
        base.deprecated = vec!["a".into()];
        base.renames = BTreeMap::from([("x".into(), "main".into())]);
        let spec = RepoRulesetsOverlay {
            deprecated: vec!["a".into(), "b".into()],
            renames: BTreeMap::from([("y".into(), "main".into())]),
            ..RepoRulesetsOverlay::default()
        }
        .apply_to(Some(&base))
        .unwrap();
        assert_eq!(spec.deprecated, ["a", "b"]);
        assert_eq!(spec.renames.len(), 2);
    }

    fn tag_spec() -> RepoRulesetSpec {
        RepoRulesetSpec {
            name: "tags".into(),
            target: RulesetTarget::Tag,
            enforcement: Enforcement::Active,
            include: vec!["refs/tags/v*".into()],
            exclude: Vec::new(),
            bypass_actors: Vec::new(),
            rules: RulesetRules {
                creation: true,
                update: true,
                deletion: true,
                ..RulesetRules::default()
            },
        }
    }

    #[test]
    fn a_tag_ruleset_is_created_and_creation_and_update_are_authoritative() {
        let desired = rulesets(vec![tag_spec()]);
        let diffs = RepoRuleset::diff(&[], &desired).unwrap();
        assert!(
            matches!(&diffs[..], [RulesetDiff::Create(spec)] if spec.target == RulesetTarget::Tag)
        );

        let mut stale = tag_spec();
        stale.rules.creation = false;
        stale.rules.update = false;
        let diffs = RepoRuleset::diff(&[live(stale)], &desired).unwrap();
        let [RulesetDiff::Update { changes, .. }] = &diffs[..] else {
            panic!("expected one update, got {diffs:?}");
        };
        assert_eq!(changes, &["add rule creation", "add rule update"]);

        let mut extra = tag_spec();
        extra.rules.creation = true;
        let mut declared = tag_spec();
        declared.rules.creation = false;
        let diffs = RepoRuleset::diff(&[live(extra)], &rulesets(vec![declared])).unwrap();
        let [RulesetDiff::Update { changes, .. }] = &diffs[..] else {
            panic!("expected one update, got {diffs:?}");
        };
        assert_eq!(changes, &["remove rule creation"]);
        assert!(
            RepoRuleset::diff(&[live(tag_spec())], &desired)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_tag_ruleset_refuses_branch_only_rules() {
        let mut with_pr = tag_spec();
        with_pr.rules.pull_request = Some(PullRequestRule::default());
        let error = rulesets(vec![with_pr])
            .validate(None)
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("'tags'") && error.contains("pull_request"),
            "{error}"
        );

        let mut with_checks = tag_spec();
        with_checks.rules.required_status_checks = Some(StatusChecksRule::default());
        let error = rulesets(vec![with_checks])
            .validate(None)
            .unwrap_err()
            .to_string();
        assert!(error.contains("required_status_checks"), "{error}");

        assert!(rulesets(vec![tag_spec()]).validate(None).is_ok());
        // The same rules stay valid on a branch ruleset.
        let mut branch = main_spec();
        branch.rules.creation = true;
        assert!(rulesets(vec![branch]).validate(None).is_ok());
    }

    #[test]
    fn hidden_bypass_actors_are_never_read_as_none() {
        let plan = |read: BypassRead, declared: usize| {
            let mut desired = main_spec();
            desired.bypass_actors = (0..declared)
                .map(|id| BypassActor {
                    actor_type: "Team".into(),
                    actor_id: Some(id as u64),
                    bypass_mode: "always".into(),
                })
                .collect();
            let mut current = live(desired.clone());
            current.spec.bypass_actors = Vec::new();
            current.bypass_read = read;
            RepoRuleset::diff(&[current], &rulesets(vec![desired]))
        };

        assert_eq!(plan(BypassRead::Counted(0), 0).unwrap(), Vec::new());
        for (count, declared) in [(1, 0), (0, 1), (2, 1)] {
            let diffs = plan(BypassRead::Counted(count), declared).unwrap();
            assert_eq!(diffs.len(), 1, "{count} hidden, {declared} declared");
            let text = diffs[0].to_string();
            assert!(text.contains("hidden actor"), "{text}");
        }
        for read in [BypassRead::Counted(1), BypassRead::Unread] {
            let error = plan(read, 1).expect_err("identities cannot be compared");
            assert!(matches!(error, RepoPlanError::HiddenBypassActors { .. }));
        }
    }
}
