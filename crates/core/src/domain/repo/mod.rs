//! Repository merge and branch settings, labels, milestones, and rulesets enforced on GitHub.

mod coord;
mod label;
mod milestone;
mod pending_close;
mod plan;
mod reconcile;
mod ruleset;
mod settings;
mod unmanaged;

pub(crate) use self::reconcile::{
    ReconcileHandler, overlay_by_key, reconcile_by_key, union_names, validate_collection_spec,
};

pub use self::coord::Repo;
pub use self::label::{LabelDiff, RepoLabel, RepoLabelsOverlay, RepoLabelsSpec};
pub use self::milestone::{
    MilestoneDiff, MilestoneState, RepoMilestone, RepoMilestoneSpec, RepoMilestonesOverlay,
    RepoMilestonesSpec,
};
pub use self::pending_close::{MilestoneItem, MilestoneItems, PendingClose};
pub use self::plan::{DeleteReason, RepoPlan, RepoPlanError, RepoSpec, RepoState};
pub use self::ruleset::{
    BypassActor, BypassRead, Enforcement, GITHUB_ACTIONS_APP_ID, MergeMethod, PullRequestRule,
    RepoRuleset, RepoRulesetSpec, RepoRulesetsOverlay, RepoRulesetsSpec, RulesetDiff, RulesetRules,
    RulesetTarget, StatusCheck, StatusChecksRule,
};
pub use self::settings::{
    MergeCommitMessage, MergeCommitTitle, RepoSettings, SeenSettings, SettingDiff, UnappliedSetting,
};
pub use self::unmanaged::{Severity, Unmanaged};
