# Workflow engine: config-driven rules, no cosmo assumptions

Status: spike #54 done; the engine core, `[workflow]` config and presets landed in #56 (`crates/core/src/workflow/`, no feature gate); `tools project check|sync` runs on the engine since #57, `tools issues check` on its `[[workflow.audit]]` rules since #59. Findings below. Target milestone: `v0.3.0` (spike + project-sync), `v0.4.0` (issues-check).

## Problem

`crates/core` still hardcodes the cosmo workflow. Findings from the audit (file:line as of `e5d233b`):

| Hardcoded | Where |
|-----------|-------|
| `type:` prefix, "exactly one" | `domain/facts/mod.rs:84`, `survey/issue/mod.rs:114`, `rules/labels/mod.rs:15` |
| `area:` ignoring `area_prefixes` | `domain/facts/mod.rs:92`, `domain/issue/migration.rs:90-91` |
| `epic` label (contradicted by `tools.toml` `deprecated`) | `domain/facts/mod.rs:108`, `parse/items/mod.rs:190` |
| epic > story > task, "task waits for story" | `domain/issue/mod.rs:168`, `domain/links/mod.rs:92`, `domain/target/mod.rs` |
| ~~5-state `Status` enum + aliases~~ done in #57: `StatusName`/`Statuses` value objects, `status_mapping` no longer read | `domain/issue/mod.rs:74-130`, `status_mapping.rs:10` |
| ~~State machine and reasons~~ done in #57: `domain/target` and `domain/plan` deleted | `domain/target/mod.rs`, `domain/plan/mod.rs:32-68` |
| Project field names `Status`/`Priority`/`Effort` (read by name) | `parse/items/mod.rs`, `query/status_field.graphql:4`; the default status is now `[workflow].default` (#57) |
| ~~Ready gate `Effort <= 8`, "split the story"~~ done in #59: `params.effort_limit` and the `builtin:cosmo` gap rules; `Missing` deleted | `domain/facts/mod.rs:~145,~187` |
| ~~Release = `v<N>.<N>.<N>` regardless of `milestone_format`~~ done in #59: the `release()` helpers and `params.milestone_format` | `domain/audit/release/mod.rs:5-41`, `rules/release/mod.rs` |
| ~~Violation text (`v0.1.0`, `type:`, `epic`, "AGENTS.md section 10")~~ done in #59: preset `message`s; `domain/audit/{rules,violation,release}` deleted | `domain/audit/violation/mod.rs:143-221` |
| Legacy label migrations (bug→type:fix, …) always merged | `domain/repo/label.rs:46-66` |
| ~~`CANONICAL_TYPES` for `--default-type`~~ flags removed in #62 | `domain/issue/mod.rs`, `crates/cli/src/issues/cli.rs` |
| ~~`Target::cosmo()` (`jaoppb/cosmo`, project 4)~~ done in #60 | `adapters/github/target/mod.rs:67-71` + behaviour tests |
| Dead `references`/`text` flags, unused `domain/audit/text` | `config/mod.rs:221-228` |
| "Cosmo" wording | `adapters/github/project/mod.rs:1`, `query/item_of_issue.graphql:1` |
| Type set duplicated in issue templates, AGENTS.md, CONTRIBUTING.md, README | `.github/ISSUE_TEMPLATE/*.yml`, docs |
| action.yml: no `config-path`, no project-sync step, `REPO` not an input | `action.yml`, `scripts/install-tools.sh:5` |

## Design

A declared vocabulary, a typed fact schema, and rules written in CEL. Inspired by Kubernetes admission policies (CEL + schema) and Jira workflows (statuses + ordered transitions).

```toml
[workflow]
extends  = "builtin:cosmo"         # or "builtin:tools"; omit for a blank slate
statuses = ["Backlog", "Ready", "In progress", "In review", "Done"]  # an entry may be { name = "In progress", column = "Doing" } (#88)
default  = "Backlog"

[workflow.facts]                   # derived facts, named once
is_epic  = 'issue.labels.exists(l, l == "epic")'
role     = 'is_epic ? "epic" : (issue.parent != null && issue.parent.role == "story" ? "task" : "story")'
has_type = 'issue.labels.filter(l, l.startsWith("type:")).size() == 1'
triaged  = 'has_type && issue.milestone != null && issue.fields.Effort <= 8'

[[workflow.status]]                # first match wins, file order
id = "closed-is-done"
when = 'issue.state == "closed"'
set  = "Done"

[[workflow.status]]
id = "task-waits-for-story"
when = 'role == "task" && issue.parent.next in ["Backlog", "Ready"]'
set  = "Backlog"

[[workflow.status]]                # labels accumulate over every matching rule (#78)
id     = "untyped-defaults-to-chore"
when   = '!has_type'
labels = { add = ["type:chore"] }  # no `set`: never decides the status; names declared in [github.labels]

[[workflow.audit]]                 # same language, same facts
id = "one-type-label"
when = '!has_type'
message = 'exactly one "type:" label is required'
```

## Decisions

- Scope is a fully pluggable workflow: statuses, hierarchy and transitions are data, not enums.
- Rules are a declarative list evaluated **first match wins, in file order**.
- Conditions are **CEL** expressions (the `cel` crate, `cel-interpreter` up to #92). The CEL syntax and the fact schema are part of the config contract and are versioned.
- Fact schema is the API: `issue.*`, `issue.parent.*`, `issue.prs`, `issue.fields.<Project field>`, `repo`, plus helpers like `release()`. Project field names stop being code; they are keys in `issue.fields`.
- `issue.parent.status` is the parent's current workflow status name (not its board column, #88); `issue.parent.next` is the parent's status computed in this run. Both exist. Reading `next` forces dependency-ordered evaluation (parents first).
- Cross-repo parents are fetched on demand, parent chain only (no subtree). A repo the token cannot read is a hard error for that issue.
- Cycle detection runs in the engine before evaluation. An issue in a cycle gets no status change and a violation; therefore `parent.next` is never `null` for an evaluated issue.
- `[github.issues.rules]` toggles and `[github.project.status_mapping]` are **removed** in v0.3.0, replaced by `[workflow]`, with a one-shot config migration command.
- `extends`: local rules run first, builtin rules are appended. Shadow a builtin rule by reusing its `id`. **No removal mechanism**: if a preset does not fit, do not extend it.
- Two presets ship: `builtin:cosmo` (epic/story/task, parent required, membership, Ready gate) and `builtin:tools` (standalone issues, no parent, no membership).
- `--explain <issue>` prints every rule, its evaluated `when`, and which one fired. Non-negotiable; a rule list without it is undebuggable.
- Load-time validation: every expression compiles against the schema, every `set` names a declared status, unknown keys are errors with a TOML location.
- **Vocabulary is data, not code.** The engine never knows the words "type", "area" or "epic". `[workflow.params]` is an opaque TOML table (scalars/lists), merged local-over-preset and exposed to every CEL expression as `params`; Rust never reads specific keys. `builtin:cosmo` ships `params = { type_prefix = "type:", area_prefix = "area:", epic_label = "epic", effort_limit = 8 }` and facts built on them (`has_type = 'issue.labels.filter(l, l.startsWith(params.type_prefix)).size() == 1'`). A repo overrides a param without shadowing a rule.
- **Helpers are generic only** (string/version functions, fixed per schema version): `fold(s)` = lowercase + ascii-fold (deunicode), `release()`. No label-semantic helpers.
- **Schema version.** `[workflow] schema = 1`, optional, default 1. An unknown value is a load error with a TOML location. The prototype implements 1 only.
- **Keep status.** A rule says "no change" with the reserved `set = "@current"`, validated at load next to declared statuses (epic passthrough, no demotion of started cards).
- **Parent outside the Project.** A readable parent that is not a Project card is fetched and the rules apply to it (its `next` is computed). This intentionally diverges from today's "no card, no wait" (`domain/target` `story_has_started`); a test pins it.
- **builtin:cosmo gate is strict**: type, area, milestone, Priority and Effort required, Effort <= `params.effort_limit`. The oracle is `plan_with(strict_rules())`, not the default plan.
- **Missing field.** `issue.fields` holds only fields that are set; presets guard with `has(issue.fields.X)`.
- **Eval error.** A runtime error in a `when` freezes that issue: no change, a violation, the rule marked `error` in the trace. Never aborts the run, never falls through to later rules. A panic of the interpreter is contained the same way (#92).
- **Reason = firing rule `id`.** The oracle compares `(card, destination)` only; old pair-derived reason text is not reproduced.
- **Location.** Module `crates/core/src/workflow/` outside `domain` (domain stays std-only); `cel` (0.15, parser bundled) is a regular dependency; `cel-interpreter` 0.10 and `cel-parser` until #92. The `workflow` cargo feature of the prototype is gone (#56).
- **Config shape (#56).** `Config` holds the raw, serde-typed `[workflow]` block (`WorkflowConfig`, so `Config` keeps Clone/PartialEq; `Eq` was dropped because params may hold floats). `load_from_str`/`load_from_path` compile it and fail with `ConfigError::Workflow`; `Config::workflow()` returns the compiled `Workflow` (`None` without a block). Fields are `toml::Spanned`: undeclared status/default, unknown schema or preset, duplicate id, reserved or cyclic fact, bad param and CEL compile or unknown-name errors report `line N, column M` of the file. Errors inside a builtin preset carry no location. Unknown keys are plain TOML errors with their own location. `status_mapping` is removed by #58 and `[github.issues.rules]` stays until #59.
- **Reference analysis (#56).** Load-time name checks walk the AST of each compiled expression (`Program::expression`, since #92; a second `cel-parser` parse before). Free identifiers are those not bound by an enclosing comprehension (scopes are respected, so a name bound in one macro does not excuse the same spelling elsewhere); operators and parser-expanded macros (`exists`, `all`, `filter`, `map`, `has`) are not function calls. Called functions must be built in or in the fixed helper set.
- **Frozen parent (#56).** A frozen parent (cycle, unreadable, eval error) freezes its whole subtree: the child gets no change and `Violation::ParentFrozen` naming it. Exposing partial facts was rejected: a frozen parent has no derived facts, any rule reading `issue.parent.<fact>` would error at run time anyway, and "no change" is the safe answer.
- **`ParentResolver` contract (#56).** Synchronous, object-safe (`&dyn`). `fetch` returns `Result<Subject, ResolveError>` with `NotFound`, `Forbidden` (token cannot read the repository) or `Failed(String)`. The engine asks once per issue number per run and caches the answer, errors included; only for parent-chain issues the Project lacks. Every error freezes the child (`Violation::ParentUnreadable { parent, error }`). The engine never retries; a transient failure costs that issue one run. Implementations must not panic.
- **`builtin:tools` (#56).** Same five statuses and `type_prefix`/`area_prefix`/`started` params as cosmo. Gate: exactly one type label, an area label, a milestone, all blockers closed. No Priority/Effort, parent, epic or membership; a stray parent link is ignored. Cosmo's closed/started/pull-request rules are otherwise identical. Tested with hand-built scenarios (`tests/behaviour/workflow/tools.rs`).
- **Project sync on the engine (#57).** `tools project check|sync` evaluates `Engine` over the Project snapshot; `domain/target`, `domain/plan` (`Moves`/`Gaps`/`Frozens`), the `Status` enum and `StatusMapping` are deleted. `[github.project.status_mapping]` is no longer read; board columns must equal `[workflow].statuses` exactly (trimmed, case-sensitive); #58 removed the key.
- **Value objects, not strings (#57).** `StatusName` exists only through `Statuses::parse` (the declared names plus the default); `RuleId` comes from the compiled block. A rule's `set` is `Set::Current` or `Set::Status(StatusName)`, checked at load. `Statuses::undeclared()` exists for readers that only need membership (the audit's `GhProject::new`), never for writing.
- **One decision per card (#57).** `Outcome::Move { from, to, rule } | Keep { rule: Option } | Frozen { cause }`, derived from the trace by `Decision::outcome()`. `Keep.rule` is `None` when no rule fired. Diagnostics (the `Explain` trace) are orthogonal. Summary line: `N kept, M moved, K frozen` (`, L relabeled` since #78); a move prints `<issue> A -> B (<rule-id>)`, a frozen card `<issue> frozen: <cause>`. Gaps are not printed (#59).
- **Exit codes (#57).** `check` exits 1 when any card moves **or** is frozen (an unreadable parent or a cycle needs a human); `sync` exits 0 after writing, frozen cards are reported. `check --explain <issue>` (`57` or `repo#57`) prints the `Explain` trace and exits 0. `--format json` is a follow-up.
- **No `[workflow]` block (#57).** `project check|sync` fail with a message naming what to add; there is no implicit preset. The target (owner/repo/project) is validated first.
- **GitHub `ParentResolver` (#57).** `GhProject` implements it: one GraphQL read of the issue in its own repository (`parent_issue.graphql`: labels, milestone, blockers, its own parent). A repository GitHub will not resolve ("Could not resolve to a Repository"), `FORBIDDEN`, "not accessible" and HTTP 403 map to `Forbidden`; an existing repository without that issue is `NotFound`; anything else is `Failed` with `gh`'s words. A parent outside the Project has no fields, no status and no pull requests. The items query now reads the parent's repository, so a cross-repo parent is no longer attributed to the child's repository.
- **`issue.prs` (#57).** The pulls query reads each pull request's number; `Snapshot` holds `Closes { pull, issue }` pairs and `issue.prs` is a list of `{number, repo}`. `closed_by_open_pr` is gone; the presets use `issue.prs.size() > 0`.
- **Parity oracle retired (#57).** The old state machine is deleted, so `tests/behaviour/workflow/parity.rs` pins the destinations it produced (recorded before deletion) as literal tables.
- **Config migration (#58).** `tools config check|migrate` (always built, no cargo feature) rewrites `tools.toml` with `toml_edit`, keeping comments; it is idempotent and has `--dry-run`. `status_mapping` is a hard load error naming the command; aliases that repeat the status name are dropped, any other alias becomes a column alias in `[workflow].statuses` (#88). `[github.issues.rules]` keeps loading with a warning (printed by `issues check`) until #59; `migrate` derives `[workflow]` from it and leaves the table. `extends` is `builtin:tools` when `parent = false` and `membership = false`, else `builtin:cosmo`. `priority`/`effort` toggles that relax the gate become a local `triaged` fact (preset facts merge local-over-preset) keeping only the enabled terms; `builtin:tools` with `effort` on also gets `params.effort_limit = 8`. `milestone_format` (non-default) becomes `params.milestone_format` for #59. `check` exits 1 while a migration is pending.
- **`params.area_prefix` is a list (#58, a #56 contract change).** Both presets ship `area_prefix = ["area:"]` and `has_area` is `issue.labels.exists(l, params.area_prefix.exists(p, fold(l).startsWith(fold(p))))`, so a repo with several prefixes needs no fact shadow. A string value no longer works in a preset-based file; #80's guide must show the list form. Since #92 it is a load error, and `tools config migrate` wraps it.
- **Interpreter `cel` 0.15 (#92).** `cel-interpreter` 0.10 reached a `todo!()` for a comprehension over a value that is not a list or a map, and the panic aborted `tools project check|sync`. `cel` 0.15 returns `UnexpectedType` there. `max` and `min`, built in up to 0.10, are opt-in in 0.15 and registered by the engine; no preset or test expression changed result.
- **Panic containment (#92).** `cel` still has `panic!` sites, so every fact and `when` runs through `workflow::contain` (`catch_unwind`, `AssertUnwindSafe`: an execution only reads the program and the root context, and binds into a child scope). A panic freezes that issue with `Violation::Panic { origin, message }`; the rule trace keeps `RuleResult::Error`, shown `ERROR`. A panic hook installed once stays silent only while the current thread contains, so every other panic still prints.
- **Param shape follows the preset (#92).** A local param the preset also ships keeps the preset value's TOML kind (string, integer, float, boolean, list; integer and float differ) and, for a non-empty preset list of one kind, elements of that kind; an empty list is accepted. A mismatch is `LoadError::ParamType` at the local value's line and column, naming both shapes. Params the preset does not ship are not typed. `tools config check` reports a single value where the preset has a list of its kind as pending and `migrate` wraps it; any other mismatch is the load error (`check` exits 2).

- **Label actions (#78).** A `[[workflow.status]]` rule may carry `labels = { add = [...], remove = [...] }`, and `set` is then optional. A rule needs `set`, `labels` or both (neither is a load error). Status stays **first match among rules with `set`**; label actions **accumulate**: every matching rule's `labels` apply, so a labels-only rule never decides the status and cannot swallow a later rule. Once a `set` rule has fired only rules with `labels` are still evaluated (the trace shows the others `not reached`), so a file without `labels` evaluates as before. The card's labels become `(current + adds) - removes`, compared without regard to case like GitHub; adding a present label or removing an absent one changes nothing, and a card with no difference has no label change. If matching rules add and remove the same label, the card is frozen (`Violation::LabelConflict`, no status move, no label write); one rule naming a label in both lists is a load error. Every label a rule names must be declared in `[github.labels].items` (located load error, also when the file declares none); `Workflow::from_toml` alone cannot check this. Audit rules stay report-only and `issues check` never writes labels; presets ship no label action; milestone, assignee and field writes stay out. `Decision::labels()` is the `LabelChange` (`added`, `removed`, `rules`, resulting `result`); `ProjectState::set_labels` replaces the whole set (REST `PUT repos/<owner>/<repo>/issues/<n>/labels`, the call `issues migrate` already makes), written after the status move and only for a card with a change, never for a frozen one. `project check` prints `<issue> labels +a -b (<rule-ids>)` before the move line, adds `, N relabeled` to the summary only when N > 0 (the line is unchanged for a file without label actions) and exits 1 while a label change is pending; `--explain` prints a `labels:` line and shows each rule's action as `set X, labels +a -b`. The write is a PUT of the final set, so a label added by someone else between the read and the write is overwritten.
- **Status column aliases (#88).** A `statuses` entry is a name or `{ name, column }`. `column` is the Project Status option the status is read from and written to; without it the column is the name. Reading a card matches the option against columns only (an aliased status's own name as a board option is an unknown column, error); writing sends the column. Rules, `set`, `default`, params and `issue.status` always use workflow names. Load-time: a blank column, a column shared by two statuses, or an alias equal to another status's name is a located error; an alias equal to its own name is a no-op. `--explain` prints `In progress (Doing)` for an aliased status and the plain name otherwise. `tools config migrate` maps each renaming `status_mapping` pair (`column = "Status"`) to an alias, editing a declared `statuses` list in place or, when the file declares none, writing the preset's list out first (which freezes it); it refuses, writing nothing, when there is no `[workflow]` block, the status is not declared, or two columns map to one status.
- **Audit rules (#59).** `[[workflow.audit]]` has `id`, `when`, `message` and an optional `each`; local rules run first, preset rules are appended, a local `id` shadows the preset's (status and audit ids are separate namespaces, each unique). Unlike status rules, **every** audit rule runs and each one that fires is a finding. `tools issues check` prints `<ref> <id>: <message>`, sorted by issue, then rule order, then `each` order, with the `N violations` footer; it exits 1 on any finding or frozen issue. `--explain <issue>` (`57` or `repo#57`) prints the facts and every audit rule (`FIRED`/`no`/`ERROR`/`not reached`, the rendered message) and exits 0; the status trace stays in `project check --explain`.
- **Message templates (#59).** `message` is text with `{cel}` holes; `{{` and `}}` are literal braces; a hole may nest braces (a map literal) and quoted strings. Every hole compiles and is name-checked at load, its error located at the message. A hole renders a string as is, an int, float or bool plainly, `null` as `null`, a list joined with `, `.
- **`each` (#59).** A CEL list; the rule is evaluated once per element bound as `it` (in `when` and the message), each match is its own finding. `it` without `each` is an unknown name at load, and `it` is a reserved fact name. A non-list `each` freezes the issue. `--explain` shows one result per element, named by its `ref` (`blocks-earlier-release[#10]`).
- **Audit run model (#59).** One engine pass over every issue of the target repositories, open and closed: structure (labels, milestone, parent, blockers) from the issue, status, fields and pull requests from its card when the Project has one; a blocker the issues do not hold counts as open. Missing parents are fetched with the same `ParentResolver` as project sync (`GhProject`, which needs no Project), so a closed parent in another repository is now caught where the old audit skipped a parent outside the tree. Facts and status rules run as in project sync (`parent.next`), then the audit rules. A frozen issue (cycle, unreadable parent, eval error in a fact, a `when`, an `each` or a hole) has no findings and prints `<ref> frozen: <cause>`, which counts.
- **Gap delivery (#59).** Triage gaps are audit rules: `builtin:cosmo` ships `no-priority` (open cards), `no-effort` and `effort-over-limit` (open non-epic cards). They are plain findings (no severity levels). `builtin:tools` ships none. `project check` still prints no gaps.
- **Preset audit rules (#59).** Both presets ship `not-one-type`, `no-area` (open and closed issues), `no-milestone`, `unreadable-milestone` (format `semver`), `invalid-milestone-format` (a regex format), `blocks-earlier-release` and `blocked-by-cycle` (filed under the cycle's lowest member); `builtin:cosmo` adds `no-parent`, `closed-parent`, `parent-earlier-release`, `not-in-project` and the gaps. The ids are the old `Rule` names, so the old behaviour tests (`tests/behaviour/audit_rules/`) pass unchanged against `builtin:cosmo` as the oracle, except a parent outside the tree, which now freezes instead of being skipped. `params.milestone_format` (`"semver"` default, `"any"`, or a regex) replaces `MilestoneFormat`.
- **`[github.issues.rules]` removed (#59).** A hard load error naming `tools config migrate`, like `status_mapping`. `migrate` derives `[workflow]` as in #58 when the file has none, then writes, for every toggle that was `false`, a local `when = 'false'` shadow of each preset audit rule that toggle switched (`labels`, `milestone`, `parent`/`require_parent`, `release`, `cycle`, `membership`, and `priority`/`effort` for the cosmo gaps) when the preset ships it, and removes the table (and an empty `[github.issues]`). `--no-parent` and `--no-membership` are removed. Without a `[workflow]` block (or without `tools.toml`) `issues check` exits 2 naming what to add, like `project check|sync`.
- **Project settings (#71).** `tools project check|sync` became `tools project cards check|sync`; `tools project settings check|sync` reconciles the declared `[github.project]` (title, linked repositories, fields and options, missing views created; view differences and workflows compared only), see [the onboarding guide](multi-repo-onboarding.md#project-settings). At load, a declared `Status` field's options must include every board column of `[workflow].statuses` (the alias when set), and once fields are declared every `issue.fields.<Name>` the compiled workflow reads (`Workflow::field_reads`: facts, status and audit conditions, `each`, message holes) must be declared, with `Priority` a `single_select` and `Effort` a `number`.

## Changelog: what moves under the strict `builtin:cosmo` gate (v0.3.0)

The release notes live in [CHANGELOG.md](../CHANGELOG.md) (`[Unreleased]`, then `v0.3.0`) and the adopter steps in [the v0.3.0 migration guide](migrations/v0.3.0.md#strict-builtincosmo-gate-57); this spec keeps the design, not the changes.

- Increment 1 = spike doc + engine driving **project-sync only**. issues-check keeps the current rule code until increment 2.

## Non-goals (v0.3.0)

- ~~Audit rules in CEL (`[[workflow.audit]]`) — increment 2.~~ Done in #59.
- ~~Editing or creating Project fields; the engine reads fields, it does not provision them.~~ Lifted in #71: `tools project settings` provisions them; the engine still only reads them.
- Turing-complete or user-extensible functions in CEL; the helper set is fixed per schema version.
- Generating issue templates and docs from `tools.toml` — separate issue, not blocked on the engine.
- Removing or disabling individual preset rules.
- **Gaps** (`needs triage: no Priority`, `split the story`): not in the status rules; the prototype compares destinations only. Resolved in #59: they are `builtin:cosmo` audit rules.

## Open questions

- **`extends` from a file/URL** (`extends = "./workflow.toml"`, `"github:org/repo/path"`) for org-wide policies. Deferred; builtin-only in v0.3.0.
- ~~**Gap delivery.**~~ Resolved in #59: audit rules (see Decisions).
- Resolved in the grill: schema versioning, plan reasons, missing fields (see Decisions).

## Findings (spike #54)

**Verdict.** The design holds. `builtin:cosmo` reproduces the state machine's destination for every card of `items_live.json`, `items_edge.json` (also with every blocker open) and 19 + 6 hand-built transition and hierarchy scenarios, under `plan_with(strict_rules())`. Tests: `crates/core/tests/behaviour/workflow/`.

### Hypothesis 1: `cel-interpreter` 0.10 (confirmed, with gaps)

- Works: `exists`/`all`/`filter` macros, `has()`, ternary, `in`, `startsWith`, `size`, `null` comparison, custom functions (`fold`), child scopes. `default-features = false` is enough (no `regex`, no `chrono`).
- Compile errors are syntax only, with a position: `ERROR: <input>:1:33: Syntax error: missing ')'`. **There is no type checker**: `issue.fields.Effort <= "8"`, a missing key and an unknown identifier are *runtime* errors. The engine therefore validates names at load and treats runtime errors as a frozen issue.
- `Program::references()` lists free variables and functions, but (a) includes macro-bound names (`l`) and (b) lists operators as functions (`_&&_`, `!_`, `@in`). The prototype subtracted bound names by reading the identifier after `.exists(`-style openers. Replaced in #56 by an AST walk over `cel-parser` (see Decisions).
- Speed: 1000 issues, 12 facts and 7 rules each, parent chains included: **84 ms release, ~490 ms debug**. A child scope per issue over one shared root context matters (building `Context::default()` per issue was 2.7x slower in debug).
- Alternative (`rhai`, home-grown) not needed.

### Hypothesis 2: dependency-ordered evaluation (confirmed)

Algorithm, one pass, implemented in `workflow/engine.rs`:
1. Insert every Project card as a `Subject`.
2. For each card, walk its parent chain, fetching missing parents through `ParentResolver` (parent chain only, cached, a fetch error is stored, not raised). A repeat inside the current path records the whole loop as cyclic.
3. Evaluate each card with memoised recursion: the parent node first, then facts in dependency order (facts are sorted at load from `references()`; cycles between facts are a load error), then rules in order, first match wins. `issue.parent` is the parent node's whole `issue` value plus its derived facts and `next`.
4. A node is **frozen** (destination = current status, a `Violation`) when: it is on a cycle, its parent cannot be fetched, a fact or `when` errors, or **its parent is frozen** (new: a frozen parent has no derived facts to expose, and the safe answer is to change nothing). Never falls through to a later rule.
5. The trace (`Explain`) is a by-product of the same pass: every fact, every rule with its `when` source and one of `FIRED`/`no`/`ERROR`/`not reached`.

Sample, `items_live.json` `cosmo#20` (open blocker #76):

```
cosmo#20: Backlog -> Backlog
facts:
  has_area = true
  has_type = true
  triaged = true
  unblocked = false
  waits_for_parent = false
  gate_holds = false
  has_assignee = false
  has_branch = false
  work_started = false
  is_epic = false
rules:
  [no         ] epic-is-untouched: is_epic => @current
  [no         ] closed-is-done: issue.state == "closed" => Done
  [no         ] started-with-pull-request: issue.status in params.started && issue.prs.size() > 0 => In review
  [no         ] started-keeps-going: issue.status in params.started => In progress
  [FIRED      ] gate-closed: !gate_holds => Backlog
  [not reached] pull-request-open: issue.prs.size() > 0 => In review
  [not reached] started: work_started => In progress
  [not reached] gate-holds: true => Ready
```

With an assignee on a card whose gate holds, the same trace reads `has_assignee = true`, `work_started = true`, `[FIRED      ] started: work_started => In progress` and `[not reached] gate-holds`.

### Hypothesis 3: `builtin:cosmo` parity (confirmed, three intentional differences)

The preset is `crates/core/src/workflow/presets/cosmo.toml`: 10 facts, 8 rules, params `type_prefix`, `area_prefix`, `epic_label`, `effort_limit`, `started`, `start_signals` (and the milestone params). Differences from the old code, each pinned by a test:
1. A readable parent outside the Project is fetched and applies (old: no card, no wait).
2. A parent cycle or an unreadable parent freezes the issue (old: stack overflow on a story cycle; no handling for unreadable).
3. The gate is the strict one (Priority and Effort required). The default `RulesConfig` toggles are gone.

Not reproduced, by decision: plan reason text (the firing rule id replaces it) and triage gaps.

### Fact schema v1

Every expression sees `issue`, `params`, `repo`, the derived facts by name, and the helpers `fold(s)`, `release(s)` and `release_after(a, b)`; an audit rule with `each` also sees `it`.

| Name | Type | Notes |
|------|------|-------|
| `issue.number` | int | |
| `issue.ref` | string | the issue as printed: `#10`, or `app#10` with a repository (#59) |
| `issue.in_project` | bool or null | whether it is a Project card; `null` without a Project to ask or for a parent read on its own (#59) |
| `issue.state` | `"open"` / `"closed"` | not-planned counts as closed |
| `issue.status` | string | the card's workflow status name (not its board column, which differs for a status with a `column` alias, #88); the workflow `default` when the issue is not a card |
| `issue.labels` | list of string | raw names |
| `issue.milestone` | string or null | title |
| `issue.fields` | map | only fields that are set; `has(issue.fields.X)` guards |
| `issue.blockers` | list of `{number, ref, state, milestone}` | the blockers the token can read, cross-repo ones included (a readable cross-repo blocker gates Ready by its own state, so a closed one unblocks); `number` is the printed form, `milestone` is `null` for a blocker outside the evaluated set (#59) |
| `issue.blockers_unreadable` | int | how many blockers the token could not read: GitHub answers `null` for a blocker in a repository it cannot see (a private one, a transferred issue). They are not in `issue.blockers`, count as open, and both presets' `unblocked` fact is false while any exists, so the Ready gate fails closed; `cards check|sync` warn `warning: <ref> has N blocker(s) the token cannot read (counted as open)` (#152) |
| `issue.blocking` | list of `{number, ref, state, milestone}` | the issues of the evaluated set this one blocks, in issue order (#59) |
| `issue.blocker_cycle` | list of string | the refs of the open blocked-by cycle the issue is on, lowest first; `[]` when none. A closed issue or one outside the set ends a chain (#59) |
| `issue.prs` | list of `{number, repo}` | the open pull requests that close the issue; `closed_by_open_pr` is gone (#57) |
| `issue.assignees` | list of string | the logins of the assigned users (bots assigned as actors are not counted); `[]` when the data was not read (#238) |
| `issue.linked_branches` | list of string | the branches linked through GitHub's development links (`gh issue develop`, "Create a branch"); a link whose branch was deleted is dropped; `[]` when not read (#238) |
| `issue.parent` | null or the parent's `issue` map | plus `next` and the parent's derived facts; recursive up the chain |
| `params.*` | scalar or list | opaque |
| `repo` | object | `repo.name` (the repository name) and `repo.branches` (every branch name of the issue's own repository, without `refs/heads/`; `[]` for a repository the run does not read and for `tools issues check` without a Project). A bare `repo` stays a shorthand for `repo.name`, so `repo == "app"` keeps working: the loader splices `.name` after each bare `repo` (not an operand of a selection, not a comprehension variable) while `--explain` prints the expression as written (#238) |
| `fold(s)` | function | lowercase + ascii-fold |
| `release(s)` | function | `[major, minor, patch]` of a title such as `v0.1.0` (`v1` is `[1, 0, 0]`), `null` otherwise (#59) |
| `release_after(a, b)` | function | both are releases and `a` is later (#59) |
| `s.matches(re)` | function | cel's regex match, enabled for `milestone_format` patterns (#59) |
| `it` | any | the element of an audit rule's `each`, only there (#59) |

`issue.next` exists only on a parent (the child's own `next` is the result being computed). Facts compile against these roots plus each other.

### Open questions, resolved or re-stated

- Resolved: schema versioning (`schema = 1`), plan reasons (rule id), missing fields (absent key).
- Resolved in #57: `issue.prs` is a list (PR numbers travel through `Snapshot` as `Closes`).
- Resolved in #238: `repo` is an object (`name`, `branches`), a bare `repo` is `repo.name`; still open: gaps; `extends` from file/URL.
- Resolved in #56: a frozen parent freezes its whole subtree (see Decisions).

## Risks

- **Dependency-ordered evaluation across repos** is the hardest part: on-demand fetch, ordering, cycle exclusion, and the explain trace all interact. Prototype this first in the spike, against the existing `items_live.json` fixtures.
- **CEL in Rust**: `cel-interpreter` is less mature than cel-go. Verify macro support (`exists`, `filter`, `in`), error locations and performance on ~1k issues before committing.
- **Breaking v0.3.0** for every adopter of `[github.issues.rules]`. Mitigated by the migration command; still needs a loud changelog.
- **Preset drift.** `builtin:cosmo` must reproduce today's behaviour exactly; the existing behaviour tests are the oracle and must pass against the preset before the old code is deleted.

- **Strict preset is a behaviour change** for adopters running with `priority`/`effort` toggles off (the default today); the migration command and changelog must say so.
- **Existing code recurses without a cycle guard** (`target_with` -> `story_has_started`); a story cycle overflows the stack today. The engine's cycle exclusion fixes it, but the old path stays until deleted.

## Issue map

Spike / engine (`area:core`, `v0.3.0` unless noted):
1. ~~#54~~ spike, done: this document and the prototype (#55).
2. #56 feat: `[workflow]` config in `tools.toml`, `[workflow.params]`, both presets, location-bearing load errors, AST-based reference analysis, feature gate removed, `ParentResolver` contract. Done by this issue.
3. ~~#57~~ feat, done: project-sync driven by the engine: a `ParentResolver` backed by the GitHub adapter (cross-repo, parent chain only; every `ResolveError` freezes the child), `--explain <issue>` printing `Explain`, `Violation` reporting, Project statuses as strings instead of the `Status` enum. Decide what moves with the new strict gate (changelog).
4. ~~#58~~ feat, done: config migration for `[github.issues.rules]` and `status_mapping`; map `priority`/`effort` toggles to the strict gate and `area_prefixes` to `params.area_prefix` (the toggles-off case needs a documented override or a rule shadow). Removes the old keys.
5. ~~#59~~ feat (`v0.4.0`), done: issues-check driven by `[[workflow.audit]]`; triage gaps are cosmo audit rules; `domain/audit/{rules,violation,release}`, `Survey`, `RulesConfig` and `MilestoneFormat` deleted (`Status` enum and `domain/plan` went in #57).

Independent of the engine:
6. #60 chore: remove `Target::cosmo()`, "Cosmo" wording, dead `references`/`text` flags and `domain/audit/text`.
7. #61 refactor: label `default_migrations` becomes config only.
8. #62 refactor: `--default-type`/`--default-area` removed from `issues migrate` (the workflow rules cannot add labels); `CANONICAL_TYPES` gone.
9. #63 feat: action.yml `config-path` input, project-sync step, `REPO` input.
10. #64 chore: single source of truth for issue templates and docs label/milestone lists against `tools.toml`.
11. ~~#65~~ fix, done: story cycle overflows the stack in `domain/target` (the path was deleted by #57; the engine freezes cycles).

### The `started` rule (#238)

`builtin:cosmo` and `builtin:tools` move an open card to In progress when work starts, by the rule `started` (`work_started => In progress`), placed after `pull-request-open` and before `gate-holds`: the Ready gate is not bypassed (a blocked or untriaged card with an assignee stays in Backlog) and a card with an open pull request goes to In review. The facts:

- `has_assignee`: `issue.assignees.size() > 0`.
- `has_branch`: a development link (any name), or a branch of the issue's repository named exactly `<type>/<issue>`, `<type>` being the issue's own type label without `params.type_prefix` (`type:feat` on #238 matches `feat/238`, not `fix/238`, `feat/2380` or `feat/238-v0.3`).
- `work_started`: each signal of `params.start_signals` (`["assignee", "branch"]` by default) that holds. `start_signals = ["branch"]` ignores assignees and `start_signals = []` switches the rule off.

Nothing moves a card back: removing the assignee or deleting the branch leaves it In progress (`started-keeps-going`). The GitHub adapter reads `assignees(first: 10)` and `linkedBranches(first: 10)` in the three issue queries, and `repo.branches` with one paginated `refs` query per target repository.
