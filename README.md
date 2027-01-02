# Tools

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://www.apache.org/licenses/LICENSE-2.0)
[![Rust: 2024 Edition](https://img.shields.io/badge/Rust-2024_Edition-orange.svg)](Cargo.toml)

A monorepo for developer tools, declarative repository management utilities, and GitHub workflow automation.

---

## Table of Contents

- [Overview & Purpose](#overview--purpose)
- [Monorepo Architecture & Crates](#monorepo-architecture--crates)
  - [Architecture Diagram](#architecture-diagram)
  - [Crates Overview](#crates-overview)
    - [crates/core (tools-core)](#cratescore-tools-core)
    - [crates/cli (tools)](#cratescli-tools)
- [Declarative Configuration (tools.toml)](#declarative-configuration-toolstoml)
  - [Repository Settings](#repository-settings)
  - [Labels Schema](#labels-schema)
  - [Milestones Definition](#milestones-definition)
  - [Workflow (`[workflow]`)](#workflow-workflow)
  - [Actions (`[actions]`)](#actions-actions)
  - [Release (`[release]`)](#release-release)
  - [Architecture (`[architecture]`)](#architecture-architecture)
- [Developer Quickstart & Tooling](#developer-quickstart--tooling)
  - [Prerequisites](#prerequisites)
  - [Local Environment Setup](#local-environment-setup)
  - [Development Recipes](#development-recipes)
- [Packaging, Installation & GitHub Action](#packaging-installation--github-action)
  - [Composite GitHub Action](#composite-github-action)
  - [Binary Releases & Installation Script](#binary-releases--installation-script)
  - [Nix Flake Packages](#nix-flake-packages)
- [Contributing & Guidelines](#contributing--guidelines)

---

## Overview & Purpose

The `tools` monorepo provides a unified, reliable suite of Rust CLIs and core domain libraries designed to automate and enforce engineering standards across GitHub repositories and organizations.

Key capabilities include:
- **Declarative Repository Synchronization:** Reconcile repository settings (merge options, branch deletion), label taxonomies, and milestone definitions against a single source of truth (`tools.toml`).
- **Issue Workflow Auditing:** Enforce structural integrity on open issues, including strict label taxonomies (`type:*` and `area:*`), mandatory milestone assignments, cyclic dependency detection, and automated migration from legacy labels.
- **GitHub Projects V2 Synchronization:** Map and synchronize project board statuses, dependency blockers, and native sub-issue hierarchies.
- **AI-Development Tooling:** A design linter that keeps a project's design tokens, `DESIGN.md`, `PRODUCT.md` and surfaces consistent and gives an agent design feedback on web (ESLint and Stylelint) and iced (Dylint) code, all configured in `tools.toml` `[design]`. See the [design linter guide](docs/design-linter.md).

Upgrading between releases? See the [migration guides](docs/migrations/) (`docs/migrations/<version>.md`, one per release, newest: [v0.8.0 → v0.8.1](docs/migrations/v0.8.1.md)).

---

## Monorepo Architecture & Crates

### Architecture Diagram

The monorepo follows a modular hexagonal/ports-and-adapters architecture where domain logic and external integrations reside in `tools-core`, consumed by focused command-line tools:

```mermaid
flowchart TD
    Config["tools.toml\n(Declarative Config)"] --> Core["crates/core\n(tools-core)"]

    subgraph CoreComponents ["tools-core"]
        ConfigLoader["Config Parser & Loader"]
        DomainModels["Domain Models & Rules"]
        GitHubAdapters["GitHub REST & GraphQL Adapters"]
    end

    Core --> CoreComponents

    Tools["crates/cli\n(tools CLI: issues, repo, project, design)"] --> Core

    Tools --> GitHubAPI["GitHub API\n(REST & GraphQL)"]
```

### Crates Overview

#### [crates/core](crates/core) (`tools-core`)
Shared foundation library providing domain models, adapters, and configuration parsing.
- **`domain`:** Pure business logic and models representing repository settings, label sets, milestones, issue hierarchies, and validation rules.
- **`config`:** Strongly typed deserialization, defaults, and validation for `tools.toml`.
- **`adapters::github`:** High-performance GitHub REST and GraphQL API clients wrapping `gh` CLI commands and native queries.
- **`application`:** Orchestration logic for auditing, plan generation, and synchronization execution.

#### [crates/cli](crates/cli) (`tools`)
One binary, `tools <group> <verb>`. Read-only verbs are always `check`; verbs that write are `sync` or `migrate`. `--config`, `--owner` (alias `--org`) and `--repo` are global flags accepted on every verb.

Each group is a cargo feature (`issues`, `repo`, `project`, `changelog`, `actions`, `release`, `design`, `architecture`, `review`, `agents`), all on by default, so a build can carry only what it needs:

```bash
cargo build -p tools --no-default-features --features repo
```

Exit codes: `0` clean (or `--help`), `1` a `check` found something to fix, `2` the run could not complete.

**`tools repo`**: declarative repository configuration. Audits or reconciles GitHub settings, labels, milestones and rulesets across single repositories or entire organizations. Bare `check` and `sync` cover everything `tools.toml` declares (`sync` applies the settings before the rulesets); a sub-noun narrows the run to one resource. `sync` checks a settings write against GitHub's reply and against a re-read after the other writes: a setting that did not take effect is named and `sync` exits 1 after applying the rest, so run it again.
```bash
tools repo check                 # drift report, writes nothing (exit 1 on drift)
tools repo sync                  # reconcile everything configured in tools.toml
tools repo sync --no-delete       # create and update only: skip every deletion (a label still on any issue or PR, open or closed, is never deleted anyway)
tools repo labels sync           # one resource: settings, labels, milestones or rulesets, with check or sync
```

#### Token permissions for `repo check`

A value the token cannot read is never taken to match: the run exits 2 and names it.

| Part | What it needs |
|------|---------------|
| Settings | Read through GraphQL, which answered a caller with read access to public repositories, including the workflow `GITHUB_TOKEN` with `contents: read`. REST leaves the merge settings out without push access. A value GitHub does not return exits 2. |
| Rulesets | Read access lists the rulesets. GitHub leaves `bypass_actors` out without write access to the ruleset, and then only their number is compared: `bypass_actors = []` against none is in sync, a different number is drift, and a declared actor list of the same length exits 2 because the identities cannot be compared. |
| Labels, milestones | Read access; the workflow `GITHUB_TOKEN` with `contents: read` and `issues: read` is enough on a public repository. |

Fine-grained personal access tokens and private repositories have not been verified for the settings read.

A job that accepts the gap can leave a part out, and the output says which:

```bash
tools repo check --skip settings                    # repeatable: settings, labels, milestones, rulesets
tools repo check --skip settings --skip rulesets
```

`--skip` exists on bare `check` only. With the GitHub Action, pass it as `repo-args: '--skip settings'`. To run the full settings and ruleset audit on default-branch pushes using a dedicated GitHub App in CI (and skip them with a notice on pull requests), use the shared reusable workflow documented in [Shared repository & ruleset audit](docs/multi-repo-onboarding.md#shared-repository--ruleset-audit-jaoppbtoolsgithubworkflowsaudit-repoyml).

A final release bump declares its milestone closed before GitHub does. `repo check` accepts that, with a `pending close` notice, for the `<tag_prefix>X.Y.Z` milestone of the checkout's `[release]` version while nothing but its bump issue is open in it; `repo sync` closes it.

**`tools config`**: `tools.toml` itself.
```bash
tools config check               # list removed keys the file still carries (exit 1 while a migration is pending)
tools config migrate             # rewrite them into [workflow]; --dry-run prints the file instead of writing it
```

**`tools issues`**: workflow integrity and rule auditor for GitHub issues, and the startable-task query. A blocker on a story or an epic is inherited by every issue under it, a blocker in another repository counts while it is open, and one the token cannot read counts as open; a design task (`[workflow.ready].design_label`, default `type:design`) does not inherit its ancestors' blockers.
```bash
tools issues check               # the [[workflow.audit]] rules; also previews pending label migrations (exit 1 if any)
tools issues check --explain 57  # the facts and audit rules behind one issue (`57` or `repo#57`)
tools issues ready --milestone v0.5.0  # the open issues that may start now: no open sub-issue, no open blocker, no ancestor with one
tools issues ready 57            # why `57` (or `repo#57`) may not start: each open blocker and the ancestor carrying it (exit 1)
tools issues migrate             # rewrite legacy labels (e.g. `bug`, `enhancement`) to the configured taxonomy on every issue and PR, open or closed
```

**`tools project`**: GitHub Projects V2. `cards` moves the board Status from issue states, blocked-by relationships, and native sub-issues; `settings` reconciles the Project itself with `[github.project]`.
```bash
tools project cards check              # print the planned moves and frozen cards, write nothing (exit 1 when there are any)
tools project cards check --explain 57 # the facts and rules behind one issue (`57` or `repo#57`)
tools project cards sync               # write the moves
tools project settings check           # drift of title, linked repositories, fields, options, views, workflows (exit 1 on drift)
tools project settings sync            # write title, visibility, links, fields, options and missing views; exit 1 while a manual step remains
tools project create                   # create the Project [github.project] declares (no `number`), write its number into tools.toml, then sync it
tools project create --dry-run         # print what would be created and planned, write nothing
```

**`tools actions`**: audit of the `uses:` references in `.github/workflows/`.
```bash
tools actions check                       # exit 1 when a reference breaks an enabled rule
tools actions check --workflows <DIR>     # other directories than .github/workflows and .github/actions
```

**`tools architecture`**: the structural Rust checks declared under `[architecture]`.
```bash
tools architecture check                  # exit 1 and list file:line [rule] message for every violation
```

**`tools agents`**: coordinates coding agents running in [Herdr](https://herdr.dev) (any agent kind). A worker sends tagged reports to the coordinator, the coordinator sends `go` and `hold`, `spawn` starts a worker in its own worktree and `status` shows the whole run. A worker ends with `finish`; the coordinator goes on with `pr check`, `pr merge` and `cleanup`, and `overlap` shows where running tasks collide.

```bash
tools agents spawn 305 --type feat --kind claude --brief brief.md -- --model sonnet   # worktree and branch feat/305, agent w305, then the brief
tools agents report done-read 305 --decisions "..." --files "..."   # [DONE-READ 305] to the coordinator
tools agents report question 305 --question "..." --option A --option B --recommend A
tools agents report done 305 --pr <url> --branch feat/305 --sha <sha> --checks "just check ok"
tools agents report tree 305 --change "..."            # also: report blocked 305 --on "..."
tools agents go 305 --case standard --base origin/main --overlap clear --context "issue #305" --stop "open the PR"
tools agents hold 305 --holds push --behind "task 304, feat/304, PR url"
tools agents status [--json]                           # state file, Herdr and the pull requests in one call
tools agents finish 305 --title "feat: ... (#305)" --body-file pr.md --checks "just check ok"   # push, open or update the PR, send [DONE]
tools agents pr check 305 [--wait] [--timeout 600]     # may it be merged? every reason why not
tools agents pr merge 305                              # merge it, then confirm its issues closed
tools agents cleanup 305 [--keep-branches] [--unused]  # worktree, branches and scratch directory
tools agents overlap                                   # files that more than one running task changes
```

- Every field of a tag is mandatory: a missing or blank one is named, nothing is sent. Reports go to the coordinator pane the run records, `go` and `hold` to the task's pane; `--to <agent|pane>` overrides.
- A message is never typed into an open dialog, and `report`, `go` and `hold` never press a key. A `blocked` target is waited on for `--timeout` seconds (default 360), then refused. A `working` target is waited on for 120 seconds, then the message is queued behind its turn.
- `spawn` confirms a workspace trust prompt with one Enter, only when the screen is a recognised one that shows the new worktree's path with the trusting option highlighted; `--no-confirm-trust` never presses it. Any other startup dialog leaves the pane for the person and names it. Run it from a Herdr pane; that pane becomes the coordinator. `--issue N` (repeatable), `--blocked-by N`, `--base`, `--name` and `--pr-policy` record the rest of the task.
- The run is kept in `<git-common-dir>/tools-agents/state.json` (`agents-state/v1`, shared by every worktree of the repository, one run at a time); `--state <file>` uses another. A failed `spawn` leaves its worktree and entry in place: remove both before spawning the task again.
- `finish` runs in the task's worktree. It fetches, and pushes nothing when the worktree is dirty or on another branch, the branch is behind `origin/<base>`, a field is missing (`--title` is only needed to open a pull request) or the body lacks a closing keyword for an issue of the task. It never force-pushes. When `[DONE]` is not delivered the pull request stays; run it again.
- `pr check` refuses a pull request that is not open, is a draft, has changes requested, conflicts or has unknown mergeability, merges into another branch than the run's, does not close every issue of the task, has a head other than the verified one (the `[DONE]` SHA in the state, or `--sha`), or has any check that did not succeed, was not skipped or is not finished. A pull request without checks needs `--allow-no-checks`. `pr merge` runs the same check, never uses `--admin`, pins the merge to that head, takes the repository's merge commit, else squash, else rebase, and confirms the issues closed. Pull request policy (reviewers, waiting for a person) stays with the caller.
- `cleanup` needs a merged pull request and an agent that is not `working` or `blocked`, and removes nothing when the worktree has uncommitted files; run it from outside that worktree. A local or remote branch is deleted only when its tip is on the base or is the head of a pull request merged into it; otherwise it is kept and named. `--unused` removes a worktree with no pull request and no commit the base lacks. `spawn --scratch <dir>` records a directory that `cleanup` deletes. It must be strictly inside `/tmp` or the temporary directory (`TMPDIR`), with no `..` and no link leading out, or `spawn` creates nothing; `cleanup` also accepts the `TMPDIR` that `spawn` saw, which it records.
- `overlap` compares, for tasks neither merged nor cleaned up, each branch's changes since it left `origin/<base>` plus the uncommitted files of its worktree.
- Short text goes to standard error, `--json` to standard output. Exit codes: `0` ok (`overlap` also when files overlap), `1` refused (nothing sent, a message not confirmed received, a dialog left to the person, a pull request that may not be merged or an issue it left open, `finish` or `cleanup` with a reason not to act, or `cleanup` keeping something unproven), `2` could not run (bad usage, no target, an unknown task, Herdr, git, `gh` or the state file unusable).

**`tools review`**: the deterministic review engine behind plan-review and diff-review, offline (no GitHub calls). Today it has the plan, diff, findings and ledger pillars; the design is `docs/spikes/review-engine.md` (spike #150). Exit codes: `0` ok, `1` a change, violation or `reject`, `2` bad input.

```bash
tools review plan snapshot 162.md [-o snap.json]            # review-plan/v1 from a Markdown issue body (id = the numeric file stem; `-` reads stdin and needs --id)
gh issue view 162 --json body -q .body | tools review plan snapshot - --id 162
tools review plan diff old.json new.json [--json]            # exit 1 on a changed field, an added or removed dependency edge, or a cycle
tools review diff classify main..HEAD [--prev <sha>] [--ledger ledger.json] [--json] [-C <dir>]   # review-diff/v1: baselines, lenses, trivial; exit 0, or 2 on bad input
tools review findings parse --lens security [--round N] [-i out.txt] [--json] < reviewer-output   # review-finding/v1; exit 0 approve, 1 reject, 2 malformed
tools review ledger init --ledger /tmp/l.json --base main [--lenses a,b] [--max-rounds 5] [--force]
tools review ledger add --ledger /tmp/l.json --lens security --round 1 [--sha S] [-i out.txt] [--json]   # records a reviewer's output; exit 2 and no write when invalid
tools review ledger dispose --ledger /tmp/l.json f-3a91c2e0 fixed|rejected|deferred [--lens L] [--reason T]
tools review ledger brief --ledger /tmp/l.json --lens security [--json]   # that lens's open findings and settled one-liners, nothing else
tools review ledger verdict --ledger /tmp/l.json [--json]                 # exit 0 approve, 1 an open blocker/material in an active lens
tools review ledger shift --ledger /tmp/l.json [--diff delta.diff|-] [--sha S] [--lenses a,b]   # re-map lines across a delta; set prev_round_sha / active_lenses
```

A body is read by its `##`/`###` headings: `Description` (the `scope`), `Dependencies` and `Definition of Done` (the `acceptance_criteria`) are required, and a missing one exits 2 naming it; `Non-goals` (or `Out of scope`), `Grill decisions` and `Touched files` are optional. Lists are compared as sets of normalised strings, so re-wrapping, bullet and checkbox style and emphasis report no change.

`findings parse` reads the reviewer's pipe lines: `<blocker|material|nitpick> | <file>:<line> | <issue> | <fix>`, optional `fixed-check: <id>[, <id>]` lines naming prior findings now fixed, and one `verdict: approve|reject`; blank and `#` lines are skipped. Nothing is dropped silently: every malformed line, a missing or repeated verdict, `approve` with a blocker/material finding and `reject` with none is listed with its line number (exit 2, no findings printed). A finding id is `f-` and eight hex digits of a SHA-256 over the file and the normalised issue (the line and the lens are not part of it), so it survives code moving. `ledger` keeps `review-ledger/v1` in scratch space (never committed; written atomically): `base`, `prev_round_sha`, `active_lenses`, `max_rounds`, `rounds[]` and `findings[]`. A finding is `open` and goes to `fixed`, `rejected` or `deferred`; `rejected` and `deferred` need a reason and a blocker/material finding cannot be deferred. The key of a finding is its lens and id, so two lenses never see each other's findings; re-adding a finding a lens already has is reported as `recurred` and changes nothing. The verdict is computed: approve iff no active lens has an open blocker/material finding, with `max_rounds_reached` set once the highest round reaches `max_rounds`. `shift` reads a unified diff of the delta (`git diff <prev_round_sha>..HEAD`; the CLI runs no git) and moves each open finding's line past the hunks above it; a line a hunk rewrote or removed keeps its line and gets `line_status: "changed"` for the reviewer to recheck, and a renamed file re-keys its findings.

`diff classify` replaces the line thresholds with facts read from `git diff`: each file has a kind (`workflow`, `manifest`, `test`, `script`, `docs`, `config`, `ui`, `code`, else `unknown`, by glob; `ui` is `.tsx`, `.jsx`, `.vue`, `.svelte`, `.css`, `.scss` and `.html`) and structural line signals (added or removed `pub` items and `fn` signatures in Rust, Markdown headings, top-level TOML/YAML/JSON keys and `[table]` headers; lockfiles carry none). Declarative CEL rules over `diff` (the range) and `delta` (since `--prev`, or the ledger's `prev_round_sha`) pick the baselines (`code-quality`, `docs-quality`) and the active lenses (`security` (hard), `testing`, `data`, `devops`, `api-docs`, `api-contract`); `--ledger` reads only `prev_round_sha` and `active_lenses`. A diff is `trivial` only when no hard lens is active and nothing changes a signature, heading or config key, adds, removes or renames a file, or has an unknown kind (in a later round the delta is judged, and only an invalidated or new hard lens blocks it). Round 2 adds `invalidated_lenses`, `newly_activated_lenses` and `baseline_rerun`; a delta touching a file of unknown kind re-runs everything by the explicit `unknown-kind-rerun` rule. Every decision carries the rule that fired. Override or add rules and kinds in `tools.toml`:

```toml
[review.kinds]
generated = ["**/*.gen.rs"]              # tried before the built-in kinds

[review.lenses.security]                 # a built-in lens: give only what changes
hard = true
when = 'diff.files.exists(f, f.kind == "workflow")'
invalidated_by = 'delta.files.exists(f, f.kind == "workflow")'

[review.baselines.docs-quality]          # `when` over `diff`, `invalidated_by` over `delta`
when = 'diff.files.exists(f, f.kind == "docs")'
```

A new lens needs `when` (its `invalidated_by` defaults to any change in the delta); `when = 'false'` turns a built-in lens off. Files carry `path`, `old_path`, `status`, `kind`, `added`, `removed` and the signals; `diff.lines` has `added`, `removed`, `total`, and `diff.signals` has `pub_signature`, `fn_signature`, `md_heading`, `config_key`, `log_call`, `meta_tag` and `async_io` (each also with `_added` and `_removed`); `round` is 1 or 2.

Built-in lenses: `security` (hard), `testing`, `data`, `devops`, `api-docs`, `api-contract`, plus `frontend` (a `ui` file), `seo` (`meta_tag` lines, or `robots.txt`, `sitemap*`, `_redirects`, `vercel.json`, `next.config.*`), `performance` (`async_io` lines, or `vite`/`next`/`webpack`/`rollup` config) and `observability` (`log_call` lines, or a path naming otel, prometheus, sentry, alert, dashboard or grafana); none of the four is hard, and each is overridable like the rest. The content signals count lines that look like a logging, tracing or metrics call (`log_call`), a page title, meta, canonical, social card, JSON-LD or `noindex` line (`meta_tag`), and an await, spawn, concurrency or cache line or a loop that does I/O (`async_io`); comments are skipped, and they never make a diff non-trivial. `product-owner` and `product-manager` need the issue's acceptance criteria and the user journey, not diff facts, so no rule decides them: `prose_lenses` in the JSON (and a `prose-judged lenses` block in the text) lists them with the reason on every round, for the orchestrator to judge. Giving one a `[review.lenses.<name>]` with a `when` makes the engine decide it and removes it from that list.

**`tools design`**: the design linter, an AI-development tool. It checks that the token file, `DESIGN.md`, `PRODUCT.md` and the surface files agree, and prints the lint-rule catalogue that the adapters enforce: ESLint and Stylelint plugins for the web (`packages/design-lints-web`) and a Dylint library for iced (`packages/design-lints-iced`). Configured under `[design]`; the full guide, with the token file, adapters and test fixtures, is [docs/design-linter.md](docs/design-linter.md).
```bash
tools design check [--format text|json|sarif]  # exit 1 on an error finding, with file:line and a fix hint
tools design generate [--platform <name>]      # generate platform theme files from the token file
tools design rules --format json               # the resolved rule catalogue the adapters read
tools design migrate design.json               # convert a legacy Impeccable design.json into the token file
```

**`tools release`**: the release version declared under `[release]` and the tag it is released under.
```bash
tools release check                       # print the version, its tag and whether origin has that tag
tools release check --tag v1.2.3          # offline: exit 1 unless v1.2.3 is the version's release tag
tools release tag push <before> <after>   # tag <after> when the push changed the version (never moves a tag)
tools release tag dispatch <tag> [<ref>]  # recovery: create <tag> at <ref> (default HEAD), or release it as it is
tools release issue minor                 # file (or reuse) the bump issue of a release; a release and its candidates share one (--rc, --base, --parent N, --dry-run)
tools release bump minor --issue 90       # open the PR bumping the version (major|minor|patch [--rc]|rc|final|X.Y.Z[-rc.N])
tools release notes v0.4.0                # the changelog section of a tag, links absolute at the tag
tools release image tags v1.2.3           # container image tags: 1.2.3, 1.2, latest (a release candidate: only its own tag)
tools release package v1.2.3 x86_64-unknown-linux-musl dist   # dist/<name>-v1.2.3-<target>.tar.gz and .sha256
```

`tools project cards` and `tools issues check` need a `[workflow]` block in `tools.toml` (for example `extends = "builtin:cosmo"`); the board's Status columns must match its `statuses`. See [the workflow engine spec](docs/workflow-engine-spec.md).

`tools project settings` reads `[github.project]`: the `title`, the `visibility` (`public` or `private`), the custom `[[github.project.fields]]` with their `options` (created, renamed and reordered by `sync`; undeclared ones reported per `unmanaged`), the `[[github.project.views]]` (`sync` creates a missing one; GitHub cannot update a view, so other differences are `manual:` steps) and the read-only `[[github.project.workflows]]`. The repositories it runs on must be linked to the Project; `sync` links a missing one. When `Status` is declared its options must hold every board column of `[workflow].statuses`, and once fields are declared every `issue.fields.<Name>` the workflow reads must be declared too. A Project that does not exist yet is declared without a `number`: `tools project create` creates it from the `title`, writes its `number` into `tools.toml` and reconciles it. The section is documented in [Multi-Repository Organization Onboarding](docs/multi-repo-onboarding.md#project-settings).

During development use `cargo run -q -p tools -- <group> <verb>`, or the `just` recipes below.

---

## Declarative Configuration (`tools.toml`)

All repository configurations and workflow rules are governed declaratively by [`tools.toml`](tools.toml) in the repository root.

### Repository Settings
Defines target repository identity and merge button constraints:
```toml
[github.repository]
owner = "jaoppb"
name = "tools"

[github.repository.settings]
allow_merge_commit = true
allow_squash_merge = false
allow_rebase_merge = false
delete_branch_on_merge = true
merge_commit_title = "PR_TITLE"
merge_commit_message = "PR_BODY"
```

### Labels Schema
Specifies canonical labels and marks deprecated legacy labels for automated cleanup or migration. Two offline checks of `tools repo check` are opt-in: `docs` lists the files (relative to `tools.toml`) whose `<!-- labels:start -->` … `<!-- labels:end -->` block must list exactly these labels, and a `[github.issue_templates]` table maps each file in `.github/ISSUE_TEMPLATE/` to the label and title prefix it must carry. They run before any GitHub call, only when the check targets the configured repository alone (no `--repo`, `--owner` or `[github].repositories` list) and covers labels (`tools repo check` or `tools repo labels check`); see `tools repo check --help`:
```toml
[github.labels]
docs = ["AGENTS.md", "CONTRIBUTING.md"]
deprecated = [
    "bug",
    "enhancement",
    "documentation",
]
items = [
    { name = "type:feat", color = "1d76db", description = "New behaviour or capability" },
    { name = "type:fix", color = "d73a4a", description = "Something is broken" },
    { name = "type:chore", color = "8b949e", description = "Tooling, CI, housekeeping, dependencies" },
    { name = "type:docs", color = "0075ca", description = "Documentation, guides, specifications" },
    { name = "area:core", color = "2ea44f", description = "crates/core: domain models, github client, config" },
    { name = "area:tooling", color = "2ea44f", description = "Flake, Nix, Just, CI, Cargo workspace" },
]
```

### Milestones Definition
Manages release milestones and supports automated renames:
```toml
[github.milestones]
renames = { "v0" = "v0.1.0", "v1" = "v0.2.0" }
items = [
    { title = "v0.1.0", description = "Bootstrap: issue workflow, repository setup, and tooling extraction", state = "closed" },
    { title = "v0.2.0", description = "Initial release: stable CLI distribution and packaging", state = "closed" },
    { title = "v0.3.0", description = "Cleanup and refactoring of hardcoded logic", state = "open" },
]
```

### Rulesets (`[github.rulesets]`)
Declares the repository's branch and tag rulesets, matched by `name`. `tools repo check` reports drift and `tools repo sync` creates, updates and (under `unmanaged = "prune"`) deletes them; `tools repo rulesets check|sync` limits a run to them. `[github.overrides.<repo>.rulesets]` takes `unmanaged` and `items`, an item replacing the shared one of the same name whole (`deprecated` and `renames` below also go in the overlay: `deprecated` is added to the shared list, `renames` entries are merged and win):
```toml
[github.rulesets]
unmanaged = "warn"             # ignore | warn (default) | error | prune
deprecated = ["legacy"]        # names `sync` deletes (skipped by --no-delete); default []
renames = { protect-main = "main" }  # old name = declared name: `sync` renames in place; default {}

[[github.rulesets.items]]
name = "main"
target = "branch"              # branch (default) | tag; push is not supported
enforcement = "active"         # active (default) | evaluate | disabled
include = ["~DEFAULT_BRANCH"]  # required; ref patterns (refs/tags/v* on a tag ruleset)
exclude = []                   # default []
bypass_actors = []             # { actor_type = "RepositoryRole", actor_id = 5, bypass_mode = "always" }; default []

[github.rulesets.items.rules]
creation = false
update = false
deletion = true
non_fast_forward = true
required_linear_history = false
required_signatures = false
pull_request = { allowed_merge_methods = ["merge"], required_approving_review_count = 0, dismiss_stale_reviews_on_push = true }
required_status_checks = { strict = true, checks = ["Flake Check", { context = "Deploy", integration_id = 1234 }] }
```
- **The modeled rules are authoritative.** `creation`, `update`, `deletion`, `non_fast_forward`, `required_linear_history`, `required_signatures`, `pull_request` and `required_status_checks` are the whole truth: one present on GitHub but not declared is drift, and `sync` removes it. Any other key fails to load.
- **Tag rulesets.** `target = "tag"` takes tag patterns in `include` and `exclude` and the flag rules `creation`, `update`, `deletion`, `non_fast_forward`, `required_linear_history` and `required_signatures`; `pull_request` and `required_status_checks` are branch rules GitHub refuses on a tag, so they fail to load. For example, protecting release tags:
  ```toml
  [[github.rulesets.items]]
  name = "release-tags"
  target = "tag"
  include = ["refs/tags/v*"]

  [github.rulesets.items.rules]
  update = true
  deletion = true
  non_fast_forward = true
  ```
  `check` and `sync` create, update and delete tag rulesets as they do branch ones.
- **Parameters are partial.** Inside `pull_request` (`allowed_merge_methods`, `required_approving_review_count`, `dismiss_stale_reviews_on_push`, `require_code_owner_review`, `require_last_push_approval`, `required_review_thread_resolution`) and `required_status_checks` (`strict`, `checks`), a parameter left out is not compared and keeps its GitHub value; a rule created by `sync` gets GitHub's defaults (`0`/`false`) for it.
- **Ruleset fields are always compared**, with the defaults above, so a bypass actor added on GitHub is drift. Lists compare as sets.
- **Status checks** are a context name, reported by GitHub Actions (`integration_id` 15368), or a `{ context, integration_id }` table naming another app.
- **What is not modeled is kept.** A rule type `tools.toml` does not know (for example `code_scanning`) survives `sync` and is reported as a warning that never fails the run; unknown parameters of modeled rules are kept silently. Only repository rulesets are read, not those inherited from the organisation.
- **Lifecycle.** A ruleset named in `deprecated` is deleted by `sync` and reported by `check` while it exists. A `renames` entry renames the live ruleset in place (its rules, including unmodeled ones, are kept); if the old name is not on GitHub the declared ruleset is created, and if both names exist it is a collision error. A name both declared and deprecated, a rename chain or cycle, and a target that is not declared fail to load.
- **Validation at load:** each `allowed_merge_methods` entry needs its `allow_*_merge = true` in `[github.repository.settings]` (skipped without that table), and `required_linear_history` cannot be combined with merge commits.

### Workflow (`[workflow]`)
Statuses, rules and vocabulary of the issue workflow are data in `tools.toml`; `tools project` evaluates the status rules and `tools issues check` the audit rules. A preset supplies the defaults and the file overrides what differs:
```toml
[workflow]
extends = "builtin:tools"      # standalone issues; "builtin:cosmo" adds epic/story/task, Priority and Effort

[workflow.params]              # opaque to the engine, read by the preset's facts
area_prefix = ["area:", "domain:"]   # a list: any prefix counts, ignoring case and accents
milestone_format = "semver"          # "semver" (default), "any", or a regular expression

[[workflow.audit]]             # one line of `tools issues check` per issue it fires for
id      = "no-area"            # reusing a preset id shadows that rule; when = 'false' turns it off
when    = '!has_area'
message = "no area label"      # text; {cel} holes are filled in, {{ and }} are literal braces
```
`[workflow.facts]`, `[[workflow.status]]` and `[[workflow.audit]]` shadow a preset fact or rule by reusing its name or `id`. An audit rule with `each = '<list>'` runs once per element, bound as `it`, and reports each match (`blocks {it.ref}, …`). `builtin:cosmo` also reports the triage gaps of open cards (`no-priority`, `no-effort`, `effort-over-limit`). Both presets move an open card whose Ready gate holds to In progress when it has an assignee or a linked branch (or a branch named `<type>/<issue>`): the `started` rule, read from `issue.assignees`, `issue.linked_branches` and `repo.branches`; `start_signals = ["assignee", "branch"]` under `[workflow.params]` narrows it (`["branch"]`) or switches it off (`[]`). The token needs contents read to list branches. See [the workflow engine spec](docs/workflow-engine-spec.md) for the fact schema.

`[github.project.status_mapping]` and `[github.issues.rules]` are removed and fail to load; `tools config migrate` converts both (a toggle that was off becomes a `when = 'false'` shadow of the preset rules it switched).

### Actions (`[actions]`)
`tools actions check` understands `@vX` and `<sha> # vX` references and skips local (`./`) and `docker://` ones. Every rule is opt-in: without an `[actions]` table nothing is checked, and an enabled rule that fails exits 1. It reads releases and tags through `gh`, so it needs a login or `GH_TOKEN`.
```toml
[actions]
latest_major = true                  # the major must equal the highest major of the latest release and all version tags (fails when none has a major)
pin_format = "sha-with-comment"      # or "tag": the ref style every reference must use; branch refs always fail
sha_matches_comment = true           # a `<sha> # vX` SHA must be a tag of major X
allow = ["actions/*", "pnpm/action-setup"]   # only these repositories (`owner/*` or `owner/repo`)
deny = ["owner/repo"]                # never these
ignore = ["owner/repo"]              # exempt from every rule
```
`tools actions check` scans `.github/workflows` and `.github/actions` recursively, next to `tools.toml` (the `--config` file when given, so the check can run from outside the checkout); `--workflows <DIR>`, repeatable and relative to the working directory, replaces both. It reads the files line by line, so a `uses:` text inside a `run: |` block counts as a reference; a reference split across lines is not seen. A bare number such as `@2024` is a branch, not a version; versions need the `v`. `gh` 2.48 or newer is required (`--slurp`). When GitHub cannot be read for a repository (deleted or private action, no access, rate limit), each of its references gets a `[versions]` finding (exit 1) and the other repositories are still checked; list it under `ignore` to skip it. A repository that `allow` or `deny` already forbids is not looked up. Symlinked directories are not followed. Unknown keys fail to load.

`latest_major` reads `v`-prefixed versions (`v4`, `v1.2.3`) when the repository has any; a bare number such as `1.2.3` counts only in a repository with no `v`-prefixed version at all. Known limit: a repository with `v`-prefixed CalVer tags (`v2024.05.01`) next to real majors (`v4`) reports the CalVer year as the latest major, so every reference to it fails. No heuristic is planned: list that repository under `ignore` (for example `JetBrains/qodana-action`).

### Release (`[release]`)
`tools release` needs a `[release]` table naming where the version lives; without one it exits 2 and says what to declare. `source` picks a preset, and every field of the preset can be overridden:
```toml
[release]
tag_prefix = "v"                     # the default: version 1.2.3 is released as tag v1.2.3

[release.version]
source = "builtin:cargo"             # or builtin:npm, builtin:pnpm, builtin:yarn (Yarn Berry)
# file = "Cargo.toml"                # manifest, relative to tools.toml
# format = "toml"                    # or "json"
# key = ["workspace.package.version", "package.version"]   # dotted paths, the first present wins
# pins = true   # builtin:cargo only: also move workspace path dependency pins (`version = "=X.Y.Z"`); pins = false turns it off
# lock = { command = "cargo update --workspace", file = "Cargo.lock" }   # run after the version is written; lock = false turns it off
# version_code = { file = "android/gradle/libs.versions.toml", format = "toml", key = "versions.code" }   # an integer derived from the version (see below)

# Other manifests that must hold the same version (one table per mirror: file, format and one key are all required)
# [[release.version.mirrors]]
# file = "android/gradle/libs.versions.toml"
# format = "toml"                    # or "json"
# key = "versions.app"

[release.issue]                      # optional: the bump issue `tools release issue` files
labels = ["type:chore", "area:tooling"]   # required, non-empty; each must be declared when [github.labels] is
# title = "chore: bump version to {version}"
# body = "..."                       # or body_file = ".github/release-issue.md" (relative to tools.toml), not both
# parent = 12                        # file it as a sub-issue of this issue (--parent overrides)

[release.bump]                       # optional; these are the defaults
# base = "main"                      # the branch a bump starts from and its PR targets (--base overrides)
# branch = "chore/{issue}"
# title = "chore: bump version to {version} (#{issue})"   # commit and PR title
# body = "Bumps the version from {previous} to {version}. Merging this PR tags {tag} and publishes the release.\n\n{closes} #{issue}"   # {closes}: Closes, or Refs for a release candidate or when a pins PR follows
# verify = []                        # shell commands run on the bump commit (this repository: ["just check", "just issues-check"])

[release.changelog]                  # optional: rotate this Keep a Changelog file on a bump
file = "CHANGELOG.md"

[[release.changelog.required_sections]]  # optional: headings every release section must hold
heading = "Security status"          # exact text, case-sensitive, any level `#` to `######`
until = "1.0.0"                      # optional: only versions below this X.Y.Z need it
prereleases = true                   # optional (default true): false skips -rc.N versions

[[release.arch.packages]]            # optional: Arch PKGBUILDs that follow the release (`tools release arch`)
file = "contrib/arch/app/PKGBUILD"   # relative to tools.toml
aur = "app"                          # optional: the AUR package `arch publish` pushes it to
files = ["app.install"]              # optional: extra files published with it, relative to the PKGBUILD's directory
[release.arch.packages.sums]         # checksum array = where its digest comes from; {version}, {tag} and {repo} are filled in
sha256sums = { url = "https://github.com/{repo}/archive/{tag}/app-{version}.tar.gz" }   # downloaded and hashed
sha256sums_x86_64 = { checksum_url = "https://github.com/{repo}/releases/download/{tag}/app-{tag}-x86_64.tar.gz.sha256" }   # a published digest, read as it is

[[release.arch.packages]]
file = "contrib/arch/app-git/PKGBUILD"
kind = "git"                         # follows the branch: checked, never updated

[release.arch.aur]                   # optional
ssh_key_env = "AUR_SSH_KEY"          # the environment variable holding the SSH private key (the default)
message = "Update to {version}"      # the commit message; {version}, {tag} and {pkg} (the default)

[release.image]                      # optional: container image tags (`tools release image tags`)
floating = true                      # a final release also gets X.Y and latest (the default)

[release.package]                    # optional: the release archive of one target (`tools release package`)
name = "app"                         # the archive stem: <name>-<tag>-<target>.tar.gz
binaries = ["result/{target}/bin/app"] # relative to tools.toml; {target} is the target triple
extra = ["LICENSE", { from = "result/share", to = "share" }]  # a path kept as it is, or { from, to }
static = true                        # each binary must be a statically linked ELF file (the default); false, or target patterns such as ["*-linux-musl"], limit the check
```

| Preset | `file` | `format` | `key` | `lock` |
|--------|--------|----------|-------|--------|
| `builtin:cargo` | `Cargo.toml` | `toml` | `workspace.package.version`, then `package.version` | `cargo update --workspace`, `Cargo.lock` |
| `builtin:npm` | `package.json` | `json` | `version` | `npm install --package-lock-only --ignore-scripts`, `package-lock.json` |
| `builtin:pnpm` | `package.json` | `json` | `version` | _(none: `pnpm-lock.yaml` does not record it)_ |
| `builtin:yarn` | `package.json` | `json` | `version` | _(none: `yarn.lock` does not record it)_ |

Without `source`, `file`, `format` and `key` are required, so any manager whose manifest is TOML or JSON works without a preset (for example `file = "pyproject.toml"`, `format = "toml"`, `key = "project.version"`, `lock = { command = "uv lock", file = "uv.lock" }`). Each field of `lock` overrides the preset's (`[release.version.lock] file = "crates/Cargo.lock"` keeps the command); `file` may be left out when the command changes no tracked file, and `file = ""` drops the preset's. A key path walks tables or objects from the top level, so a `"version"` under `dependencies` is never read; the first candidate present must hold a string. Writing the version (by the release verbs that bump it) changes only that value: comments, layout and key order stay. Only a release version is ever tagged: `X.Y.Z`, or the release candidate `X.Y.Z-rc.N` (`N` at least 1, no leading zero), released as a pre-release. With `pins` (on for `builtin:cargo`), the bump also rewrites every `path` + `version` dependency (in `[workspace.dependencies]` and each member's `dependencies`, `dev-dependencies`, `build-dependencies`, also under `target.<cfg>`) that holds the previous release version, keeping its operator (`=`, `^`, `~`) and layout; pins on other versions are left alone with a notice, and the member manifests are read from `[workspace].members` (literal paths and `dir/*`, minus `exclude`). One manifest per repository: workspaces that version packages separately are not supported.

**Mirrors and the version code.** A repository that needs its version in more than one manifest (an Android app with a Rust core: `Cargo.toml` plus a Gradle version catalog) declares the others as `[[release.version.mirrors]]`. Each takes `file`, `format` (`toml` or `json`) and one dotted `key` holding the version string; a mirror may not be the primary file or repeat another target. `tools release bump` refuses (exit 2, nothing written) when a mirror is not at the current version, otherwise writes the new version into each (only that value changes) in the same commit; `tools release check`, also with `--tag`, exits 1 and lists every mirror that differs from the primary, and exits 2 when a mirror file cannot be read or lacks its key. Only TOML and JSON mirrors exist (no `.kts`, `.properties` or XML); `tools release tag` reads the primary only. `version_code` (the same three fields) names an integer key, written as a number, that holds `major*1_000_000 + minor*10_000 + patch*100 + slot` of the version, where the slot is `N` for `X.Y.Z-rc.N` (1 to 98) and `99` for the final `X.Y.Z`: `1.2.3-rc.1` is `1020301`, `1.2.3` is `1020399`, `1.2.4-rc.1` is `1020401`, so a later version, release candidate or final, always gets a higher code. `minor` and `patch` above 99, a candidate above 98 or a code above 2100000000 (the Play Store limit) is an error, never a wrap; a version that is not `X.Y.Z[-rc.N]` has no code. The bump refuses a code that is not the current version's, and `tools release check` exits 1 on a stale code and adds the output `version-code` (for example to pass to Gradle). Unknown keys fail to load.

`tools release check` reads the manifest next to `tools.toml` and asks `origin` for the tag with `git ls-remote` (a local tag does not count); `--tag` compares offline. Inside GitHub Actions (`GITHUB_ACTIONS=true`) messages are `::notice::`/`::error::` workflow commands and the outputs `version`, `tag`, `tag-exists` and (for a release version) `prerelease` are appended to `$GITHUB_OUTPUT`; elsewhere they are `key=value` lines on standard output.

`tools release tag` creates and pushes the annotated release tag (by `github-actions[bot]` inside GitHub Actions, by your git identity elsewhere), reading the version at each commit with `git show`, so the compared commits must be fetched. It outputs `tag` and `prerelease` only when a release should run, and nothing with `--dry-run`; it exits 1 when it refuses and 2 when it cannot complete. The `jaoppb/tools/actions/release-tag` action runs it in a workflow: see [Release tagging](docs/multi-repo-onboarding.md#release-tagging-jaoppbtoolsactionsrelease-tag).

`tools release issue <target>` files the issue a bump is made for, so a release can start without one filed by hand. It fetches `origin/<base>` (`--base`, else `[release.bump] base`, else `main`) and reads the version from the manifest there, so it runs from any branch with any tree, and resolves `<target>` (and `--rc`) exactly as `release bump` does; it refuses when the tag already exists. There is one issue per release `X.Y.Z`, shared by its release candidates and the final release (`minor --rc`, `rc` and `final` all give `0.8.0`). It needs `[release.issue] labels` (required; checked against `[github.labels]` when that is declared) and files the issue with the `title` and the `body` or `body_file` (the built-in ones when neither is set; the built-in body reads differently on a `release/vX.Y` base), the labels, the `<tag_prefix>X.Y.Z` milestone and the optional `parent` (a native sub-issue); with `[github.project]` declared it adds the board card, with no Status (`tools project cards sync` derives it), else it says so. The templates take `{version}` (the release `X.Y.Z`), `{previous}` (the current version at the base), `{tag}`, `{milestone}` and `{base}`; `{issue}` and `{closes}` belong to `[release.bump]`. Every body ends with the marker `<!-- tools:release-issue version=X.Y.Z -->`. An open issue with that marker, or titled exactly as the rendered title (a hand-filed one), is reused instead of filed again: reuse only adds what is missing (labels, milestone, parent, card), never edits the title or body, and refuses when the issue is in another milestone or under another parent or when several match. The milestone must exist and be open, live and in `[github.milestones]` when declared; other open items of it are listed but do not refuse (the bump enforces that). Everything is read before the first write; a failure after the issue exists names it, and running the command again completes the rest. `--dry-run` does every read and prints the plan. Outputs: `issue`, `url`, `version`, `tag`, `milestone`, `created`. In the bump, `--issue`'s own number never counts as an open item of the milestone, and `{closes}` is `Closes` (final release) or `Refs` (candidate, or a final release with `[[release.bump.pins]]`, whose pins pull request says `Closes` and is merged last), so the shared issue closes with the release's last step.

`tools release bump <target>` opens the pull request that bumps the version; it never pushes to the base branch and never tags (merging the PR lets `tools release tag` do that). The target is `major`, `minor` or `patch` (from a final release; with `--rc` it starts that version's `-rc.1`), `rc` (the next release candidate), `final` (the release of the current candidate), or an explicit `X.Y.Z` / `X.Y.Z-rc.N` greater than the current version. It starts on the base branch at `origin/<base>` with a clean tree, an authenticated `gh`, and neither the tag nor the branch existing; it writes the version, runs `lock.command`, rotates the changelog, and commits the manifest, the lockfile (when tracked and changed) and the changelog on the new branch (anything else that changed fails the bump). It then runs `verify` on that commit, pushes (with `--no-verify` when `verify` is set, since it already ran the checks) and opens the PR. A failure before the push puts the tree back on the base branch; a failed push or PR creation prints the command to retry. `--issue <n>` fills `{issue}` and is required when a template uses it (the defaults do); `--date YYYY-MM-DD` sets the changelog date (default today in UTC); `--dry-run` checks everything, including the rotation, without running `lock` or `verify` or changing anything. It outputs `version`, `previous`, `tag`, `branch` and, once the PR is open, `pr`, and exits 2 when it fails.

The rotation moves `## [Unreleased]` under `## [<version>] - <date>`, refusing an empty section, a leftover `TODO(bump)` line, a version that already has a section, or a missing `[Unreleased]: <repo>/compare/<tag>...HEAD` link; the compare links follow, using `tag_prefix`. A release candidate gets its own section. The final release folds every `## [X.Y.Z-rc.N]` section and `Unreleased` into `## [X.Y.Z]` (lines before the first `###` kept once, `###` categories in the order they first appear) and drops the candidates' sections and links, so its notes cover the whole cycle.

**Arch packages.** `tools release arch update <X.Y.Z>` points every `[[release.arch.packages]]` PKGBUILD at a published release: it sets `pkgver`, resets `pkgrel` to `1` and writes each declared checksum array as `array=('<digest>')`, hashing a `url` (downloaded with `curl`, which must be on the PATH) or reading the first word of a `checksum_url` file; every other byte of the file stays. `{repo}` is `$GITHUB_REPOSITORY`, else the `origin` remote. Everything is downloaded and rewritten in memory first and the files are written only when all of it worked (`--dry-run` stops there), so it exits 1 and changes nothing for a version that is not `X.Y.Z` (a release candidate has no PKGBUILD), a failed download, a digest that is not 64 lowercase hex digits, or a PKGBUILD that lacks, or repeats, a line it has to rewrite; it exits 2 when the configuration or a file cannot be read. A `kind = "git"` package is never updated and takes no `sums`. `sums` is required for every checksum array of a release package that holds digests (anything but `SKIP`): `update` cannot know which of its sources follow the version, so it refuses, and `check` flags, an array no `sums` key names, rather than leave the previous release's digests in place; declare the array under `sums`, or set it to `'SKIP'`. `tools release bump` (a final release) also sets `pkgver` and `pkgrel=1` of every release package in the bump commit, without touching the checksums (a release candidate changes no PKGBUILD, and a PKGBUILD lacking or repeating one of the two lines refuses the bump). `tools release arch check [<X.Y.Z> | --manifest]` works offline (`--manifest` takes the version from the `[release.version]` manifest and skips the version comparison at a release candidate): every package needs its `pkgver=`, `pkgrel=` and declared checksum lines (and, given a version, a release package must be at it), `bash -n` must accept the file and so must `makepkg --printsrcinfo` when `makepkg` is installed (skipped with a notice otherwise). Array names are `sha256sums` or `sha256sums_<arch>`; unknown keys fail to load.

**Publishing to the AUR.** `tools release arch publish <X.Y.Z> [--dry-run]` pushes every release package that declares `aur = "<package>"` to `ssh://aur@aur.archlinux.org/<package>.git`: the PKGBUILD, the listed `files` (copied at the same relative path) and a `.SRCINFO` generated with `makepkg --printsrcinfo` (`makepkg` is required), committed with `message` and pushed to `master`, never forced. A `kind = "git"` package is skipped with a notice and a package without `aur` is not published. It exits 1 and pushes nothing for a version that is not `X.Y.Z`, a PKGBUILD that is not at that `pkgver` (run `arch update` and merge it first), a missing extra file, a `.SRCINFO` that cannot be generated or a clone that fails; a package whose repository already holds the same files is reported as up to date, and a push that fails part-way lists what was already published. `--dry-run` clones over anonymous https (no key), stages everything and prints each package's `git diff`, without committing or pushing. Opening the pull request that carries the updated PKGBUILDs stays a separate step. **The key:** put the private key in the environment variable `AUR_SSH_KEY` (or the name in `ssh_key_env`), in CI from a repository secret (`env: AUR_SSH_KEY: ${{ secrets.AUR_SSH_KEY }}`); `tools` writes it to a `0600` file in a private temporary directory, uses it through `GIT_SSH_COMMAND` (`IdentitiesOnly=yes`, `StrictHostKeyChecking=accept-new` with a temporary `known_hosts`, so the AUR host key is trusted on first connect) and deletes it afterwards. It never prints the key and removes it from every message of a failing command. Without the variable the ambient ssh configuration or agent is used.

**Container image tags.** `tools release image tags <tag>` prints the image tags of a release tag, one per line: `vX.Y.Z` gives `X.Y.Z`, `X.Y` and `latest`, and a release candidate `vX.Y.Z-rc.N` gives only `X.Y.Z-rc.N`, so a candidate never moves a floating tag. `[release.image] floating = false` keeps only `X.Y.Z` for a final release. The prefix is `tag_prefix`; the command is offline. In GitHub Actions it also appends the outputs `tags` (comma-separated), `version` and `prerelease` to `GITHUB_OUTPUT`. A tag that is not the prefix followed by `X.Y.Z` or `X.Y.Z-rc.N` exits 1 and prints nothing; a missing `[release]` table exits 2.

**Release archives.** `tools release package <tag> <target> <out>` archives the `[release.package]` binaries and `extra` paths of one target as `<out>/<name>-<tag>-<target>.tar.gz` (one top-level directory of the same name) and writes `<name>-<tag>-<target>.tar.gz.sha256` in `sha256sum` format next to it. `{target}` in a path is the target triple; a binary is stored under its file name, a directory in `extra` is copied recursively, symlinks are followed. Each binary must be a statically linked ELF file (no program interpreter, no `DT_NEEDED`) unless `static = false`; `static` may also be a target pattern or an array of them (`static = ["*-linux-musl"]`, `*` and `?` match the whole target triple), and then only a matching target is checked while any other is archived without the check, so one table can ship musl and macOS binaries. The archive is reproducible (sorted entries, owner 0:0, no timestamps). The archive path goes to standard output and, in GitHub Actions, the outputs `archive`, `checksum`, `sha256` and `name` to `GITHUB_OUTPUT`. A tag that is not a release tag, a target that is not letters, digits, `.`, `_` and `-`, a missing binary or extra path and a binary that is not static exit 1 and write nothing; a missing `[release.package]` table or an unwritable directory exits 2. Building the binaries and uploading the archives stay with the workflow.

`tools release notes <tag>` prints the release notes of a tag: the `## [<version>]` section of the changelog (`--changelog <file>`, else `[release.changelog] file`; a release candidate has its own section) without its heading, to standard output or `--output <file>`. Its relative links (`[text](path)`, `[id]: path`; images use `raw/`) become `https://github.com/<owner>/<repo>/blob/<tag>/<path>`, because a release page resolves them against `/releases/tag/`; code spans and fenced code are left alone, and footnotes, `<bracketed>` targets, links split over lines and fences indented four spaces or more are not handled. The repository is the global `--owner` and `--repo` (a repository name, as everywhere else), each one not given taken from `$GITHUB_REPOSITORY`, else the `origin` remote; a `--repo <owner>/<name>` value exits 2. A missing or empty section exits 1 (a release is never published with blank notes) and so does a tag without the `tag_prefix`; a link to a path that does not exist in the checkout is a warning, and the notes are still written. When `[[release.changelog.required_sections]]` is declared, a section without a required heading also exits 1 (see below).

`[[release.changelog.required_sections]]` (under `[release.changelog]`) lists headings a release's `## [<version>]` section must hold: `heading` (non-blank, unique; matched as exact, case-sensitive text at any level `#` to `######`, ignoring headings inside fenced code), `until` (optional `X.Y.Z`; only versions whose `X.Y.Z` core is lower need it, so `1.0.0-rc.1` follows `1.0.0`) and `prereleases` (default `true`; `false` skips `-rc.N`). `tools release bump <X.Y.Z>` checks the section the rotation would produce (folded `-rc` sections included) before it changes anything, also with `--dry-run`, and exits 1 listing the missing headings; it never writes a placeholder, so add the section under `Unreleased` first. `tools release changelog check <version>` (a version or its tag; `--changelog <file>` overrides the file) is the read-only gate for a tag job: exit 0 when nothing is missing or the version has no section yet, 1 listing each missing heading, 2 when it cannot run (configuration, unreadable changelog, a version that is not `X.Y.Z` or `X.Y.Z-rc.N`). `tools release notes` runs the same check after finding the section. For tyr, `heading = "Security status"` with `until = "1.0.0"` replaces `scripts/release-notes-guard.sh`.

### Architecture (`[architecture]`)
`tools architecture check` runs the structural Rust checks shared by several repositories over every `.rs` file and `Cargo.toml` under `roots`. Without an `[architecture]` table it exits 2 and says what to declare; every key is optional and an unknown key fails to load. A clean run exits 0, a violation 1 (one `file:line [rule] message` per line) and a file it cannot read or parse 2.

```toml
[architecture]
roots = ["crates", "tests"]               # the defaults: where to look, relative to tools.toml
skip_dirs = ["target", "fixtures", "node_modules"]
production = ["crates/*/src/**"]          # globs of the files the shape rules apply to (not tests)
max_fields = 4                            # struct-fields
max_file_lines = 250                      # file-size
bag_suffixes = ["Args", "Params", "Dto", "Data", "Info", "Bag"]
modelled_layers = ["domain", "application"]  # layers the primitive-field and collection-field rules apply to
wire_layers = ["adapters"]                # layers whose serde-derived structs may keep pub fields
disable = ["tuple-alias"]                 # rules switched off, by name

[[architecture.layers]]                   # the first layer holding a path wins
name = "domain"
paths = ["crates/core/src/domain/**"]
```

Globs match `/`-separated paths relative to `tools.toml`: `*` and `?` stay inside a segment, `**` spans directories. The rules, all on unless disabled:

| Rule | Reports |
|------|---------|
| `struct-fields` | a struct with more than `max_fields` fields |
| `primitive-field` | a primitive (`String`, integers, `bool`, paths, and `Option`/`Vec`/`Box` of one) in a multi-field struct of a modelled layer |
| `collection-field` | a collection mixed with other fields in a multi-field struct of a modelled layer |
| `pub-field` | a `pub` or `pub(..)` field, except in a serde-derived struct of a wire layer |
| `file-size` | a Rust file over `max_file_lines` lines, tests included |
| `tuple-signature`, `tuple-alias`, `tuple-field` | a tuple in a function signature (also in generics and patterns), a type alias or a struct field; closures, `Fn(A, B)`, enum payloads, bodies and trait-impl methods are fine |
| `bag-name` | a struct named with a `bag_suffixes` ending |
| `lint-exception` | `#[allow]` or `#[expect]` (outer, inner and inside `cfg_attr`), also `arch_lint::allow`, in any file |
| `suppression-comment` | an `// arch-lint:` suppression comment |
| `manifest-dependency` | a member `Cargo.toml` dependency not declared with `workspace = true` |
| `manifest-version` | a `[workspace.dependencies]` entry without an exact `=` version (a git one without `rev`) |

Shape rules skip `#[cfg(test)]` modules and files outside `production`. Layering between crates and modules is not covered here: use [arch-lint](https://crates.io/crates/arch-lint) and its `arch-lint.toml` for that, which this repository runs through `just arch-check`.

---

## Developer Quickstart & Tooling

### Prerequisites

- **[Nix](https://nixos.org/)** with flakes enabled (required): the [`flake.nix`](flake.nix) devShell provides the Rust toolchain (a pinned nightly, which the iced design lints need), `just`, Lefthook and the GitHub CLI (`gh`) at the versions pinned by `flake.lock`, the same ones CI uses. Every `just` recipe fails outside it; only `just --list` works anywhere.
- *(Optional)* **[direnv](https://direnv.net/)**: enters the devShell automatically through [`.envrc`](.envrc) (`direnv allow`).

### Local Environment Setup

1. Clone the repository and enter the workspace:
   ```bash
   git clone https://github.com/jaoppb/tools.git
   cd tools
   ```
2. Enter the devShell with `nix develop` (or `direnv allow` once), then initialize the Git hooks from inside it:
   ```bash
   just setup
   ```
   This configures Lefthook pre-commit (formatting and clippy lints) and pre-push hooks (workspace tests and issue checks). To run one recipe without entering the devShell, prefix it: `nix develop -c just setup`, `nix develop -c just check`.

### Development Recipes

Workspace recipes are managed with `just`:

| Recipe | Description | Invocation |
|--------|-------------|------------|
| **Validation & Checks** | | |
| `just check` | Runs formatting checks, workspace type-check, Clippy lints, unit tests, the feature builds, and `workflows-check` | `just check` |
| `just fmt-check` | Checks Rust formatting; part of `just check` and the pre-commit hook | `just fmt-check` |
| `just lint` | Runs Clippy on the workspace, denying warnings; part of `just check` and the pre-commit hook | `just lint` |
| `just workflows-check` | Lints `.github/workflows` with `actionlint` and checks and tests the release scripts; part of `just check` | `just workflows-check` |
| `just arch-check` | Validates architecture boundary rules via `arch-lint` | `just arch-check` |
| `just check-features` | Builds each feature group (`issues`, `repo`, `project`, `changelog`, `actions`, `release`, `design`, `architecture`, `review`, `agents`) alone, and none, with Clippy; part of `just check` | `just check-features` |
| `just issues-check` | Audits open GitHub issues against workflow rules in `tools.toml` | `just issues-check` |
| `just audit-app OWNER/REPO` | Creates the audit GitHub App of a repository from a manifest, stores its secrets in `repo-audit` and verifies the installation | `just audit-app jaoppb/tools` |
| `just actions-check` | Audits the `uses:` references of the workflows and actions against `[actions]` in `tools.toml` | `just actions-check` |
| `just repo-check` | Verifies GitHub repository settings, labels, milestones and rulesets against `tools.toml` | `just repo-check` |
| **Repository Synchronization** | | |
| `just repo-sync` | Reconciles repository settings, labels, milestones and rulesets to match `tools.toml` | `just repo-sync` |
| `just repo-settings-sync` | Synchronizes repository merge settings only (`tools repo settings sync`) | `just repo-settings-sync` |
| `just repo-labels-sync` | Synchronizes repository labels only (`tools repo labels sync`) | `just repo-labels-sync` |
| `just repo-milestones-sync` | Synchronizes repository milestones only (`tools repo milestones sync`) | `just repo-milestones-sync` |
| `just repo-rulesets-sync` | Synchronizes repository rulesets only (`tools repo rulesets sync`) | `just repo-rulesets-sync` |
| `just repo-bootstrap` | Reconciles repository configuration (alias for `repo-sync`) | `just repo-bootstrap` |
| `just org-sync` | Synchronizes configuration across an organization | `just org-sync org="my-org"` |
| **Migration & Releases** | | |
| `just issues-migrate` | Rewrites legacy labels to the configured taxonomy (writes; `just issues-check` previews) | `just issues-migrate` |
| `just project-cards-check` | Prints the planned Project Status moves, writes nothing (`tools project cards check`) | `just project-cards-check` |
| `just project-cards-sync` | Writes the planned Project Status moves (`tools project cards sync`) | `just project-cards-sync` |
| `just project-settings-check` | Prints the drift of the Project settings, writes nothing (`tools project settings check`) | `just project-settings-check` |
| `just project-settings-sync` | Reconciles the Project settings with `[github.project]` (`tools project settings sync`) | `just project-settings-sync` |
| `just release-issue` | Runs `tools release issue`: files (or reuses) the bump issue of a release with its milestone and board card (see [Releasing](CONTRIBUTING.md#releasing)); `--dry-run` previews | `just release-issue minor --rc` |
| `just release-bump` | Runs `tools release bump`: opens a PR that bumps the version, `Cargo.lock` and `CHANGELOG.md` (see [Releasing](CONTRIBUTING.md#releasing)); `--dry-run` previews | `just release-bump patch --issue 90` |

---

## Packaging, Installation & GitHub Action

Pre-compiled binary releases, composite GitHub Actions, and Nix packages enable direct consumption in external repositories and CI pipelines without Rust toolchain setup or compilation overhead.

### Composite GitHub Action

To enforce workflow integrity in another repository's GitHub Actions workflow, use the official composite action `jaoppb/tools`:

```yaml
name: Verify Compliance
on: [push, pull_request]

jobs:
  audit:
    runs-on: ubuntu-latest
    permissions:
      contents: read
      issues: read
      pull-requests: read
    steps:
      - name: Checkout repository
        uses: actions/checkout@v4

      - name: Run Tools Compliance Checks
        uses: jaoppb/tools@v0.2.0
        with:
          version: 'latest'
          check-issues: 'true'
          check-repo: 'true'
          github-token: ${{ secrets.GITHUB_TOKEN }}
```

Alternatively, omit the `check-*` and `sync-project-cards` inputs to install `tools` onto `$GITHUB_PATH` for customized command execution:

```yaml
      - name: Setup Tools CLI
        uses: jaoppb/tools@v0.2.0

      - name: Run Audit
        run: tools issues check
        env:
          GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}
```

#### Action inputs

| Input | Default | Description |
|-------|---------|-------------|
| `version` | `latest` | Release tag of the binary to install. |
| `build-from-source` | `false` | Build `tools` with cargo from the action's own checkout instead of downloading a release (needs a Rust toolchain). |
| `repo` | `jaoppb/tools` | `owner/name` repository whose releases provide the binary (use it for a fork). |
| `config-path` | _(empty)_ | `tools.toml` passed as `--config` to every command the action runs. Empty means upward search from the working directory. |
| `check-issues` / `issues-args` | `false` / _(empty)_ | Run `tools issues check` and pass extra arguments. |
| `check-repo` / `repo-args` | `false` / _(empty)_ | Run `tools repo check` and pass extra arguments. |
| `check-project-cards` / `project-args` | `false` / _(empty)_ | Run `tools project cards check` (read-only; fails when moves are pending) and pass extra arguments. |
| `check-actions` / `actions-args` | `false` / _(empty)_ | Run `tools actions check` and pass extra arguments. |
| `sync-project-cards` | `false` | Run `tools project cards sync` (writes); `project-args` applies to it too. |
| `github-token` | `${{ github.token }}` | Token for release downloads and the tools. |

Release binaries are named `tools-<tag>-<target>`, so `version` must name a release published after this change (earlier tags only carry the old binaries); use `build-from-source` before then. Since v0.3.0 the input names follow the commands: `tools` (the binary list) is gone, `issues-check-args`, `repo-sync-args` and `project-sync-args` became `issues-args`, `repo-args` and `project-args`, and `project-sync-args: '--dry-run'` is now `check-project: 'true'`. Since v0.4.0 `check-project` and `sync-project` are `check-project-cards` and `sync-project-cards`; the old names fail the action, naming the new input.

`sync-project-cards` writes. Moving cards in a GitHub Project (v2) needs a personal access token or GitHub App token with project write access passed as `github-token`; the default `github.token` cannot write Projects v2. `tools project cards` fails when no project number is configured (`[github.project]` in `tools.toml` or `--project`), so leave `check-project-cards` and `sync-project-cards` off in repositories without a project.

```yaml
      - name: Sync Project Status
        uses: jaoppb/tools@v0.4.0
        with:
          config-path: 'config/tools.toml'
          sync-project-cards: 'true'
          github-token: ${{ secrets.PROJECT_TOKEN }}
```

To only install the binary, without running a command, use `jaoppb/tools/actions/setup@<ref>` (inputs `version`, `install-dir`, `repo`, `build-from-source`, `github-token`, `cache`); the root action and `actions/release-tag` run its install scripts.

### Binary Releases & Installation Script

Pre-compiled binaries for Linux (`x86_64`, `aarch64`), macOS (`x86_64`, `apple-silicon`), and Windows (`x86_64`) are published with SHA256 checksums on [GitHub Releases](https://github.com/jaoppb/tools/releases).

Install directly via curl:

```bash
curl -sSL https://raw.githubusercontent.com/jaoppb/tools/main/actions/setup/install-tools.sh | bash
```

Or install a specific version, or build the checked-out source:

```bash
TOOLS_VERSION=v0.2.0 ./actions/setup/install-tools.sh
FROM_SOURCE=true ./actions/setup/install-tools.sh
```

### Nix Flake Packages

The `tools` binary is the flake's default package in [`flake.nix`](flake.nix):

```bash
# Run directly without local installation
nix run github:jaoppb/tools -- issues check
nix run github:jaoppb/tools -- repo check
nix run github:jaoppb/tools -- project cards check

# Enter development shell with all utilities
nix develop github:jaoppb/tools
```

---

## Contributing & Guidelines

For detailed contribution instructions, branch naming conventions, commit formats, pull request standards, and multi-repo onboarding guides, please refer to:

- [CONTRIBUTING.md](CONTRIBUTING.md) — Contributor onboarding, branch/commit naming, PR policy, and setup.
- [AGENTS.md](AGENTS.md) — Canonical rules for human and agent workflows in this repository.
- [docs/multi-repo-onboarding.md](docs/multi-repo-onboarding.md) — Multi-repository and organization-wide setup guide.
