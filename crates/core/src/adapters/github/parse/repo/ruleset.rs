//! Repository rulesets as the REST API answers them.

use serde::Deserialize;

use crate::adapters::github::error::GhError;
use crate::adapters::github::parse::bad_reply;
use crate::domain::repo::{
    BypassActor, BypassRead, Enforcement, MergeMethod, PullRequestRule, RepoRuleset,
    RepoRulesetSpec, RulesetRules, RulesetTarget, StatusCheck, StatusChecksRule,
};

/// One entry of `GET /repos/{owner}/{repo}/rulesets`.
#[derive(Debug, Deserialize)]
struct WireRulesetSummary {
    id: u64,
    #[serde(default)]
    source_type: Option<String>,
}

/// Reads the ids of the repository-level rulesets from the pages of the list endpoint
/// (`gh api --paginate --slurp`), skipping rulesets inherited from the organisation.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed.
pub fn parse_repo_ruleset_ids(json: &str) -> Result<Vec<u64>, GhError> {
    let pages: Vec<Vec<WireRulesetSummary>> =
        serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    Ok(pages
        .into_iter()
        .flatten()
        .filter(|summary| {
            summary
                .source_type
                .as_deref()
                .is_none_or(|t| t == "Repository")
        })
        .map(|summary| summary.id)
        .collect())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum WireTarget {
    Branch,
    Tag,
    Push,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum WireEnforcement {
    Active,
    Evaluate,
    Disabled,
}

#[derive(Debug, Deserialize)]
struct WireRuleset {
    id: u64,
    name: String,
    target: WireTarget,
    enforcement: WireEnforcement,
    #[serde(default)]
    conditions: Option<WireConditions>,
    #[serde(default)]
    bypass_actors: Option<Vec<WireActor>>,
    #[serde(default)]
    rules: Vec<WireRule>,
}

#[derive(Debug, Deserialize)]
struct WireConditions {
    #[serde(default)]
    ref_name: Option<WireRefName>,
}

#[derive(Debug, Deserialize)]
struct WireRefName {
    #[serde(default)]
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct WireActor {
    #[serde(default)]
    actor_id: Option<u64>,
    actor_type: String,
    #[serde(default)]
    bypass_mode: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireRule {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    parameters: Option<serde_json::Value>,
}

#[derive(Debug, Default, Deserialize)]
struct WirePullRequest {
    #[serde(default)]
    allowed_merge_methods: Option<Vec<WireMergeMethod>>,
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

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum WireMergeMethod {
    Merge,
    Squash,
    Rebase,
}

#[derive(Debug, Default, Deserialize)]
struct WireStatusChecks {
    #[serde(default)]
    strict_required_status_checks_policy: Option<bool>,
    #[serde(default)]
    required_status_checks: Option<Vec<WireStatusCheck>>,
}

#[derive(Debug, Deserialize)]
struct WireStatusCheck {
    context: String,
    #[serde(default)]
    integration_id: Option<u64>,
}

fn parameters<T: Default + serde::de::DeserializeOwned>(
    parameters: Option<serde_json::Value>,
) -> Result<T, GhError> {
    match parameters {
        Some(serde_json::Value::Null) | None => Ok(T::default()),
        Some(value) => serde_json::from_value(value).map_err(|error| bad_reply(&error)),
    }
}

/// Parses one ruleset from `GET /repos/{owner}/{repo}/rulesets/{id}`. Rule types and parameters
/// `tools.toml` does not model are not kept here; the adapter re-reads them before an update.
///
/// # Errors
///
/// Returns [`GhError::BadReply`] when the reply cannot be parsed.
pub fn parse_repo_ruleset(json: &str) -> Result<RepoRuleset, GhError> {
    let wire: WireRuleset = serde_json::from_str(json).map_err(|error| bad_reply(&error))?;
    let mut rules = RulesetRules::default();
    let mut unmodeled_rules = Vec::new();
    for rule in wire.rules {
        match rule.kind.as_str() {
            "creation" => rules.creation = true,
            "update" => rules.update = true,
            "deletion" => rules.deletion = true,
            "non_fast_forward" => rules.non_fast_forward = true,
            "required_linear_history" => rules.required_linear_history = true,
            "required_signatures" => rules.required_signatures = true,
            "pull_request" => {
                let wire: WirePullRequest = parameters(rule.parameters)?;
                rules.pull_request = Some(PullRequestRule {
                    allowed_merge_methods: wire.allowed_merge_methods.map(|methods| {
                        methods
                            .into_iter()
                            .map(|method| match method {
                                WireMergeMethod::Merge => MergeMethod::Merge,
                                WireMergeMethod::Squash => MergeMethod::Squash,
                                WireMergeMethod::Rebase => MergeMethod::Rebase,
                            })
                            .collect()
                    }),
                    required_approving_review_count: wire.required_approving_review_count,
                    dismiss_stale_reviews_on_push: wire.dismiss_stale_reviews_on_push,
                    require_code_owner_review: wire.require_code_owner_review,
                    require_last_push_approval: wire.require_last_push_approval,
                    required_review_thread_resolution: wire.required_review_thread_resolution,
                });
            }
            "required_status_checks" => {
                let wire: WireStatusChecks = parameters(rule.parameters)?;
                rules.required_status_checks = Some(StatusChecksRule {
                    strict: wire.strict_required_status_checks_policy,
                    checks: wire.required_status_checks.map(|checks| {
                        checks
                            .into_iter()
                            .map(|check| StatusCheck {
                                context: check.context,
                                integration_id: check.integration_id,
                            })
                            .collect()
                    }),
                });
            }
            _ => unmodeled_rules.push(rule.kind),
        }
    }
    let ref_name = wire.conditions.and_then(|conditions| conditions.ref_name);
    let (include, exclude) = ref_name.map_or_else(
        || (Vec::new(), Vec::new()),
        |ref_name| (ref_name.include, ref_name.exclude),
    );
    let bypass_read = if wire.bypass_actors.is_some() {
        BypassRead::Listed
    } else {
        BypassRead::Unread
    };
    Ok(RepoRuleset {
        id: wire.id,
        bypass_read,
        spec: RepoRulesetSpec {
            name: wire.name,
            target: match wire.target {
                WireTarget::Branch => RulesetTarget::Branch,
                WireTarget::Tag => RulesetTarget::Tag,
                WireTarget::Push => RulesetTarget::Push,
            },
            enforcement: match wire.enforcement {
                WireEnforcement::Active => Enforcement::Active,
                WireEnforcement::Evaluate => Enforcement::Evaluate,
                WireEnforcement::Disabled => Enforcement::Disabled,
            },
            include,
            exclude,
            bypass_actors: wire
                .bypass_actors
                .unwrap_or_default()
                .into_iter()
                .map(|actor| BypassActor {
                    actor_type: actor.actor_type,
                    actor_id: actor.actor_id,
                    bypass_mode: actor.bypass_mode.unwrap_or_else(|| "always".to_owned()),
                })
                .collect(),
            rules,
        },
        unmodeled_rules,
    })
}

#[cfg(test)]
/// Test fixture: this repository's `main` ruleset as GitHub answered it on 2026-12-05, plus `code_scanning`.
pub(crate) const MAIN: &str = r#"{"id":25920254,"name":"main","target":"branch","source_type":"Repository","source":"jaoppb/tools","enforcement":"active","conditions":{"ref_name":{"exclude":[],"include":["~DEFAULT_BRANCH","refs/heads/release/v0.3"]}},"rules":[{"type":"deletion"},{"type":"non_fast_forward"},{"type":"pull_request","parameters":{"required_approving_review_count":0,"dismiss_stale_reviews_on_push":true,"required_reviewers":[],"require_code_owner_review":false,"require_last_push_approval":false,"required_review_thread_resolution":false,"require_extra_approval_for_unattributed_changes":true,"allowed_merge_methods":["merge"]}},{"type":"required_status_checks","parameters":{"strict_required_status_checks_policy":true,"do_not_enforce_on_create":false,"required_status_checks":[{"context":"Workspace Check & Test","integration_id":15368},{"context":"Audit Issue Workflow Rules","integration_id":15368},{"context":"Flake Check","integration_id":15368}]}},{"type":"code_scanning","parameters":{"code_scanning_tools":[]}}],"bypass_actors":[],"current_user_can_bypass":"never"}"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_live_ruleset_and_names_unmodeled_rules() {
        let ruleset = parse_repo_ruleset(MAIN).unwrap();
        assert_eq!(ruleset.id, 25_920_254);
        assert_eq!(ruleset.spec.name, "main");
        assert_eq!(ruleset.spec.target, RulesetTarget::Branch);
        assert_eq!(
            ruleset.spec.include,
            ["~DEFAULT_BRANCH", "refs/heads/release/v0.3"]
        );
        assert!(ruleset.spec.rules.deletion && ruleset.spec.rules.non_fast_forward);
        assert!(!ruleset.spec.rules.required_signatures);
        let pull_request = ruleset.spec.rules.pull_request.unwrap();
        assert_eq!(
            pull_request.allowed_merge_methods,
            Some(vec![MergeMethod::Merge])
        );
        assert_eq!(pull_request.require_code_owner_review, Some(false));
        let checks = ruleset.spec.rules.required_status_checks.unwrap();
        assert_eq!(checks.strict, Some(true));
        assert_eq!(
            checks.checks.unwrap()[2],
            StatusCheck::actions("Flake Check")
        );
        assert_eq!(ruleset.unmodeled_rules, ["code_scanning"]);
    }

    #[test]
    fn missing_conditions_and_actors_read_as_empty() {
        let ruleset = parse_repo_ruleset(
            r#"{"id":1,"name":"t","target":"tag","enforcement":"evaluate","bypass_actors":[{"actor_type":"DeployKey","actor_id":null}]}"#,
        )
        .unwrap();
        assert_eq!(ruleset.spec.target, RulesetTarget::Tag);
        assert_eq!(ruleset.spec.enforcement, Enforcement::Evaluate);
        assert!(ruleset.spec.include.is_empty());
        assert_eq!(ruleset.spec.bypass_actors[0].bypass_mode, "always");
        assert_eq!(ruleset.spec.bypass_actors[0].actor_id, None);
    }

    #[test]
    fn list_pages_keep_only_repository_rulesets() {
        let ids = parse_repo_ruleset_ids(
            r#"[[{"id":1,"source_type":"Repository"},{"id":2,"source_type":"Organization"}],[{"id":3}]]"#,
        )
        .unwrap();
        assert_eq!(ids, [1, 3]);
    }

    #[test]
    fn creation_and_update_rules_are_modeled_not_unmodeled() {
        let ruleset = parse_repo_ruleset(
            r#"{"id":2,"name":"tags","target":"tag","enforcement":"active","conditions":{"ref_name":{"include":["refs/tags/v*"],"exclude":[]}},"rules":[{"type":"creation"},{"type":"update"},{"type":"deletion"}]}"#,
        )
        .unwrap();
        assert!(
            ruleset.spec.rules.creation && ruleset.spec.rules.update && ruleset.spec.rules.deletion
        );
        assert!(ruleset.unmodeled_rules.is_empty());
    }
}
