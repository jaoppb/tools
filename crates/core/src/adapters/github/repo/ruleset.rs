//! The REST bodies that create and update a repository ruleset.
//!
//! An update PUTs the whole ruleset, so it starts from GitHub's current JSON: rule types
//! `tools.toml` does not model are copied as they are, a modeled rule the config does not declare
//! is dropped, and a declared rule keeps the parameters the config leaves out.

use serde_json::{Map, Value, json};

use crate::domain::repo::{BypassActor, RepoRulesetSpec, RulesetRules, StatusCheck};

/// The rule types `tools.toml` models; every other type on GitHub is kept untouched.
const MODELED: [&str; 8] = [
    "creation",
    "update",
    "deletion",
    "non_fast_forward",
    "required_linear_history",
    "required_signatures",
    "pull_request",
    "required_status_checks",
];

/// The body of `POST /repos/{owner}/{repo}/rulesets`.
pub fn create_payload(spec: &RepoRulesetSpec) -> Value {
    let mut body = envelope(spec, None);
    let rules: Vec<Value> = declared_rules(&spec.rules)
        .into_iter()
        .map(|(kind, params)| rule(kind, params.map(|params| with_defaults(kind, params))))
        .collect();
    body.insert("rules".into(), Value::Array(rules));
    Value::Object(body)
}

/// The body of `PUT /repos/{owner}/{repo}/rulesets/{id}`, merged onto `live` (GitHub's answer to
/// `GET` on the same ruleset).
pub fn update_payload(live: &Value, spec: &RepoRulesetSpec) -> Value {
    let mut body = envelope(spec, live.get("conditions"));
    let declared = declared_rules(&spec.rules);
    let mut rules = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for existing in live
        .get("rules")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let kind = existing.get("type").and_then(Value::as_str).unwrap_or("");
        if !MODELED.contains(&kind) {
            rules.push(existing.clone());
            continue;
        }
        let Some((kind, params)) = declared.iter().find(|(declared, _)| *declared == kind) else {
            continue; // a modeled rule the config does not declare is removed
        };
        seen.push(kind);
        let merged = params.as_ref().map(|params| {
            let mut base = existing
                .get("parameters")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            base.extend(params.clone());
            base
        });
        rules.push(rule(kind, merged));
    }
    for (kind, params) in declared {
        if !seen.contains(&kind) {
            rules.push(rule(kind, params.map(|params| with_defaults(kind, params))));
        }
    }
    body.insert("rules".into(), Value::Array(rules));
    Value::Object(body)
}

/// Name, target, enforcement, conditions and bypass actors; `conditions` keeps any key besides
/// `ref_name` that GitHub already has.
fn envelope(spec: &RepoRulesetSpec, live_conditions: Option<&Value>) -> Map<String, Value> {
    let mut conditions = live_conditions
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    conditions.insert(
        "ref_name".into(),
        json!({ "include": spec.include, "exclude": spec.exclude }),
    );
    let mut body = Map::new();
    body.insert("name".into(), spec.name.clone().into());
    body.insert("target".into(), spec.target.to_string().into());
    body.insert("enforcement".into(), spec.enforcement.to_string().into());
    body.insert("conditions".into(), Value::Object(conditions));
    body.insert(
        "bypass_actors".into(),
        spec.bypass_actors.iter().map(actor).collect(),
    );
    body
}

fn actor(actor: &BypassActor) -> Value {
    json!({
        "actor_id": actor.actor_id,
        "actor_type": actor.actor_type,
        "bypass_mode": actor.bypass_mode,
    })
}

fn check(check: &StatusCheck) -> Value {
    let mut entry = Map::new();
    entry.insert("context".into(), check.context.clone().into());
    if let Some(id) = check.integration_id {
        entry.insert("integration_id".into(), id.into());
    }
    Value::Object(entry)
}

fn rule(kind: &str, parameters: Option<Map<String, Value>>) -> Value {
    let mut entry = Map::new();
    entry.insert("type".into(), kind.into());
    if let Some(parameters) = parameters {
        entry.insert("parameters".into(), Value::Object(parameters));
    }
    Value::Object(entry)
}

/// The parameters GitHub requires when a rule is created, under the declared ones.
fn with_defaults(kind: &str, declared: Map<String, Value>) -> Map<String, Value> {
    let defaults = match kind {
        "pull_request" => json!({
            "required_approving_review_count": 0,
            "dismiss_stale_reviews_on_push": false,
            "require_code_owner_review": false,
            "require_last_push_approval": false,
            "required_review_thread_resolution": false,
        }),
        "required_status_checks" => json!({
            "strict_required_status_checks_policy": false,
            "required_status_checks": [],
        }),
        _ => json!({}),
    };
    let mut parameters = defaults.as_object().cloned().unwrap_or_default();
    parameters.extend(declared);
    parameters
}

/// Each declared rule with the parameters the config declares (`None` for rules without any).
fn declared_rules(rules: &RulesetRules) -> Vec<(&'static str, Option<Map<String, Value>>)> {
    let mut declared = Vec::new();
    for (kind, on) in [
        ("creation", rules.creation),
        ("update", rules.update),
        ("deletion", rules.deletion),
        ("non_fast_forward", rules.non_fast_forward),
        ("required_linear_history", rules.required_linear_history),
        ("required_signatures", rules.required_signatures),
    ] {
        if on {
            declared.push((kind, None));
        }
    }
    if let Some(pull_request) = &rules.pull_request {
        let mut params = Map::new();
        if let Some(methods) = &pull_request.allowed_merge_methods {
            params.insert(
                "allowed_merge_methods".into(),
                methods.iter().map(|method| method.to_string()).collect(),
            );
        }
        if let Some(count) = pull_request.required_approving_review_count {
            params.insert("required_approving_review_count".into(), count.into());
        }
        for (key, value) in [
            (
                "dismiss_stale_reviews_on_push",
                pull_request.dismiss_stale_reviews_on_push,
            ),
            (
                "require_code_owner_review",
                pull_request.require_code_owner_review,
            ),
            (
                "require_last_push_approval",
                pull_request.require_last_push_approval,
            ),
            (
                "required_review_thread_resolution",
                pull_request.required_review_thread_resolution,
            ),
        ] {
            if let Some(value) = value {
                params.insert(key.into(), value.into());
            }
        }
        declared.push(("pull_request", Some(params)));
    }
    if let Some(status) = &rules.required_status_checks {
        let mut params = Map::new();
        if let Some(strict) = status.strict {
            params.insert("strict_required_status_checks_policy".into(), strict.into());
        }
        if let Some(checks) = &status.checks {
            params.insert(
                "required_status_checks".into(),
                checks.iter().map(check).collect(),
            );
        }
        declared.push(("required_status_checks", Some(params)));
    }
    declared
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::github::parse::repo::RULESET_FIXTURE;
    use crate::domain::repo::{
        Enforcement, MergeMethod, PullRequestRule, RulesetTarget, StatusChecksRule,
    };

    fn declared() -> RepoRulesetSpec {
        RepoRulesetSpec {
            name: "main".into(),
            target: RulesetTarget::Branch,
            enforcement: Enforcement::Active,
            include: vec!["~DEFAULT_BRANCH".into()],
            exclude: Vec::new(),
            bypass_actors: Vec::new(),
            rules: RulesetRules {
                deletion: true,
                required_signatures: true,
                pull_request: Some(PullRequestRule {
                    allowed_merge_methods: Some(vec![MergeMethod::Merge]),
                    required_approving_review_count: Some(1),
                    ..PullRequestRule::default()
                }),
                ..RulesetRules::default()
            },
        }
    }

    fn rule_of<'a>(body: &'a Value, kind: &str) -> Option<&'a Value> {
        body["rules"]
            .as_array()
            .unwrap()
            .iter()
            .find(|rule| rule["type"] == kind)
    }

    #[test]
    fn update_keeps_unmodeled_rules_and_parameters_and_drops_undeclared_modeled_rules() {
        let live: Value = serde_json::from_str(RULESET_FIXTURE).unwrap();
        let body = update_payload(&live, &declared());

        // Unmodeled rule type: copied as is.
        assert_eq!(
            rule_of(&body, "code_scanning").unwrap(),
            &json!({"type": "code_scanning", "parameters": {"code_scanning_tools": []}})
        );
        // Declared rule: declared parameters win, the others keep their live values.
        let pull_request = &rule_of(&body, "pull_request").unwrap()["parameters"];
        assert_eq!(pull_request["required_approving_review_count"], 1);
        assert_eq!(pull_request["dismiss_stale_reviews_on_push"], true);
        assert_eq!(
            pull_request["require_extra_approval_for_unattributed_changes"],
            true
        );
        assert_eq!(pull_request["required_reviewers"], json!([]));
        // Modeled but undeclared: removed. Declared but missing: added.
        assert!(rule_of(&body, "non_fast_forward").is_none());
        assert!(rule_of(&body, "required_status_checks").is_none());
        assert_eq!(
            rule_of(&body, "required_signatures").unwrap(),
            &json!({"type": "required_signatures"})
        );
        assert_eq!(
            body["conditions"],
            json!({"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []}})
        );
        assert_eq!(body["bypass_actors"], json!([]));
        assert_eq!(body["enforcement"], "active");
        assert!(body.get("id").is_none());
    }

    #[test]
    fn update_merges_status_checks_keeping_unmodeled_parameters() {
        let live: Value = serde_json::from_str(RULESET_FIXTURE).unwrap();
        let mut spec = declared();
        spec.rules.required_status_checks = Some(StatusChecksRule {
            strict: None,
            checks: Some(vec![
                StatusCheck::actions("Flake Check"),
                StatusCheck {
                    context: "Any".into(),
                    integration_id: None,
                },
            ]),
        });
        let body = update_payload(&live, &spec);
        let params = &rule_of(&body, "required_status_checks").unwrap()["parameters"];
        assert_eq!(params["strict_required_status_checks_policy"], true);
        assert_eq!(params["do_not_enforce_on_create"], false);
        assert_eq!(
            params["required_status_checks"],
            json!([{"context": "Flake Check", "integration_id": 15368}, {"context": "Any"}])
        );
    }

    #[test]
    fn create_fills_the_parameters_github_requires() {
        let mut spec = declared();
        spec.bypass_actors = vec![BypassActor {
            actor_type: "DeployKey".into(),
            actor_id: None,
            bypass_mode: "always".into(),
        }];
        spec.rules.required_status_checks = Some(StatusChecksRule::default());
        let body = create_payload(&spec);
        assert_eq!(
            rule_of(&body, "pull_request").unwrap()["parameters"],
            json!({
                "allowed_merge_methods": ["merge"],
                "required_approving_review_count": 1,
                "dismiss_stale_reviews_on_push": false,
                "require_code_owner_review": false,
                "require_last_push_approval": false,
                "required_review_thread_resolution": false,
            })
        );
        assert_eq!(
            rule_of(&body, "required_status_checks").unwrap()["parameters"],
            json!({"strict_required_status_checks_policy": false, "required_status_checks": []})
        );
        assert_eq!(
            rule_of(&body, "deletion").unwrap(),
            &json!({"type": "deletion"})
        );
        assert_eq!(
            body["bypass_actors"],
            json!([{"actor_id": null, "actor_type": "DeployKey", "bypass_mode": "always"}])
        );
        assert_eq!(body["target"], "branch");
    }

    #[test]
    fn a_tag_ruleset_payload_carries_the_tag_target_and_creation_and_update() {
        let spec = RepoRulesetSpec {
            name: "tags".into(),
            target: RulesetTarget::Tag,
            enforcement: Enforcement::Active,
            include: vec!["refs/tags/v*".into()],
            exclude: Vec::new(),
            bypass_actors: Vec::new(),
            rules: RulesetRules {
                creation: true,
                update: true,
                ..RulesetRules::default()
            },
        };
        let body = create_payload(&spec);
        assert_eq!(body["target"], "tag");
        assert_eq!(
            body["conditions"]["ref_name"]["include"],
            json!(["refs/tags/v*"])
        );
        assert_eq!(
            rule_of(&body, "creation").unwrap(),
            &json!({"type": "creation"})
        );
        assert_eq!(
            rule_of(&body, "update").unwrap(),
            &json!({"type": "update"})
        );

        // An update drops a live creation rule the config no longer declares.
        let live = json!({"conditions": {}, "rules": [{"type": "creation"}, {"type": "update"}, {"type": "code_scanning"}]});
        let mut spec = spec;
        spec.rules.creation = false;
        let body = update_payload(&live, &spec);
        assert!(rule_of(&body, "creation").is_none());
        assert!(rule_of(&body, "update").is_some() && rule_of(&body, "code_scanning").is_some());
    }
}
