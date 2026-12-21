//! `[github.rulesets]` and `[github.overrides.<repo>.rulesets]`.
//!
//! Every table is strict, so a rule type or parameter `tools.toml` does not model fails to load.

use super::{UnmanagedConfig, default_rulesets};
use crate::domain::repo::{
    BypassActor, Enforcement, GITHUB_ACTIONS_APP_ID, MergeMethod, PullRequestRule, RepoRulesetSpec,
    RepoRulesetsOverlay, RepoRulesetsSpec, RulesetRules, RulesetTarget, StatusCheck,
    StatusChecksRule,
};
use serde::Deserialize;
use std::collections::BTreeMap;

/// What a declared ruleset applies to; push rulesets are not supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum TargetConfig {
    #[default]
    Branch,
    Tag,
}

impl From<TargetConfig> for RulesetTarget {
    fn from(config: TargetConfig) -> Self {
        match config {
            TargetConfig::Branch => Self::Branch,
            TargetConfig::Tag => Self::Tag,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum EnforcementConfig {
    #[default]
    Active,
    Evaluate,
    Disabled,
}

impl From<EnforcementConfig> for Enforcement {
    fn from(config: EnforcementConfig) -> Self {
        match config {
            EnforcementConfig::Active => Self::Active,
            EnforcementConfig::Evaluate => Self::Evaluate,
            EnforcementConfig::Disabled => Self::Disabled,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum MergeMethodConfig {
    Merge,
    Squash,
    Rebase,
}

impl From<MergeMethodConfig> for MergeMethod {
    fn from(config: MergeMethodConfig) -> Self {
        match config {
            MergeMethodConfig::Merge => Self::Merge,
            MergeMethodConfig::Squash => Self::Squash,
            MergeMethodConfig::Rebase => Self::Rebase,
        }
    }
}

/// Actor kinds as GitHub spells them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum ActorTypeConfig {
    Integration,
    OrganizationAdmin,
    RepositoryRole,
    Team,
    DeployKey,
}

impl ActorTypeConfig {
    const fn wire(self) -> &'static str {
        match self {
            Self::Integration => "Integration",
            Self::OrganizationAdmin => "OrganizationAdmin",
            Self::RepositoryRole => "RepositoryRole",
            Self::Team => "Team",
            Self::DeployKey => "DeployKey",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum BypassModeConfig {
    #[default]
    Always,
    PullRequest,
    Exempt,
}

impl BypassModeConfig {
    const fn wire(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::PullRequest => "pull_request",
            Self::Exempt => "exempt",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct BypassActorConfig {
    actor_type: ActorTypeConfig,
    /// Omitted only where GitHub has no id (deploy keys); `OrganizationAdmin` is `1`.
    #[serde(default)]
    actor_id: Option<u64>,
    #[serde(default)]
    bypass_mode: BypassModeConfig,
}

impl From<BypassActorConfig> for BypassActor {
    fn from(config: BypassActorConfig) -> Self {
        Self {
            actor_type: config.actor_type.wire().to_owned(),
            actor_id: config.actor_id,
            bypass_mode: config.bypass_mode.wire().to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PullRequestConfig {
    #[serde(default)]
    allowed_merge_methods: Option<Vec<MergeMethodConfig>>,
    #[serde(default)]
    required_approving_review_count: Option<u32>,
    #[serde(default)]
    dismiss_stale_reviews_on_push: Option<bool>,
    #[serde(default)]
    require_code_owner_review: Option<bool>,
    #[serde(default)]
    require_last_push_approval: Option<bool>,
    #[serde(default)]
    required_review_thread_resolution: Option<bool>,
}

impl From<PullRequestConfig> for PullRequestRule {
    fn from(config: PullRequestConfig) -> Self {
        Self {
            allowed_merge_methods: config
                .allowed_merge_methods
                .map(|methods| methods.into_iter().map(Into::into).collect()),
            required_approving_review_count: config.required_approving_review_count,
            dismiss_stale_reviews_on_push: config.dismiss_stale_reviews_on_push,
            require_code_owner_review: config.require_code_owner_review,
            require_last_push_approval: config.require_last_push_approval,
            required_review_thread_resolution: config.required_review_thread_resolution,
        }
    }
}

/// A required check: its context alone (reported by GitHub Actions) or a table naming the app.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
enum StatusCheckConfig {
    Context(String),
    Table(StatusCheckTableConfig),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusCheckTableConfig {
    context: String,
    #[serde(default = "default_integration_id")]
    integration_id: u64,
}

const fn default_integration_id() -> u64 {
    GITHUB_ACTIONS_APP_ID
}

impl From<StatusCheckConfig> for StatusCheck {
    fn from(config: StatusCheckConfig) -> Self {
        match config {
            StatusCheckConfig::Context(context) => Self::actions(context),
            StatusCheckConfig::Table(table) => Self {
                context: table.context,
                integration_id: Some(table.integration_id),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusChecksConfig {
    #[serde(default)]
    strict: Option<bool>,
    #[serde(default)]
    checks: Option<Vec<StatusCheckConfig>>,
}

impl From<StatusChecksConfig> for StatusChecksRule {
    fn from(config: StatusChecksConfig) -> Self {
        Self {
            strict: config.strict,
            checks: config
                .checks
                .map(|checks| checks.into_iter().map(Into::into).collect()),
        }
    }
}

/// The modeled rules; any other key fails to load.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RulesConfig {
    #[serde(default)]
    creation: bool,
    #[serde(default)]
    update: bool,
    #[serde(default)]
    deletion: bool,
    #[serde(default)]
    non_fast_forward: bool,
    #[serde(default)]
    required_linear_history: bool,
    #[serde(default)]
    required_signatures: bool,
    #[serde(default)]
    pull_request: Option<PullRequestConfig>,
    #[serde(default)]
    required_status_checks: Option<StatusChecksConfig>,
}

impl From<RulesConfig> for RulesetRules {
    fn from(config: RulesConfig) -> Self {
        Self {
            creation: config.creation,
            update: config.update,
            deletion: config.deletion,
            non_fast_forward: config.non_fast_forward,
            required_linear_history: config.required_linear_history,
            required_signatures: config.required_signatures,
            pull_request: config.pull_request.map(Into::into),
            required_status_checks: config.required_status_checks.map(Into::into),
        }
    }
}

/// One declared ruleset.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesetConfig {
    name: String,
    #[serde(default)]
    target: TargetConfig,
    #[serde(default)]
    enforcement: EnforcementConfig,
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    bypass_actors: Vec<BypassActorConfig>,
    #[serde(default)]
    rules: RulesConfig,
}

impl From<RulesetConfig> for RepoRulesetSpec {
    fn from(config: RulesetConfig) -> Self {
        Self {
            name: config.name,
            target: config.target.into(),
            enforcement: config.enforcement.into(),
            include: config.include,
            exclude: config.exclude,
            bypass_actors: config.bypass_actors.into_iter().map(Into::into).collect(),
            rules: config.rules.into(),
        }
    }
}

/// The shared `[github.rulesets]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesetsConfig {
    /// Ruleset names to delete.
    #[serde(default)]
    deprecated: Vec<String>,
    /// Ruleset renames, old name to declared name.
    #[serde(default)]
    renames: BTreeMap<String, String>,
    /// What to do with rulesets that exist on GitHub but are not declared.
    #[serde(default = "default_rulesets")]
    unmanaged: UnmanagedConfig,
    /// Desired rulesets.
    #[serde(default)]
    items: Vec<RulesetConfig>,
}

impl From<RulesetsConfig> for RepoRulesetsSpec {
    fn from(config: RulesetsConfig) -> Self {
        Self {
            deprecated: config.deprecated,
            renames: config.renames,
            unmanaged: config.unmanaged.into(),
            items: config.items.into_iter().map(Into::into).collect(),
        }
    }
}

/// A repository's `[github.overrides.<repo>.rulesets]` overlay.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesetsOverlayConfig {
    /// Additional ruleset names to delete.
    #[serde(default)]
    deprecated: Vec<String>,
    /// Additional or overriding renames.
    #[serde(default)]
    renames: BTreeMap<String, String>,
    /// Overrides what to do with undeclared rulesets when set.
    #[serde(default)]
    unmanaged: Option<UnmanagedConfig>,
    /// Additional or overriding rulesets.
    #[serde(default)]
    items: Vec<RulesetConfig>,
}

impl From<RulesetsOverlayConfig> for RepoRulesetsOverlay {
    fn from(config: RulesetsOverlayConfig) -> Self {
        Self {
            deprecated: config.deprecated,
            renames: config.renames,
            unmanaged: config.unmanaged.map(Into::into),
            items: config.items.into_iter().map(Into::into).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::repo::Unmanaged;

    fn parse(text: &str) -> Result<RepoRulesetsSpec, toml::de::Error> {
        toml::from_str::<RulesetsConfig>(text).map(Into::into)
    }

    #[test]
    fn the_issue_example_parses_with_defaults() {
        let spec = parse(
            r#"
            [[items]]
            name = "main"
            include = ["~DEFAULT_BRANCH"]

            [items.rules]
            deletion = true
            non_fast_forward = true
            pull_request = { allowed_merge_methods = ["merge"], required_approving_review_count = 0, dismiss_stale_reviews_on_push = true }
            required_status_checks = { strict = true, checks = ["Flake Check", { context = "Deploy", integration_id = 1234 }, { context = "Lint" }] }
            "#,
        )
        .unwrap();
        assert_eq!(spec.unmanaged, Unmanaged::Warn);
        let main = &spec.items[0];
        assert_eq!(main.target, RulesetTarget::Branch);
        assert_eq!(main.enforcement, Enforcement::Active);
        assert!(main.exclude.is_empty() && main.bypass_actors.is_empty());
        assert!(main.rules.deletion && main.rules.non_fast_forward);
        assert!(!main.rules.required_signatures);
        let pull_request = main.rules.pull_request.as_ref().unwrap();
        assert_eq!(
            pull_request.allowed_merge_methods,
            Some(vec![MergeMethod::Merge])
        );
        assert_eq!(pull_request.require_code_owner_review, None);
        let checks = main
            .rules
            .required_status_checks
            .as_ref()
            .unwrap()
            .checks
            .clone()
            .unwrap();
        assert_eq!(
            checks,
            vec![
                StatusCheck::actions("Flake Check"),
                StatusCheck {
                    context: "Deploy".into(),
                    integration_id: Some(1234)
                },
                StatusCheck::actions("Lint"),
            ]
        );
    }

    #[test]
    fn bypass_actors_read_github_spelling() {
        let spec = parse(
            r#"items = [{ name = "m", include = ["~ALL"], bypass_actors = [
                { actor_type = "RepositoryRole", actor_id = 5 },
                { actor_type = "DeployKey", bypass_mode = "pull_request" },
            ] }]"#,
        )
        .unwrap();
        assert_eq!(
            spec.items[0].bypass_actors,
            vec![
                BypassActor {
                    actor_type: "RepositoryRole".into(),
                    actor_id: Some(5),
                    bypass_mode: "always".into()
                },
                BypassActor {
                    actor_type: "DeployKey".into(),
                    actor_id: None,
                    bypass_mode: "pull_request".into()
                },
            ]
        );
        assert!(
            parse(r#"items = [{ name = "m", include = ["~ALL"], bypass_actors = [{ actor_type = "Admin" }] }]"#)
                .is_err()
        );
    }

    #[test]
    fn unsupported_shapes_fail_loudly() {
        // An unmodeled rule type, a typo in a parameter, a tag target, `delete` as policy and a
        // missing include all fail to load.
        for text in [
            r#"items = [{ name = "m", include = ["~ALL"], rules = { code_scanning = true } }]"#,
            r#"items = [{ name = "m", include = ["~ALL"], rules = { pull_request = { merge_methods = ["merge"] } } }]"#,
            r#"items = [{ name = "m", include = ["~ALL"], target = "push" }]"#,
            r#"unmanaged = "delete""#,
            r#"items = [{ name = "m" }]"#,
            r#"items = [{ name = "m", include = ["~ALL"], enforcement = "on" }]"#,
            r#"typo = 1"#,
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        assert!(toml::from_str::<RulesetsOverlayConfig>("typo = 1").is_err());
    }

    #[test]
    fn a_tag_ruleset_with_creation_and_update_parses() {
        let spec = parse(
            r#"
            [[items]]
            name = "tags"
            target = "tag"
            include = ["refs/tags/v*"]
            rules = { creation = true, update = true, deletion = true }
            "#,
        )
        .unwrap();
        let tags = &spec.items[0];
        assert_eq!(tags.target, RulesetTarget::Tag);
        assert!(tags.rules.creation && tags.rules.update && tags.rules.deletion);
        assert!(spec.validate(None).is_ok());
    }

    #[test]
    fn an_overlay_leaves_unmanaged_unset_unless_given() {
        let overlay: RepoRulesetsOverlay = toml::from_str::<RulesetsOverlayConfig>("items = []")
            .unwrap()
            .into();
        assert_eq!(overlay.unmanaged, None);
    }

    #[test]
    fn deprecated_and_renames_parse_in_both_tables() {
        let spec = parse(
            r#"
            deprecated = ["legacy"]
            renames = { protect-main = "main" }
            items = [{ name = "main", include = ["~ALL"] }]
            "#,
        )
        .unwrap();
        assert_eq!(spec.deprecated, ["legacy"]);
        assert_eq!(spec.renames["protect-main"], "main");
        let overlay: RepoRulesetsOverlay = toml::from_str::<RulesetsOverlayConfig>(
            r#"deprecated = ["x"]
renames = { a = "b" }"#,
        )
        .unwrap()
        .into();
        assert_eq!(overlay.deprecated, ["x"]);
        assert_eq!(overlay.renames["a"], "b");
    }
}
