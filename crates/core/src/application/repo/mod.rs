//! Synchronizing and auditing repository settings, labels, milestones, and rulesets.

use std::fmt;

use crate::domain::repo::{
    LabelDiff, MilestoneDiff, MilestoneItems, PendingClose, RepoPlan, RepoSpec, RepoState,
    RulesetDiff, SeenSettings, SettingDiff, UnappliedSetting,
};

/// Port for querying and modifying repository configuration on GitHub.
pub trait RepoPort {
    /// Reads current repository state for requested specification.
    ///
    /// # Errors
    ///
    /// Returns [`RepoSyncError::Read`] if reading fails.
    fn get_state(&self, spec: &RepoSpec) -> Result<RepoState, RepoSyncError>;

    /// Updates repository settings and returns the settings the reply to the write shows. An
    /// accepted write proves nothing by itself.
    ///
    /// # Errors
    ///
    /// Returns [`RepoSyncError::Write`] if applying updates fails.
    fn update_settings(&self, settings: &[SettingDiff]) -> Result<SeenSettings, RepoSyncError>;

    /// Reads the settings again, to verify a write.
    ///
    /// # Errors
    ///
    /// Returns [`RepoSyncError::Read`] if reading fails.
    fn read_settings(&self) -> Result<SeenSettings, RepoSyncError>;

    /// Applies a repository label difference (create, update, or delete).
    ///
    /// # Errors
    ///
    /// Returns [`RepoSyncError::Write`] if applying the difference fails.
    fn apply_label(&self, diff: &LabelDiff) -> Result<(), RepoSyncError>;

    /// Counts the issues and pull requests, open or closed, that carry the label `name`.
    ///
    /// # Errors
    ///
    /// Returns [`RepoSyncError::Read`] if the lookup fails.
    fn label_usage(&self, name: &str) -> Result<usize, RepoSyncError>;

    /// Reads what the milestone titled `title` still has open.
    ///
    /// # Errors
    ///
    /// Returns [`RepoSyncError::Read`] if the lookup fails or no milestone has that title.
    fn milestone_items(&self, title: &str) -> Result<MilestoneItems, RepoSyncError>;

    /// Applies a repository milestone difference (create, update, or delete).
    ///
    /// # Errors
    ///
    /// Returns [`RepoSyncError::Write`] if applying the difference fails.
    fn apply_milestone(&self, diff: &MilestoneDiff) -> Result<(), RepoSyncError>;

    /// Applies a repository ruleset difference (create, update, or delete).
    ///
    /// # Errors
    ///
    /// Returns [`RepoSyncError::Write`] if applying the difference fails.
    fn apply_ruleset(&self, diff: &RulesetDiff) -> Result<(), RepoSyncError>;
}

/// Execution mode for repository synchronization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoSyncMode {
    /// Audit only: report differences and return an error if settings or entities drift.
    Check,
    /// Dry run: report differences without applying them, succeeding.
    Preview,
    /// Apply: update GitHub repository to match desired configuration.
    Apply,
}

/// Errors occurring during repository synchronization.
#[derive(Debug, thiserror::Error)]
pub enum RepoSyncError {
    /// Failed to read current repository state.
    #[error("{0}")]
    Read(String),
    /// Failed to apply updated state.
    #[error("{0}")]
    Write(String),
    /// State drifted in check mode, or sync left a difference: an undeclared item at severity
    /// `error`, a held-back deletion or a setting that did not take effect.
    #[error("{0}")]
    Drift(Box<RepoSyncOutcome>),
}

/// Outcome of a repository sync run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoSyncOutcome {
    plan: RepoPlan,
    mode: RepoSyncMode,
    blocked: Vec<BlockedDeletion>,
    skipped: Vec<String>,
    pending_close: Option<String>,
    unapplied: Vec<UnappliedSetting>,
}

/// A deletion held back because issues or pull requests (open or closed) still carry the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedDeletion {
    /// What would be deleted (e.g. `label 'old'`).
    pub item: String,
    /// How many issues and pull requests (open or closed) still carry it.
    pub count: usize,
}

impl RepoSyncOutcome {
    /// New outcome with diffs under `mode`.
    #[must_use]
    pub const fn new(plan: RepoPlan, mode: RepoSyncMode) -> Self {
        Self {
            plan,
            mode,
            blocked: Vec::new(),
            skipped: Vec::new(),
            pending_close: None,
            unapplied: Vec::new(),
        }
    }

    /// The declared settings `sync` wrote that GitHub does not show.
    #[must_use]
    pub fn unapplied(&self) -> &[UnappliedSetting] {
        &self.unapplied
    }

    /// The outcome with the deletions held back for `blocked`.
    #[must_use]
    pub fn with_blocked(mut self, blocked: Vec<BlockedDeletion>) -> Self {
        self.blocked = blocked;
        self
    }

    /// The outcome with the deletions `--no-delete` skipped, as their descriptions.
    #[must_use]
    pub fn with_skipped(mut self, skipped: Vec<String>) -> Self {
        self.skipped = skipped;
        self
    }

    /// The release milestone `check` accepted as waiting for `sync` to close it.
    #[must_use]
    pub fn pending_close(&self) -> Option<&str> {
        self.pending_close.as_deref()
    }

    /// Deletions held back because issues or pull requests (open or closed) still carry the item.
    #[must_use]
    pub fn blocked(&self) -> &[BlockedDeletion] {
        &self.blocked
    }

    /// Descriptions of the deletions `--no-delete` skipped.
    #[must_use]
    pub fn skipped(&self) -> &[String] {
        &self.skipped
    }

    /// The reconciliation plan produced.
    #[must_use]
    pub const fn plan(&self) -> &RepoPlan {
        &self.plan
    }

    /// Execution mode of the run.
    #[must_use]
    pub const fn mode(&self) -> RepoSyncMode {
        self.mode
    }
}

impl fmt::Display for RepoSyncOutcome {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> fmt::Result {
        if let Some(title) = &self.pending_close {
            writeln!(
                formatter,
                "milestone '{title}': pending close, declared closed and still open on GitHub; run `tools repo milestones sync` after tagging"
            )?;
        }
        if !self.plan.has_diffs() {
            return writeln!(formatter, "repository configuration is in sync");
        }

        write!(formatter, "{}", self.plan)?;
        if !self.blocked.is_empty() {
            let state = if self.mode == RepoSyncMode::Apply {
                "not deleted"
            } else {
                "blocked"
            };
            writeln!(formatter, "Deletions held back:")?;
            for blocked in &self.blocked {
                writeln!(
                    formatter,
                    "  • {}: {state}, {} issue(s) or pull request(s), open or closed, still carry it; run `tools issues migrate` first",
                    blocked.item, blocked.count
                )?;
            }
        }
        if !self.skipped.is_empty() {
            writeln!(formatter, "Skipped by --no-delete:")?;
            for skipped in &self.skipped {
                writeln!(formatter, "  • {skipped}")?;
            }
        }

        if !self.unapplied.is_empty() {
            writeln!(formatter, "Settings that did not take effect:")?;
            for setting in &self.unapplied {
                writeln!(formatter, "  • {setting}")?;
            }
        }

        let unmanaged_failure = self.plan.has_unmanaged_errors();
        match self.mode {
            RepoSyncMode::Check => {
                if self.plan.has_actionable_drift() {
                    writeln!(formatter, "drift detected (check failed)")
                } else if unmanaged_failure {
                    writeln!(formatter, "undeclared items detected (check failed)")
                } else {
                    writeln!(formatter, "undeclared items reported (warnings only)")
                }
            }
            RepoSyncMode::Preview => writeln!(formatter, "dry-run: no changes applied"),
            RepoSyncMode::Apply => {
                if !self.unapplied.is_empty() {
                    writeln!(formatter, "settings did not take effect (sync failed)")?;
                } else if self.plan.has_actionable_drift() {
                    writeln!(formatter, "repository successfully updated")?;
                } else {
                    writeln!(formatter, "no changes applied")?;
                }
                if unmanaged_failure {
                    writeln!(formatter, "undeclared items remain (sync failed)")?;
                }
                if !self.blocked.is_empty() {
                    writeln!(formatter, "deletions held back (sync failed)")?;
                }
                Ok(())
            }
        }
    }
}

/// Orchestrates repository audit and synchronization.
#[derive(Debug)]
pub struct RepoSync<P> {
    port: P,
    desired: RepoSpec,
    no_delete: bool,
    pending_close: Option<PendingClose>,
}

impl<P: RepoPort> RepoSync<P> {
    /// Creates a `RepoSync` handler with desired configuration specification.
    #[must_use]
    pub const fn new(port: P, desired: RepoSpec) -> Self {
        Self {
            port,
            desired,
            no_delete: false,
            pending_close: None,
        }
    }

    /// Skips every deletion (labels, milestones, rulesets) when `no_delete`, so a sync can
    /// create and update without removing anything. Has no effect on [`RepoSyncMode::Check`].
    #[must_use]
    pub const fn with_no_delete(mut self, no_delete: bool) -> Self {
        self.no_delete = no_delete;
        self
    }

    /// Lets [`RepoSyncMode::Check`] accept `pending_close` while nothing but the release's
    /// bump issue is open in that milestone.
    #[must_use]
    pub fn with_pending_close(mut self, pending_close: Option<PendingClose>) -> Self {
        self.pending_close = pending_close;
        self
    }

    /// Runs repository sync under `mode`.
    ///
    /// # Errors
    ///
    /// Returns [`RepoSyncError`] if reading or writing fails, if in [`RepoSyncMode::Check`] actionable drift is found,
    /// if an undeclared item whose policy is `error` remains (after applying, in [`RepoSyncMode::Apply`]),
    /// or if a setting written by [`RepoSyncMode::Apply`] did not take effect.
    pub fn run(&self, mode: RepoSyncMode) -> Result<RepoSyncOutcome, RepoSyncError> {
        let current_state = self.port.get_state(&self.desired)?;
        let mut plan = current_state
            .plan(&self.desired)
            .map_err(|err| RepoSyncError::Read(err.to_string()))?;
        let accepted = if mode == RepoSyncMode::Check {
            self.accept_pending_close(&mut plan)?
        } else {
            None
        };

        let mut outcome = RepoSyncOutcome::new(plan, mode);
        outcome.pending_close = accepted;
        if !outcome.plan().has_diffs() {
            return Ok(outcome);
        }

        let skip_deletes = self.no_delete && mode != RepoSyncMode::Check;
        if skip_deletes {
            let skipped = skipped_deletions(outcome.plan());
            outcome = outcome.with_skipped(skipped);
        } else {
            let blocked = self.blocked_deletions(outcome.plan())?;
            outcome = outcome.with_blocked(blocked);
        }

        match mode {
            RepoSyncMode::Check => {
                if outcome.plan().has_actionable_drift() || outcome.plan().has_unmanaged_errors() {
                    Err(RepoSyncError::Drift(Box::new(outcome)))
                } else {
                    Ok(outcome)
                }
            }
            RepoSyncMode::Preview => Ok(outcome),
            RepoSyncMode::Apply => {
                outcome.unapplied = self.apply(outcome.plan(), skip_deletes, outcome.blocked())?;
                if outcome.plan().has_unmanaged_errors()
                    || !outcome.blocked().is_empty()
                    || !outcome.unapplied.is_empty()
                {
                    Err(RepoSyncError::Drift(Box::new(outcome)))
                } else {
                    Ok(outcome)
                }
            }
        }
    }

    /// Takes the pending close out of `plan` when what is open in the milestone allows it,
    /// returning its title. The milestone is only queried when `plan` holds that difference.
    fn accept_pending_close(&self, plan: &mut RepoPlan) -> Result<Option<String>, RepoSyncError> {
        let Some(pending) = &self.pending_close else {
            return Ok(None);
        };
        if !plan
            .milestone_diffs()
            .iter()
            .any(|diff| pending.matches(diff))
            || !pending.allows(&self.port.milestone_items(&pending.milestone)?)
        {
            return Ok(None);
        }
        plan.take_milestone_diff(|diff| pending.matches(diff));
        Ok(Some(pending.milestone.clone()))
    }

    /// The label deletions issues or pull requests (open or closed) still depend on. One lookup per label
    /// with a pending deletion, so nothing is queried when no label is deprecated or pruned. A
    /// failed lookup fails the run: an unknown count is never read as zero.
    fn blocked_deletions(&self, plan: &RepoPlan) -> Result<Vec<BlockedDeletion>, RepoSyncError> {
        let mut blocked = Vec::new();
        for diff in plan.label_diffs() {
            if let LabelDiff::Delete { name, .. } = diff {
                let count = self.port.label_usage(name)?;
                if count > 0 {
                    blocked.push(BlockedDeletion {
                        item: format!("label '{name}'"),
                        count,
                    });
                }
            }
        }
        Ok(blocked)
    }

    /// Applies `plan`, then returns the settings that did not take effect.
    fn apply(
        &self,
        plan: &RepoPlan,
        skip_deletes: bool,
        blocked: &[BlockedDeletion],
    ) -> Result<Vec<UnappliedSetting>, RepoSyncError> {
        let reply = if plan.setting_diffs().is_empty() {
            None
        } else {
            Some(self.port.update_settings(plan.setting_diffs())?)
        };
        let held_back = |diff: &LabelDiff| match diff {
            LabelDiff::Delete { name, .. } => {
                skip_deletes
                    || blocked
                        .iter()
                        .any(|item| item.item == format!("label '{name}'"))
            }
            _ => false,
        };
        for diff in plan
            .label_diffs()
            .iter()
            .filter(|d| d.is_actionable() && !held_back(d))
        {
            self.port.apply_label(diff)?;
        }
        for diff in plan
            .milestone_diffs()
            .iter()
            .filter(|d| d.is_actionable() && !(skip_deletes && d.is_delete()))
        {
            self.port.apply_milestone(diff)?;
        }
        // After the settings, which the rulesets' merge methods are validated against.
        for diff in plan
            .ruleset_diffs()
            .iter()
            .filter(|d| d.is_actionable() && !(skip_deletes && d.is_delete()))
        {
            self.port.apply_ruleset(diff)?;
        }
        // Last, so a setting that a later write reverted is caught too.
        match (reply, &self.desired.settings) {
            (Some(reply), Some(desired)) => {
                Ok(desired.unapplied(&reply, &self.port.read_settings()?))
            }
            _ => Ok(Vec::new()),
        }
    }
}

/// Every deletion in `plan`, described, for `--no-delete` to report.
fn skipped_deletions(plan: &RepoPlan) -> Vec<String> {
    let labels = plan
        .label_diffs()
        .iter()
        .filter(|diff| diff.is_delete())
        .map(ToString::to_string);
    let milestones = plan
        .milestone_diffs()
        .iter()
        .filter(|diff| diff.is_delete())
        .map(ToString::to_string);
    let rulesets = plan
        .ruleset_diffs()
        .iter()
        .filter(|diff| diff.is_delete())
        .map(ToString::to_string);
    labels.chain(milestones).chain(rulesets).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::repo::{
        RepoLabel, RepoLabelsSpec, RepoSettings, SettingDiff, Severity, Unmanaged,
    };
    use std::sync::Mutex;

    #[derive(Default)]
    struct MockRepoPort {
        state: RepoState,
        applied_settings: Mutex<Vec<Vec<SettingDiff>>>,
        applied_labels: Mutex<Vec<LabelDiff>>,
        applied_milestones: Mutex<Vec<MilestoneDiff>>,
        applied_rulesets: Mutex<Vec<RulesetDiff>>,
        usage: std::collections::BTreeMap<String, usize>,
        fail_usage: bool,
        items: Option<MilestoneItems>,
        items_queried: Mutex<Vec<String>>,
    }

    impl MockRepoPort {
        fn new(state: RepoState) -> Self {
            Self {
                state,
                applied_settings: Mutex::new(Vec::new()),
                applied_labels: Mutex::new(Vec::new()),
                applied_milestones: Mutex::new(Vec::new()),
                applied_rulesets: Mutex::new(Vec::new()),
                usage: std::collections::BTreeMap::new(),
                fail_usage: false,
                items: None,
                items_queried: Mutex::new(Vec::new()),
            }
        }

        fn with_usage(mut self, name: &str, count: usize) -> Self {
            self.usage.insert(name.into(), count);
            self
        }
    }

    impl RepoPort for MockRepoPort {
        fn get_state(&self, _spec: &RepoSpec) -> Result<RepoState, RepoSyncError> {
            Ok(self.state.clone())
        }

        fn update_settings(&self, settings: &[SettingDiff]) -> Result<SeenSettings, RepoSyncError> {
            self.applied_settings
                .lock()
                .unwrap()
                .push(settings.to_vec());
            Ok(SeenSettings::default())
        }

        fn read_settings(&self) -> Result<SeenSettings, RepoSyncError> {
            Ok(SeenSettings::default())
        }

        fn apply_label(&self, diff: &LabelDiff) -> Result<(), RepoSyncError> {
            self.applied_labels.lock().unwrap().push(diff.clone());
            Ok(())
        }

        fn label_usage(&self, name: &str) -> Result<usize, RepoSyncError> {
            if self.fail_usage {
                return Err(RepoSyncError::Read("search failed".into()));
            }
            Ok(self.usage.get(name).copied().unwrap_or(0))
        }

        fn milestone_items(&self, title: &str) -> Result<MilestoneItems, RepoSyncError> {
            self.items_queried.lock().unwrap().push(title.to_owned());
            self.items
                .clone()
                .ok_or_else(|| RepoSyncError::Read("no items".into()))
        }

        fn apply_milestone(&self, diff: &MilestoneDiff) -> Result<(), RepoSyncError> {
            self.applied_milestones.lock().unwrap().push(diff.clone());
            Ok(())
        }

        fn apply_ruleset(&self, diff: &RulesetDiff) -> Result<(), RepoSyncError> {
            self.applied_rulesets.lock().unwrap().push(diff.clone());
            Ok(())
        }
    }

    #[test]
    fn outcome_distinguishes_actionable_drift_from_unmanaged_items() {
        let unmanaged_label = LabelDiff::Unmanaged {
            name: "random-tag".into(),
            severity: Severity::Warn,
        };
        let plan = RepoPlan::new(Vec::new(), vec![unmanaged_label], Vec::new());
        let outcome = RepoSyncOutcome::new(plan.clone(), RepoSyncMode::Check);
        assert!(outcome.plan().has_diffs());
        assert!(!outcome.plan().has_actionable_drift());
        assert!(
            outcome
                .to_string()
                .contains("undeclared items reported (warnings only)")
        );

        let apply_unmanaged = RepoSyncOutcome::new(plan, RepoSyncMode::Apply);
        assert!(apply_unmanaged.to_string().contains("no changes applied"));

        let setting_diff = SettingDiff::AllowMergeCommit {
            current: false,
            desired: true,
        };
        let drift_plan = RepoPlan::new(vec![setting_diff], Vec::new(), Vec::new());
        let drift_outcome = RepoSyncOutcome::new(drift_plan.clone(), RepoSyncMode::Check);
        assert!(drift_outcome.plan().has_diffs());
        assert!(drift_outcome.plan().has_actionable_drift());
        assert!(
            drift_outcome
                .to_string()
                .contains("drift detected (check failed)")
        );

        let apply_drift = RepoSyncOutcome::new(drift_plan, RepoSyncMode::Apply);
        assert!(
            apply_drift
                .to_string()
                .contains("repository successfully updated")
        );
    }

    #[test]
    fn sync_runs_check_mode_and_reports_drift() {
        let port = MockRepoPort::new(RepoState::new(
            Some(RepoSettings {
                allow_merge_commit: false,
                allow_squash_merge: false,
                allow_rebase_merge: false,
                delete_branch_on_merge: true,
                merge_commit_title: Default::default(),
                merge_commit_message: Default::default(),
            }),
            Some(Vec::new()),
            Some(Vec::new()),
        ));
        let desired = RepoSettings {
            allow_merge_commit: true,
            allow_squash_merge: false,
            allow_rebase_merge: false,
            delete_branch_on_merge: true,
            merge_commit_title: Default::default(),
            merge_commit_message: Default::default(),
        };
        let sync = RepoSync::new(port, RepoSpec::new(Some(desired), None, None));

        let err = sync.run(RepoSyncMode::Check).unwrap_err();
        assert!(matches!(err, RepoSyncError::Drift(_)));
    }

    #[test]
    fn sync_applies_changes_to_port() {
        let port = MockRepoPort::new(RepoState::new(None, Some(Vec::new()), None));
        let desired_labels = RepoLabelsSpec {
            deprecated: vec!["old-label".into()],
            renames: Default::default(),
            unmanaged: Unmanaged::Warn,
            migrations: Default::default(),
            items: vec![RepoLabel::new("type:feat", "1d76db", "Feature")],
        };
        let sync = RepoSync::new(port, RepoSpec::new(None, Some(desired_labels), None));

        let outcome = sync.run(RepoSyncMode::Apply).unwrap();
        assert!(outcome.plan().has_diffs());
        assert_eq!(outcome.mode(), RepoSyncMode::Apply);
        assert_eq!(sync.port.applied_labels.lock().unwrap().len(), 1);
    }

    fn deprecated_labels_spec() -> RepoLabelsSpec {
        RepoLabelsSpec {
            deprecated: vec!["old-label".into()],
            renames: Default::default(),
            unmanaged: Unmanaged::Warn,
            migrations: Default::default(),
            items: vec![RepoLabel::new("type:feat", "1d76db", "Feature")],
        }
    }

    fn labels_state() -> RepoState {
        RepoState::new(
            None,
            Some(vec![RepoLabel::new("old-label", "cccccc", "Old")]),
            None,
        )
    }

    fn applied_label_names(port: &MockRepoPort) -> Vec<String> {
        port.applied_labels
            .lock()
            .unwrap()
            .iter()
            .map(|diff| match diff {
                LabelDiff::Create(label) => format!("create {}", label.name),
                LabelDiff::Delete { name, .. } => format!("delete {name}"),
                other => other.to_string(),
            })
            .collect()
    }

    #[test]
    fn a_deprecated_label_on_open_issues_is_not_deleted_and_fails_the_sync() {
        let port = MockRepoPort::new(labels_state()).with_usage("old-label", 3);
        let sync = RepoSync::new(
            port,
            RepoSpec::new(None, Some(deprecated_labels_spec()), None),
        );

        let RepoSyncError::Drift(outcome) = sync.run(RepoSyncMode::Apply).unwrap_err() else {
            panic!("a held-back deletion fails the sync");
        };
        assert_eq!(
            outcome.blocked(),
            [BlockedDeletion {
                item: "label 'old-label'".into(),
                count: 3
            }]
        );
        assert!(outcome.to_string().contains("3 issue(s)"));
        assert!(outcome.to_string().contains("tools issues migrate"));
        // the new label is still created
        assert_eq!(applied_label_names(&sync.port), ["create type:feat"]);
    }

    #[test]
    fn a_deprecated_label_on_no_open_issue_is_deleted() {
        let port = MockRepoPort::new(labels_state());
        let sync = RepoSync::new(
            port,
            RepoSpec::new(None, Some(deprecated_labels_spec()), None),
        );

        let outcome = sync.run(RepoSyncMode::Apply).unwrap();
        assert!(outcome.blocked().is_empty());
        assert_eq!(
            applied_label_names(&sync.port),
            ["create type:feat", "delete old-label"]
        );
    }

    #[test]
    fn a_pruned_undeclared_label_on_open_issues_is_held_back_too() {
        let mut spec = deprecated_labels_spec();
        spec.deprecated.clear();
        spec.unmanaged = Unmanaged::Prune;
        let port = MockRepoPort::new(labels_state()).with_usage("old-label", 1);
        let sync = RepoSync::new(port, RepoSpec::new(None, Some(spec), None));

        assert!(matches!(
            sync.run(RepoSyncMode::Apply),
            Err(RepoSyncError::Drift(_))
        ));
        assert_eq!(applied_label_names(&sync.port), ["create type:feat"]);
    }

    #[test]
    fn check_reports_a_blocked_label_as_drift_without_writing() {
        let port = MockRepoPort::new(labels_state()).with_usage("old-label", 2);
        let sync = RepoSync::new(
            port,
            RepoSpec::new(None, Some(deprecated_labels_spec()), None),
        );

        let RepoSyncError::Drift(outcome) = sync.run(RepoSyncMode::Check).unwrap_err() else {
            panic!("check fails on the pending deletion");
        };
        assert!(outcome.to_string().contains("blocked, 2 issue(s)"));
        assert!(applied_label_names(&sync.port).is_empty());
    }

    #[test]
    fn a_failed_usage_lookup_fails_closed() {
        let mut port = MockRepoPort::new(labels_state());
        port.fail_usage = true;
        let sync = RepoSync::new(
            port,
            RepoSpec::new(None, Some(deprecated_labels_spec()), None),
        );

        assert!(matches!(
            sync.run(RepoSyncMode::Apply),
            Err(RepoSyncError::Read(_))
        ));
        assert!(applied_label_names(&sync.port).is_empty());
    }

    #[test]
    fn no_delete_creates_and_updates_but_never_deletes_or_looks_up_usage() {
        let mut port = MockRepoPort::new(labels_state());
        port.fail_usage = true; // proves no lookup happens
        let sync = RepoSync::new(
            port,
            RepoSpec::new(None, Some(deprecated_labels_spec()), None),
        )
        .with_no_delete(true);

        let outcome = sync.run(RepoSyncMode::Apply).unwrap();
        assert_eq!(applied_label_names(&sync.port), ["create type:feat"]);
        assert_eq!(outcome.skipped().len(), 1);
        assert!(outcome.to_string().contains("Skipped by --no-delete"));
        assert!(outcome.to_string().contains("delete (deprecated)"));
    }

    #[test]
    fn no_delete_also_skips_milestone_deletions() {
        let spec = milestone_spec(Unmanaged::Prune);
        let port = MockRepoPort::new(milestone_state(&["stale"]));
        let sync = RepoSync::new(port, spec).with_no_delete(true);

        sync.run(RepoSyncMode::Apply).unwrap();
        assert!(
            sync.port
                .applied_milestones
                .lock()
                .unwrap()
                .iter()
                .all(|diff| !diff.is_delete())
        );
    }

    fn milestone_state(titles: &[&str]) -> RepoState {
        let milestones = titles
            .iter()
            .zip(1u64..)
            .map(|(title, number)| crate::domain::repo::RepoMilestone {
                number,
                title: (*title).into(),
                description: String::new(),
                state: crate::domain::repo::MilestoneState::Open,
            })
            .collect();
        RepoState::new(None, None, Some(milestones))
    }

    fn milestone_spec(policy: Unmanaged) -> RepoSpec {
        let milestones = crate::domain::repo::RepoMilestonesSpec {
            unmanaged: policy,
            items: vec![crate::domain::repo::RepoMilestoneSpec {
                title: "v0.3.0".into(),
                description: String::new(),
                state: crate::domain::repo::MilestoneState::Open,
            }],
            ..Default::default()
        };
        RepoSpec::new(None, None, Some(milestones))
    }

    #[test]
    fn check_fails_on_an_undeclared_milestone_and_names_it() {
        let sync = RepoSync::new(
            MockRepoPort::new(milestone_state(&["v0.3.0", "v0.4.0"])),
            milestone_spec(Unmanaged::Error),
        );
        let Err(RepoSyncError::Drift(outcome)) = sync.run(RepoSyncMode::Check) else {
            panic!("expected the check to fail");
        };
        let text = outcome.to_string();
        assert!(text.contains("'v0.4.0'"), "{text}");
        assert!(
            text.contains("undeclared items detected (check failed)"),
            "{text}"
        );
    }

    #[test]
    fn check_passes_when_every_milestone_is_declared() {
        let sync = RepoSync::new(
            MockRepoPort::new(milestone_state(&["v0.3.0"])),
            milestone_spec(Unmanaged::Error),
        );
        assert!(sync.run(RepoSyncMode::Check).is_ok());
    }

    #[test]
    fn check_only_warns_under_warn_and_says_nothing_under_ignore() {
        let warn = RepoSync::new(
            MockRepoPort::new(milestone_state(&["v0.3.0", "v0.4.0"])),
            milestone_spec(Unmanaged::Warn),
        );
        let outcome = warn.run(RepoSyncMode::Check).unwrap();
        assert!(outcome.to_string().contains("'v0.4.0'"));
        let ignore = RepoSync::new(
            MockRepoPort::new(milestone_state(&["v0.3.0", "v0.4.0"])),
            milestone_spec(Unmanaged::Ignore),
        );
        let outcome = ignore.run(RepoSyncMode::Check).unwrap();
        assert!(!outcome.plan().has_diffs());
    }

    #[test]
    fn sync_prunes_under_prune_and_leaves_no_failure() {
        let sync = RepoSync::new(
            MockRepoPort::new(milestone_state(&["v0.3.0", "v0.4.0"])),
            milestone_spec(Unmanaged::Prune),
        );
        sync.run(RepoSyncMode::Apply).unwrap();
        assert_eq!(sync.port.applied_milestones.lock().unwrap().len(), 1);
    }

    #[test]
    fn sync_applies_the_rest_then_fails_while_an_error_item_remains() {
        let mut spec = milestone_spec(Unmanaged::Error);
        spec.labels = Some(RepoLabelsSpec {
            items: vec![RepoLabel::new("type:feat", "1d76db", "Feature")],
            ..Default::default()
        });
        let state = RepoState::new(
            None,
            Some(Vec::new()),
            milestone_state(&["v0.3.0", "v0.4.0"]).milestones,
        );
        let sync = RepoSync::new(MockRepoPort::new(state), spec);
        let Err(RepoSyncError::Drift(outcome)) = sync.run(RepoSyncMode::Apply) else {
            panic!("expected sync to fail");
        };
        assert_eq!(sync.port.applied_labels.lock().unwrap().len(), 1);
        let text = outcome.to_string();
        assert!(text.contains("'v0.4.0'"), "{text}");
        assert!(
            text.contains("undeclared items remain (sync failed)"),
            "{text}"
        );
    }

    fn ruleset(name: &str, deletion: bool) -> crate::domain::repo::RepoRulesetSpec {
        crate::domain::repo::RepoRulesetSpec {
            name: name.into(),
            target: crate::domain::repo::RulesetTarget::Branch,
            enforcement: crate::domain::repo::Enforcement::Active,
            include: vec!["~DEFAULT_BRANCH".into()],
            exclude: Vec::new(),
            bypass_actors: Vec::new(),
            rules: crate::domain::repo::RulesetRules {
                deletion,
                ..Default::default()
            },
        }
    }

    fn ruleset_state(deletion: bool, unmodeled: &[&str]) -> RepoState {
        RepoState::default().with_rulesets(Some(vec![crate::domain::repo::RepoRuleset {
            bypass_read: crate::domain::repo::BypassRead::Listed,
            id: 9,
            spec: ruleset("main", deletion),
            unmodeled_rules: unmodeled.iter().map(|rule| (*rule).to_owned()).collect(),
        }]))
    }

    fn ruleset_spec() -> RepoSpec {
        RepoSpec::default().with_rulesets(Some(crate::domain::repo::RepoRulesetsSpec {
            unmanaged: Unmanaged::Warn,
            items: vec![ruleset("main", true)],
            ..crate::domain::repo::RepoRulesetsSpec::default()
        }))
    }

    #[test]
    fn unmodeled_ruleset_rules_warn_without_failing_check() {
        let sync = RepoSync::new(
            MockRepoPort::new(ruleset_state(true, &["code_scanning"])),
            ruleset_spec(),
        );
        let outcome = sync.run(RepoSyncMode::Check).unwrap();
        let text = outcome.to_string();
        assert!(text.contains("Rulesets:"), "{text}");
        assert!(text.contains("code_scanning"), "{text}");
        assert!(text.contains("warnings only"), "{text}");
    }

    #[test]
    fn ruleset_drift_fails_check_and_sync_applies_only_actionable_diffs() {
        let check = RepoSync::new(
            MockRepoPort::new(ruleset_state(false, &["code_scanning"])),
            ruleset_spec(),
        );
        assert!(matches!(
            check.run(RepoSyncMode::Check),
            Err(RepoSyncError::Drift(_))
        ));

        let sync = RepoSync::new(
            MockRepoPort::new(ruleset_state(false, &["code_scanning"])),
            ruleset_spec(),
        );
        sync.run(RepoSyncMode::Apply).unwrap();
        let applied = sync.port.applied_rulesets.lock().unwrap();
        assert_eq!(applied.len(), 1);
        assert!(matches!(applied[0], RulesetDiff::Update { id: 9, .. }));
    }

    #[test]
    fn no_delete_skips_deprecated_ruleset_deletions_but_applies_renames() {
        let mut spec = RepoSpec::default().with_rulesets(Some({
            let mut rulesets = crate::domain::repo::RepoRulesetsSpec::default();
            rulesets.items = vec![ruleset("main", true)];
            rulesets.deprecated = vec!["old".into()];
            rulesets
        }));
        let main = ruleset_state(true, &[]).rulesets.unwrap()[0].clone();
        let mut old = main.clone();
        old.id = 4;
        old.spec.name = "old".into();
        let state = RepoState::default().with_rulesets(Some(vec![main, old]));

        let sync = RepoSync::new(MockRepoPort::new(state.clone()), spec.clone());
        assert!(matches!(
            sync.run(RepoSyncMode::Check),
            Err(RepoSyncError::Drift(_))
        ));
        let sync = RepoSync::new(MockRepoPort::new(state.clone()), spec.clone());
        sync.run(RepoSyncMode::Apply).unwrap();
        assert!(sync.port.applied_rulesets.lock().unwrap()[0].is_delete());

        let sync = RepoSync::new(MockRepoPort::new(state), spec.clone()).with_no_delete(true);
        let _ = sync.run(RepoSyncMode::Apply);
        assert!(sync.port.applied_rulesets.lock().unwrap().is_empty());

        // A rename is an update, which `no_delete` keeps.
        spec.rulesets.as_mut().unwrap().deprecated.clear();
        spec.rulesets.as_mut().unwrap().renames =
            std::collections::BTreeMap::from([("old".into(), "main".into())]);
        let renamed = RepoState::default().with_rulesets(Some(vec![{
            let mut live = ruleset_state(true, &[]).rulesets.unwrap()[0].clone();
            live.spec.name = "old".into();
            live
        }]));
        let sync = RepoSync::new(MockRepoPort::new(renamed), spec).with_no_delete(true);
        sync.run(RepoSyncMode::Apply).unwrap();
        let applied = sync.port.applied_rulesets.lock().unwrap();
        assert!(
            matches!(&applied[0], RulesetDiff::Update { desired, .. } if desired.name == "main")
        );
    }

    fn pending_setup() -> (MockRepoPort, RepoSpec, PendingClose) {
        use crate::domain::repo::{
            MilestoneState, RepoMilestone, RepoMilestoneSpec, RepoMilestonesSpec,
        };
        let state = RepoState {
            milestones: Some(vec![RepoMilestone {
                number: 1,
                title: "v1.0.0".into(),
                description: String::new(),
                state: MilestoneState::Open,
            }]),
            ..RepoState::default()
        };
        let spec = RepoSpec {
            milestones: Some(RepoMilestonesSpec {
                items: vec![RepoMilestoneSpec {
                    title: "v1.0.0".into(),
                    description: String::new(),
                    state: MilestoneState::Closed,
                }],
                ..RepoMilestonesSpec::default()
            }),
            ..RepoSpec::default()
        };
        let pending = PendingClose {
            milestone: "v1.0.0".into(),
            version: crate::domain::release::Version::new("1.0.0"),
            issue_title: "bump".into(),
        };
        (MockRepoPort::new(state), spec, pending)
    }

    #[test]
    fn a_pending_close_whose_open_items_cannot_be_read_fails_the_check() {
        let (port, spec, pending) = pending_setup();
        let sync = RepoSync::new(port, spec).with_pending_close(Some(pending));
        assert!(matches!(
            sync.run(RepoSyncMode::Check),
            Err(RepoSyncError::Read(_))
        ));
    }

    #[test]
    fn sync_closes_the_milestone_without_reading_its_open_items() {
        let (port, spec, pending) = pending_setup();
        let sync = RepoSync::new(port, spec).with_pending_close(Some(pending));
        let outcome = sync.run(RepoSyncMode::Apply).unwrap();
        assert_eq!(outcome.pending_close(), None);
        assert_eq!(sync.port.applied_milestones.lock().unwrap().len(), 1);
        assert!(sync.port.items_queried.lock().unwrap().is_empty());
    }
}
