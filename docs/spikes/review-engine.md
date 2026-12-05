# Spike #150: a deterministic engine for plan-review and diff-review

Status: findings of spike #150. Prototypes were throwaway scripts (not committed); the numbers below come from replaying this repository's history (147 non-merge commits and 60 merged PRs on `main` at `16131a2`) and the #150 issue body.

## Question

Can the line-count, glob and prose heuristics in `/plan-review` and `/diff-review` be replaced by a deterministic `tools review` command backed by a schema for plan snapshots, diff classification, lens triggers and a round ledger?

**Verdict: yes for all three pillars, in phases.** The classifier and the ledger are cheap and safe to build first. Plan diffing works but only with a real Markdown parser; a regex extractor caused false invalidations in its first run.

## Today's heuristics (what the skills do)

| Decision | Heuristic today |
|----------|-----------------|
| Trivial diff | `< 50` changed lines and no hard trigger |
| Re-run baseline in round N+1 | delta `>= 30` lines, or new file/function/module |
| Trivial plan | `< 80` lines, single ticket |
| Re-run `plan-quality` | delta `>= 20` lines, or scope/acceptance/non-goal sections edited |
| Lens activation and invalidation | prose triggers plus globs judged by the orchestrator, conservative re-run when unsure |
| Reviewer output | `<sev> \| <file>:<line> \| <issue> \| <fix>` plus `verdict:` |
| Round state | ad-hoc `/tmp` files (`prev_round_sha`, `active_lenses`, `findings_ledger`) |

## Pillar 1: plan/spec snapshot and semantic diff

### Schema

A snapshot is JSON (`review-plan/v1`), extracted from Markdown, one entry per issue:

```json
{
  "schema": "review-plan/v1",
  "issues": [{
    "id": "150",
    "scope": "<normalised prose of the description>",
    "non_goals": ["..."],
    "acceptance_criteria": ["..."],
    "grill_decisions": ["..."],
    "dependencies": ["149"],
    "touched_files": ["docs/spikes/review-engine.md"]
  }]
}
```

Each list is compared as a set of normalised strings (lowercase, emphasis and backticks removed, whitespace collapsed, bullet and checkbox markers dropped). `scope` is compared as one normalised token stream. A semantic diff reports, per issue, which of `scope`, `non_goals`, `acceptance_criteria`, `grill_decisions`, `dependencies`, `touched_files` changed, plus DAG edge additions, removals and cycles across issues.

Source format: keep Markdown as the authoring format (issue bodies already use `### Description`, `### Dependencies`, `### Definition of Done`; confirmed grill decisions live under a fixed heading). Do **not** ask authors to write JSON/TOML; the extractor produces it. A `tools review plan snapshot` command writes the JSON.

### Evidence

Prototype over the #150 body (124 changed lines when hard-wrapped, bullets switched to `*`, emphasis removed, checkboxes re-marked):

- First regex extractor: **false invalidations** on `scope`, `non_goals` and `acceptance_criteria` (checkbox markers and wrapped paragraphs differed). This is exactly the failure the hypothesis forbids.
- After normalising list markers/checkbox state and joining wrapped paragraphs: **zero changes reported** for the prose-only edit, while three semantic edits (reworded non-goal, extended DoD item, new `docs/x.md` path) were each reported under the right field.
- The fix needed was a parser concern, not a schema one. Production code should walk a `pulldown-cmark` AST (headings, list items, task-list markers, inline code) rather than lines.

**Hypothesis 1: confirmed**, conditional on an AST extractor and a fixed set of heading names. Caveat: `touched_files` is only as good as authors writing paths in backticks; expected files should be an explicit section when the plan is the coordinator's DAG.

## Pillar 2: diff classifier and lens engine

### Signals

All computed from `git diff --numstat` and `git diff -U0` over `<base>..<head>`:

- files added, removed, renamed, modified (`--name-status`);
- per-file kind from globs: code, docs, config, manifest/lockfile, workflow, tests;
- structural line signals: added/removed `pub` item or `fn` signature in `.rs`, Markdown heading lines, top-level TOML/YAML keys and `[table]` headers.

Language-aware parsing beyond line patterns (tree-sitter) is not required for the questions the skills ask; it can be added per language later behind the same signal names.

### Rules

Declarative rules in the same CEL dialect as the workflow engine (`crates/core/src/workflow/expr.rs`, the `cel` crate already in the workspace), in `tools.toml`, with built-in defaults per lens:

```toml
[review.lenses.security]
hard = true
when = 'diff.files.exists(f, f.kind == "manifest") || diff.signals.pub_signature > 0'
invalidated_by = 'delta.files.exists(f, f.kind in ["manifest", "workflow"])'
```

Output (`review-diff/v1`): `baselines`, `active_lenses`, `trivial` (bool plus the reason), and for round N+1 `invalidated_lenses`, `newly_activated_lenses`, `baseline_rerun`. Every decision carries the rule that fired, so a reviewer can audit why a lens ran (consistent with `tools project explain`).

Rule inputs are facts only; there is no free-text judgement, so the "conservative re-run when uncertain" fallback becomes an explicit rule (`unknown file kind => re-run`).

### Evidence

Replay on 147 commits of this repository:

| Question | Result |
|----------|--------|
| Commits with delta `< 30` lines | 43 |
| ...of which change a public signature or a config key | 7 (e.g. `8e0b777`: 12 lines adding public `len`/`is_empty`; `8e27161`: 25 lines, 4 `pub` and 8 `fn` signature lines). The line rule would skip the baseline here; a signature signal does not. |
| Commits with delta `>= 30` lines | 104 |
| ...with no signature, heading or config-key signal | 12 (e.g. `4e8b9fc`, `51ccaeb`: test/script/workflow-heavy). The line rule re-runs `code-quality`; whether that is wasteful depends on the test/script kind, which the rule table must express (kind `test` alone does not invalidate the baseline, kind `script` does). |

At merged-PR level only 8 of 60 PRs are under 50 lines, so the trivial path matters mostly for fix rounds, not first rounds. On the 60 PRs: 50 get `code-quality` alone, 6 get both baselines, 3 are docs-only, 1 has no baseline (empty merge). Counts per lens trigger: api-docs 41, api-contract 36, testing 34, devops 24, security 22, data 8; the prototype's glob set was crude (e.g. every `Cargo.toml` hits `security`), which is the argument for per-repo rules rather than skill-embedded globs.

**Hypothesis 2: partially confirmed.** Numeric thresholds can be removed and the 7 mis-skips above are fixed by signature/key signals. Caveat: the prototype did not measure against ground-truth reviewer outcomes (no stored reviewer verdicts exist), so "no worse than today" is argued from the cases, not measured. Neighbouring effort: validating on real review rounds is the first task of the implementation.

## Pillar 3: findings, round ledger, state machine

### Schemas

Reviewer output stays the one-line pipe format (cheap for sub-agents), parsed by the CLI into `review-finding/v1`:

```json
{"id": "f-3a91c2e0", "lens": "security", "severity": "material",
 "location": {"file": "crates/core/src/a.rs", "line": 42},
 "issue": "...", "fix": "...", "disposition": "open", "reason": null, "round": 1}
```

Ledger (`review-ledger/v1`, JSON in `/tmp`/scratch, never committed): `base`, `prev_round_sha` or `prev_snapshot`, `active_lenses`, `rounds[]`, `findings[]`.

### State machine

- Finding dispositions: `open -> fixed | rejected | deferred`; `rejected` and `deferred` require a non-empty `reason`; `nitpick` may be rejected, `blocker`/`material` may not be deferred.
- Round verdict is computed, not reported: approve iff no active lens has an `open` `blocker`/`material`. A reviewer's own `verdict:` line must agree with its findings or the line is invalid.
- Per-lens delta brief: the CLI emits only that lens's open findings plus one-line summaries of its settled ones; cross-lens leakage is impossible by construction.
- Location shifting: line numbers are re-mapped across hunks of the delta (`shift`); finding IDs exclude the line.
- Max rounds (5) and conflict escalation are ledger facts the CLI can flag.

### Evidence

Validator prototype covered: valid findings parse; each of five malformed outputs (missing fields, missing verdict, `approve` with a `material`, `reject` with only a `nitpick`, bare `verdict: reject`) is reported with a specific error instead of being dropped silently; `rejected` without a reason raises; the approval bar flips only when the open blocker is fixed; a finding keeps its ID when 10 lines are inserted above it and its line maps 42 -> 52.

Known limit: the fingerprint is `file + normalised issue text`. If a reviewer rewords the same issue in round N+1 it gets a new ID. Mitigation: the delta brief lists prior IDs and reviewers reference them (`fixed-check: f-3a91c2e0`); treat unreferenced re-wordings as new findings, which is the safe direction.

**Hypothesis 3: confirmed for malformed verdicts, silent drops, and leakage** (all deterministic). The token-overhead claim was not measured; it follows from the orchestrator no longer carrying the ledger prose, and should be measured in the skill-integration issue.

## CLI surface

New `review` feature in `crates/cli` and a `review` module in `tools-core` (own feature `review`, no dependency on `issues`, `repo`, `project`; `just check-features` must keep compiling it alone and without it). Offline, no GitHub calls.

```text
tools review plan snapshot <file|issue-body> [-o snap.json]
tools review plan diff <old.json> <new.json> [--json]
tools review diff classify <base>..<head> [--prev <sha>] [--ledger ledger.json] [--json]
tools review ledger init|add|dispose|brief|verdict --ledger <path> ...
tools review findings parse --lens <lens> < reviewer-output
```

Exit codes follow `exit.rs`: `0` ok/approve, `1` reject or violations, `2` bad input or schema error. Output is `--json` for skills, text for humans.

## Skill integration points

- `/diff-review` section 2 and 6: replace trivial/re-run thresholds and "check each lens's globs" with `tools review diff classify`; replace the `/tmp` ledger prose with `tools review ledger`.
- `/plan-review` section 6: replace `diff -u` with `tools review plan diff` and the 20/80-line rules with its output.
- Reviewer contract: unchanged for sub-agents (pipe lines); the orchestrator pipes output through `findings parse`.
- `/implement`, `/multi-implement`, `/multi-review`: consume the verdict and DAG overlap output; `plan diff` replaces the prose file-overlap `comm -12`.
- Fallback: when `tools` is not installed the skills keep today's heuristics, so the CLI is an accelerator, not a hard dependency.

Skill prompt edits are out of this repository; this section is the contract for them.

## Risks

- Extraction fidelity: plans are free-form Markdown; mitigation is fixed headings and a parser error that names the missing section instead of guessing.
- Rule sprawl: every lens carries `when` and `invalidated_by`; ship built-in defaults and keep `tools.toml` overrides optional.
- Evaluation gap: no recorded reviewer outcomes exist to measure regressions; start in shadow mode (skills run both, log disagreement).
- Scope: this adds a command family unrelated to GitHub project sync; worth confirming it belongs in `tools` rather than a sibling binary before building.

## Out of scope

Rewriting the skill prompts; language-server or tree-sitter analysis of external dependencies.

## Follow-up issues

1. `feat: plan snapshot schema and semantic diff for review (tools review plan)`
2. `feat: diff classifier and declarative lens rules for review (tools review diff)`
3. `feat: findings parser and round ledger state machine (tools review ledger)`
4. `docs: integrate tools review into the diff-review and plan-review skills`

Order: 3 and 1 independent; 2 independent; 4 blocked by 1-3 (and shadow-mode measurement).
