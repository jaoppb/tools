# Multi-Repository Organization Onboarding Guide

This guide walks through standardizing and onboarding an entire GitHub organization (e.g. `gatuno-manga` with repositories such as `web`, `api`, `app`, `infra`) to `tools`.

Already onboarded on an older release? Follow the [migration guides](migrations/) (`docs/migrations/<version>.md`, e.g. [v0.2.0](migrations/v0.2.0.md), [v0.3.0](migrations/v0.3.0.md), [v0.3.1](migrations/v0.3.1.md), [v0.4.0](migrations/v0.4.0.md), [v0.5.0](migrations/v0.5.0.md), [v0.5.1](migrations/v0.5.1.md), [v0.6.0](migrations/v0.6.0.md), [v0.7.0](migrations/v0.7.0.md), [v0.7.1](migrations/v0.7.1.md), [v0.8.0](migrations/v0.8.0.md), [v0.8.1](migrations/v0.8.1.md), then [v0.8.2](migrations/v0.8.2.md)) in order.

---

## 1. Overview & Architecture

Adopting `tools` across a multi-repository organization establishes consistent quality gates, PR merge standards, issue taxonomy, and milestone tracking across all repositories.

The onboarding workflow consists of two core phases:
1. **Declarative Repository Provisioning (`tools repo`)**: Reconciles GitHub repository merge settings, labels (`type:*`, `area:*`), and milestones to match `tools.toml`.
2. **Issue Taxonomy Migration (`tools issues migrate`)**: Audits existing unstandardized issues and migrates legacy labels (e.g., `bug`, `enhancement`, `documentation`) into canonical `type:*` and `area:*` labels in bulk.

---

## 2. Declarative Organization Configuration (`tools.toml`)

All repository settings, labels, and issue migration rules are configured declaratively in `tools.toml`:

```toml
[github.repository]
owner = "gatuno-manga"
name = "tools"

# Multi-repository organization targets
[github]
repositories = [
    "web",
    "api",
    "app",
    "infra",
]

[github.repository.settings]
allow_merge_commit = true
allow_squash_merge = false
allow_rebase_merge = false
delete_branch_on_merge = true
merge_commit_title = "PR_TITLE"
merge_commit_message = "PR_BODY"

[github.labels]
unmanaged = "warn"                # labels on GitHub that are not declared: ignore | warn | error | prune
deprecated = [
    "bug",
    "enhancement",
    "documentation",
    "duplicate",
    "good first issue",
    "help wanted",
    "invalid",
    "question",
    "wontfix",
]
items = [
    { name = "type:feat", color = "1d76db", description = "New behaviour or capability" },
    { name = "type:fix", color = "d73a4a", description = "Something is broken" },
    { name = "type:chore", color = "8b949e", description = "Tooling, CI, housekeeping, dependencies" },
    { name = "type:docs", color = "0075ca", description = "Documentation, guides, specifications" },
    { name = "type:refactor", color = "5319e7", description = "Restructure without changing behaviour" },
    { name = "type:spike", color = "fbca04", description = "Time-boxed research that answers a question" },
    { name = "area:web", color = "2ea44f", description = "Frontend web application" },
    { name = "area:api", color = "0e8a16", description = "Backend API services" },
    { name = "area:app", color = "5319e7", description = "Mobile client applications" },
    { name = "area:infra", color = "0075ca", description = "Infrastructure and deployments" },
]

# Legacy label migrations mapping legacy names to canonical labels.
# There are no built-in defaults: only the mappings declared here are applied.
[github.labels.migrations]
bug = "type:fix"
fix = "type:fix"
enhancement = "type:feat"
feature = "type:feat"
documentation = "type:docs"
chore = "type:chore"
refactor = "type:refactor"
spike = "type:spike"
ui = "area:web"
backend = "area:api"

[github.milestones]
unmanaged = "error"              # the default: an undeclared milestone fails `repo check`
items = [
    { title = "v0.1.0", description = "Initial milestone", state = "open" },
    { title = "v0.2.0", description = "Next milestone", state = "open" },
]

# Standalone issues (no parent, no Project membership). Use "builtin:cosmo" for epic/story/task.
[workflow]
extends = "builtin:tools"

[workflow.params]
area_prefix = ["area:"]          # a list; the default, shown for reference
```

### The `[workflow]` block

`tools project cards check|sync` and `tools issues check` need a `[workflow]` block; `extends` picks `builtin:tools` (standalone issues: type, area, milestone, no open blockers) or `builtin:cosmo` (epic/story/task, parent waits, Priority and Effort required). `[workflow.params]` overrides the vocabulary of the preset (`area_prefix` is a list, `milestone_format` is `semver`, `any` or a regular expression) without shadowing a rule. The issue audit runs the `[[workflow.audit]]` rules of the preset and of the file.

Both presets start work by themselves: an open card whose Ready gate holds moves to In progress when the issue has an assignee, a branch linked through GitHub's development links, or a branch named exactly `<type>/<issue>` (`feat/238` for a `type:feat` issue #238), by the rule `started` (after `pull-request-open`, before `gate-holds`, so a blocked or untriaged card stays in Backlog). `start_signals = ["assignee", "branch"]` under `[workflow.params]` is the opt-out: `["branch"]` ignores assignees and `[]` switches the rule off. Nothing moves a card back when the signal disappears. Listing branches needs a token with contents read, and costs one request per 100 branches per repository on each run.

An unscheduled milestone (for example `Backlog`) next to the semver releases is declared with `backlog_milestone = "Backlog"` under `[workflow.params]` (unset by default): `unreadable-milestone` and `invalid-milestone-format` accept that one title and keep checking every other milestone. The backlog ranks after every release, so `blocks-earlier-release` flags a release issue blocked by a backlog issue and `parent-earlier-release` (`builtin:cosmo`) a backlog child under a release parent; the reverse and backlog-to-backlog are never flagged. In your own rules, `release_after(a, b, params.backlog_milestone)` applies the same order. `tools issues ready --milestone Backlog` lists its startable issues like any milestone.

A `tools.toml` written for an earlier release (`[github.project.status_mapping]`, `[github.issues.rules]`) is converted in place:

```bash
tools config check               # lists what is pending; exit 1 until migrated
tools config migrate --dry-run   # prints the migrated file
tools config migrate             # writes it; comments are kept, a second run changes nothing
```

`membership = false` together with `parent = false` selects `builtin:tools`, otherwise `builtin:cosmo`; `area_prefixes` and `milestone_format` become params; with `priority` or `effort` off (the old default) a `triaged` fact is written that keeps the relaxed gate, because `builtin:cosmo` alone requires both. Every toggle that was `false` becomes a `[[workflow.audit]]` shadow with `when = 'false'` for the preset rules it switched (`priority`/`effort` off shadow the `builtin:cosmo` triage gaps), and `[github.issues.rules]` is removed. A `status_mapping` that renames board columns cannot be migrated: rename the columns on the board to the `statuses` names.

### Project settings

A GitHub Project (v2) belongs to the owner, so `[github.project]` is declared once (no `[github.overrides.<repo>]` overlay) and `tools project settings check|sync` reconciles it once per run. `tools project cards check|sync` moves the cards on the same Project.

```toml
[github.project]
number = 10                      # absent until `tools project create` has made the Project and written it here
title = "Tools"                  # sync renames the Project; required by `tools project create`
visibility = "public"            # public or private; set by create, drift in check, fixed by sync (undeclared: GitHub's value is kept)
unmanaged = "warn"               # undeclared custom fields and options: ignore, warn (default), error or prune
deprecated = ["Old field"]       # custom fields sync deletes, with their values on every card
renames = { "Points" = "Effort" }  # field renames, old name -> declared name

[[github.project.fields]]
name = "Status"                  # the board columns; options must hold every column of [workflow].statuses
kind = "single_select"           # text, number, date, single_select, multi_select or iteration
renames = { "Todo" = "Backlog" } # option renames keep the option id, so cards keep their value
deprecated = ["Icebox"]          # options sync removes (cleared on every card)
options = ["Backlog", "Ready", { name = "In progress", color = "yellow", description = "Being worked on" }, "In review", "Done"]

[[github.project.fields]]
name = "Effort"
kind = "number"

[[github.project.fields]]
name = "Sprint"
kind = "iteration"
start_date = "2026-01-05"        # optional, with duration (days); the iterations themselves are GitHub's
duration = 14

[[github.project.views]]         # created by sync when missing; never updated or deleted
name = "Board"
layout = "board"                 # board, table or roadmap
filter = "is:open"               # each key below is compared only when declared
visible_fields = ["Title", "Status", "Effort"]   # field names (not on a roadmap)
sort_by = [["Effort", "desc"]]   # [field, "asc" | "desc"], in order
group_by = "Milestone"
vertical_group_by = "Status"     # board columns; a created board defaults to Status

[[github.project.workflows]]     # read-only: the built-in workflows, compared by enabled state
name = "Item closed"
enabled = true
```

- **Creating the Project.** GitHub assigns the number, so a new repository declares `[github.project]` with a `title` and no `number`, and runs `tools project create` (`--dry-run` prints the plan and writes nothing). It creates the Project under `[github.repository].owner` (a user or an organization), writes `number = N` as the first key of `[github.project]` in `tools.toml` (comments and the rest of the file untouched; if that write fails the Project exists, so the error prints the number to add by hand), then reconciles the new Project like `settings sync` (fields, options, links, views; a manual step exits 1). It refuses, with exit 2, when `[github.project]` already has a `number` and when the owner already has a Project with that title (the error names its number: set it, or change the title); it never adopts an existing Project. Until the number is there, `settings check|sync` and `cards` exit 2 and name `tools project create`.
- **Linked repositories.** The repositories the run targets (`[github.repository]`, `[github].repositories` or `--repo`) must be linked to the Project; `sync` links a missing one. A linked repository outside the targets is a warning and is never unlinked.
- **Fields and options.** `sync` creates a missing field, renames (through `renames`) and updates a field in place, and writes a select field's whole option list in the declared order, undeclared options kept after the declared ones; an option keeps its id, so the cards keep their value. A declared `color` or `description` is compared; an undeclared one keeps GitHub's (a new option is gray with no description). GitHub's own fields (Title, Assignees, Labels, Status, ...) are never reported or deleted. A field whose kind differs on GitHub cannot be changed: it is a manual step.
- **Removal.** `deprecated` fields and options are removed by `sync`; undeclared ones only under `unmanaged = "prune"`. Removing an option or a field clears it on every card, and the line says so.
- **Views.** `sync` creates a declared view that is missing, through the REST API (`X-GitHub-Api-Version: 2026-03-10`), with its fields resolved to their ids; a board without `vertical_group_by` gets `Status` as its columns. GitHub cannot update or delete a view, so a declared part that differs on an existing view (layout, filter, visible fields, sort, grouping) is printed as `manual: ...`. Undeclared views are ignored. A view naming a field that is neither on the Project nor declared fails before any write.
- **Workflows.** The built-in workflows have no write API: a missing one, or one in the other state, is printed as `manual: ...`.
- **Exit codes.** `check` exits 1 on any drift, manual step or undeclared item at `error` (warnings alone exit 0); `sync` writes the title, links, fields and missing views, then exits 1 while a manual step or an undeclared item at `error` remains. A Project that does not exist, or that the token cannot read, exits 2: create it, then rerun.
- **Load-time checks.** When `Status` is declared it is a `single_select` whose options include every board column of `[workflow].statuses` (the `column` alias when one is set); extra options such as `Triage` are fine. Once any field is declared, `Status` and every `issue.fields.<Name>` the workflow reads (the `builtin:cosmo` facts read `Priority` and `Effort`) must be declared, and `Priority` must be a `single_select` and `Effort` a `number`, as the engine reads them.

Reading a private user Project needs a token with project access; the default `github.token` of Actions cannot read one, and `tools issues check` reads the Project for card membership once `number` is set.

### The `[release]` block

`tools release` reads the repository's version from the manifest `[release.version]` names: a preset (`builtin:cargo`, `builtin:npm`, `builtin:pnpm`, `builtin:yarn`) whose `file`, `format`, `key` and `lock` can each be overridden, or those fields declared without a preset. `tag_prefix` (default `v`) maps version `1.2.3` to tag `v1.2.3`. Only release versions are tagged: `X.Y.Z`, and the release candidate `X.Y.Z-rc.N` (`N` at least 1, no leading zero), released as a pre-release; any other pre-release such as `1.2.3-beta.1` never is. Without the table, `tools release` exits 2. The [README](../README.md#release-release) lists every preset and key.

```toml
[release.version]
source = "builtin:npm"
file = "web/package.json"        # override: the manifest is not at the root
```

```bash
tools release check              # version, tag, and whether origin has the tag
tools release check --tag v1.2.3 # exit 1 unless v1.2.3 is the release tag of the version
tools release tag push <before> <after>  # tag <after> when the push changed the version
tools release tag dispatch <tag> [<ref>] # recovery: create <tag> at <ref> (default HEAD), or release it as it is
```

`tools release tag` never moves a tag. `push` tags only when the version at `<after>` differs from the one at `<before>`, so a later manifest change that keeps the version never tags, even when the tag is missing; a push it cannot compare (`<before>` all zeros or unknown) warns and tags nothing. `dispatch` checks the version at `<ref>` before creating a missing tag, and releases an existing one as it is (a given `<ref>` must be its commit). The tag is annotated, by `github-actions[bot]` inside GitHub Actions and by your git identity elsewhere. When a release should run it outputs `tag` and `prerelease` (`true` for a release candidate); `--dry-run` decides and reports without tagging or outputs. Exit 1 is a refusal (malformed tag, version mismatch, a tag that would move, an unresolvable ref), exit 2 a run that cannot complete. See [Release tagging](#release-tagging-jaoppbtoolsactionsrelease-tag) for the workflow.

### Per-Repository Overrides

Subsystem-specific labels and milestones go in `[github.overrides.<repo>.labels]` and `[github.overrides.<repo>.milestones]`. `tools repo` resolves the shared declarations plus the overlay of each target repository; repositories without an overlay get the shared declarations only, and overlays of repositories that are not targeted are ignored.

```toml
[github.overrides.web.labels]
unmanaged = "error"              # overrides the shared value; omit to inherit it
deprecated = ["accessibility"]   # unioned with the shared list
items = [
    { name = "area:ssr", color = "2ea44f", description = "Server-side rendering" },
    { name = "type:feat", color = "00ff00", description = "Web-specific feature color" }, # same name: replaces the shared item
]

[github.overrides.web.labels.renames]
"old-name" = "area:ssr"          # merged with shared renames; overlay wins on conflict

[github.overrides.infra.milestones]
items = [{ title = "v1.0.0", description = "Infra GA", state = "open" }]
```

Merge rules: `items` override by key (`name` for labels, `title` for milestones) and otherwise append; `deprecated` is a union; `renames` and label `migrations` are merged key by key; `unmanaged` replaces the shared value only when set. The shared section is optional: a repository may declare its labels or milestones only through its overlay. `issues-check --migrate` reads only `migrations`: there is no built-in map, `renames` (which rename the label itself) are not applied to issues, and with no configuration found nothing is remapped. A key not recognised inside an overlay (for example a misspelled `unmanged`) is a configuration error, but an overlay keyed by a repository that is not targeted is ignored.

---

## 3. Provisioning Repositories (`tools repo`)

The `just` recipes below run from a checkout of this repository inside its flake devShell (`nix develop`, or `nix develop -c just <recipe>` for one command); outside it they fail. The installed `tools` binary and `nix run github:jaoppb/tools` need no devShell.

### Step 3.1: Check Configuration Drift
Run an audit across all configured repositories without modifying remote state:

```bash
just repo-check
# or with an organization override:
cargo run -q -p tools -- repo check --org gatuno-manga
```

### Undeclared labels and milestones

`tools.toml` is the source of truth, so a label or milestone that exists on GitHub but is not declared in `items` is drift: declare it, or list it under `deprecated` to have it removed. What `tools repo` does about it is set per kind with `unmanaged`, on `[github.labels]`, `[github.milestones]` and in an overlay:

| `unmanaged` | `check` | `sync` |
|-------------|---------|--------|
| `ignore` | says nothing | says nothing |
| `warn` (labels' default) | names each item, exit 0 | names each item, exit 0 |
| `error` (milestones' default) | names each item, exit 1 | applies everything else, names each item, then exits 1 |
| `prune` | reports the deletion as drift, exit 1 | deletes the item |

Each reported item is named with its fix, for example `milestone 'v0.4.0' exists on GitHub but is not declared in tools.toml (error); declare it under [github.milestones].items or add it to deprecated`. Open and closed milestones are treated alike. Milestones default to `error` because they are few and always intentional; labels default to `warn` because collaborators add them by hand.

`prune_unmanaged` no longer exists. A file that still sets it fails to load with a message naming its table; replace `true` with `unmanaged = "prune"` and `false` with `unmanaged = "warn"`.

### Step 3.2: Preview Reconciliation
**Migrating a label taxonomy.** `repo sync` refuses to delete a deprecated (or pruned) label while issues or pull requests, open or closed, still carry it: it lists the label with its count, applies everything else and exits 1. The order is therefore (1) `tools repo labels sync --no-delete` creates the new labels and deletes nothing (any sub-noun `sync` and bare `repo sync` accept `--no-delete`), (2) `tools issues migrate` rewrites the labels of every issue and pull request, open, closed and merged, (3) a plain `tools repo labels sync` deletes the now unused deprecated labels. Because the guard counts closed items too, nothing loses a label without its replacement; on a large history `migrate` writes one request per item and, when GitHub rate-limits it, stops and reports how many items it already rewrote: run it again to resume (a rewritten item needs no second write).

`repo check` is the preview: it reports every addition, update or removal that `repo sync` would make (exit code 1 when there is any, and for an undeclared item whose `unmanaged` is `error`) and writes nothing. Run it as in Step 3.1.

### Step 3.3: Apply Provisioning Across All Repositories
Reconcile settings, labels, milestones and rulesets across all member repositories:

```bash
just repo-bootstrap
# or targeting a specific organization:
just org-sync gatuno-manga
```

You can also narrow synchronization to one resource with its sub-noun, `tools repo <settings|labels|milestones|rulesets> check|sync` (the v0.3 `--settings`, `--labels`, `--milestones` and `--rulesets` flags exit 2 naming it):
- `just repo-settings-sync` — Repository merge settings only
- `just repo-labels-sync` — Label taxonomy only
- `just repo-milestones-sync` — Milestones only
- `just repo-rulesets-sync` — Rulesets only

---

## 4. Migrating Legacy Issues (`tools issues migrate`)

Once labels and settings are provisioned, legacy issues must be migrated to comply with the rule that every issue has exactly one `type:*` label and at least one `area:*` label.

### Step 4.1: Preview the Migration
`issues check` audits the issues and ends with the label conversions `issues migrate` would write; it never writes:

```bash
just issues-check
# or via cargo:
cargo run -q -p tools -- issues check
```

Example preview output:
```text
Label migration plan (3 items to update):
  web#12: -bug +type:fix +area:web
  api#4: -enhancement +type:feat +area:api
  infra#8: -documentation +type:docs +area:infra
Run `tools issues migrate` to execute these changes.
```

### Step 4.2: Issues Lacking Area or Type Labels
`issues migrate` only applies the configured label renames; it never invents a label. Issues that still lack a type or area after migration are reported by `tools issues check`; label them by hand (or with `gh issue edit --add-label`).

### Step 4.3: Apply Migrations
`issues migrate` always writes. Execute the migrations directly against the GitHub REST API:

```bash
just issues-migrate
# or via cargo:
cargo run -q -p tools -- issues migrate
```

Once complete, run the audit to verify all issues satisfy workflow rules:

```bash
just issues-check
```

---

## 5. Ongoing CI/CD Enforcement

To prevent configuration drift, incorporate validation into repository CI workflows and Git pre-push hooks:

### Lefthook Git Hooks
Run `just setup` locally to configure hooks:
- **`pre-commit`**: Validates code formatting and clippy lints.
- **`pre-push`**: Validates workspace checks (`just check`) and issue taxonomy (`just issues-check`).

### Composite GitHub Action (`jaoppb/tools`)
The recommended way to enforce repository and issue compliance across external repositories is using the official composite action `jaoppb/tools`. It downloads pre-compiled release binaries with SHA256 verification and automatic runner caching—avoiding full monorepo checkout or Cargo compilation overhead.

#### Option A: Automated Compliance Checks
Use built-in flags (`check-issues`, `check-repo`) to run audits directly within the action:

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
          version: 'latest' # or pin to a specific release tag such as 'v0.2.0'
          check-issues: 'true'
          check-repo: 'true'
          github-token: ${{ secrets.GITHUB_TOKEN }}
```

#### Option B: Setup CLI on PATH
Install tools onto `$GITHUB_PATH` and invoke them with custom arguments in downstream steps:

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

      - name: Setup Tools CLI
        uses: jaoppb/tools@v0.2.0
        with:
          version: 'latest'
          github-token: ${{ secrets.GITHUB_TOKEN }}

      - name: Verify Repository Settings Drift
        run: tools repo check

      - name: Verify Issue Workflow Rules
        run: tools issues check
        env:
          GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}
```

#### Action Inputs Reference

| Input | Description | Default |
|-------|-------------|---------|
| `version` | Release version tag to install (e.g. `v0.2.0` or `latest`) | `latest` |
| `install-dir` | Target directory where the binary is placed | `${{ runner.temp }}/tools-bin` |
| `github-token` | GitHub token for API requests and issue auditing | `${{ github.token }}` |
| `cache` | Enable cross-run caching of the downloaded binary | `true` |
| `build-from-source` | Build `tools` with cargo from the action's checkout instead of downloading a release | `false` |
| `config-path` | `tools.toml` passed as `--config` to every command the action runs | `""` |
| `check-issues` | Run `tools issues check` immediately after install | `false` |
| `check-repo` | Run `tools repo check` immediately after install | `false` |
| `check-project-cards` | Run `tools project cards check` immediately after install (was `check-project`, which now fails the action) | `false` |
| `sync-project-cards` | Run `tools project cards sync` (writes) immediately after install (was `sync-project`, which now fails the action) | `false` |
| `issues-args` | Extra CLI flags passed to `tools issues check` | `""` |
| `repo-args` | Extra CLI flags passed to `tools repo check` | `""` |
| `project-args` | Extra CLI flags passed to `tools project cards check` and `tools project cards sync` | `""` |

### Install only (`jaoppb/tools/actions/setup`)

`jaoppb/tools/actions/setup@<ref>` installs `tools` and puts it on `PATH`, without running a command. It takes `version`, `install-dir`, `repo`, `build-from-source`, `github-token` and `cache` as above and outputs `installed-version` and `tools-dir`. The root action `jaoppb/tools` and `actions/release-tag` run the same install scripts (`actions/setup/install-tools.sh`, `actions/setup/verify-version.sh`), so the three install identically; use `actions/setup` when you only need the binary.

```yaml
      - name: Setup Tools CLI
        uses: jaoppb/tools/actions/setup@v0.4.0
        with:
          version: 'v0.4.0'
      - run: tools repo check
```

### Shared repository & ruleset audit (`jaoppb/tools/.github/workflows/audit-repo.yml`)

`GITHUB_TOKEN` cannot read ruleset `bypass_actors` (GitHub returns them only to a caller with write access to the ruleset) and may not read all settings on private repositories. Instead of copying a custom workflow into every repository, call the shared reusable workflow `.github/workflows/audit-repo.yml`:

- **On a push to the default branch**: it enters the `repo-audit` environment, verifies `AUDIT_APP_CLIENT_ID` and `AUDIT_APP_PRIVATE_KEY` are non-empty, mints a short-lived GitHub App token scoped to the calling repository, and runs `tools repo check` (settings, labels, milestones, rulesets).
- **On any other event** (pull requests including forks, `workflow_dispatch`, `schedule`, `merge_group`, pushes to non-default branches): it never references `repo-audit`, uses `GITHUB_TOKEN`, runs `tools repo check --skip settings --skip rulesets`, and prints a notice.

Setup in a consumer repository. From a checkout of `jaoppb/tools`, `nix develop -c just audit-app OWNER/REPO` does steps 1–3: it opens a local page that creates `<repo>-repo-audit` from a GitHub App manifest, creates `repo-audit` limited to the default branch if it is missing (and refuses one with other rules), stores both secrets without printing them, and waits until you install the App. By hand:

1. **Create a dedicated GitHub App** (recommended: one App per repository for a smaller blast radius and independent key rotation; one shared App installed across an organization's repositories is also supported). Grant it **Repository permissions**:
   - **Administration**: Read and write (required so GitHub returns `bypass_actors` on rulesets)
   - **Metadata**: Read-only
   Install the App on the target repository.
2. **Create the `repo-audit` environment** in the repository's Settings → Environments, and restrict **Deployment branches and tags** to the default branch (`main`).
3. **Add environment secrets** to `repo-audit`:
   - `AUDIT_APP_CLIENT_ID`: the App's Client ID
   - `AUDIT_APP_PRIVATE_KEY`: the App's generated `.pem` private key
4. **Declare `[github.rulesets]` in `tools.toml`** if you previously checked rulesets with a custom script (for example `just ruleset-check`), then delete the custom script.
5. **Call the reusable workflow** pinned by a 40-character commit SHA (use `pull_request`, never `pull_request_target`). Pass the two secrets **by name**, as below: GitHub gives a called workflow its environment's secrets only when it declares them and the caller passes them, even though the caller's own values are empty. Never pass `secrets: inherit`, which hands over every secret you have. The pinned commit must include the #329 fix (the `v0.8.1` commit and earlier get empty values and fail):

```yaml
  repo-check:
    name: Audit Repository Configuration
    uses: jaoppb/tools/.github/workflows/audit-repo.yml@<40-char-commit-sha>
    with:
      config: tools.toml # optional, defaults to tools.toml
    secrets:
      AUDIT_APP_CLIENT_ID: ${{ secrets.AUDIT_APP_CLIENT_ID }}
      AUDIT_APP_PRIVATE_KEY: ${{ secrets.AUDIT_APP_PRIVATE_KEY }}
    permissions:
      contents: read
      issues: read
```

### Release tagging (`jaoppb/tools/actions/release-tag`)

`actions/release-tag` runs `tools release tag` in a workflow: tag the version when a push to the release branch bumps it, and tag or re-release by hand (`workflow_dispatch`) as recovery. The repository needs a `[release]` table. Pinned to a release tag (`@v0.4.0`, `@v0.4.0-rc.1`), the action installs that release's binary; at another ref it installs the latest release unless `version` is given. Tags pushed with `GITHUB_TOKEN` do not trigger other workflows, so call your release job from the same workflow with the `tag` output:

```yaml
name: Tag Release
on:
  push:
    branches: [main]
    paths: [package.json] # the [release.version] manifest
  workflow_dispatch:
    inputs:
      tag: { description: Release tag, required: true, type: string }
      ref: { description: Commit to tag when the tag is missing, required: false, type: string, default: '' }

permissions:
  contents: write

jobs:
  tag:
    runs-on: ubuntu-latest
    concurrency:
      group: tag-release
    outputs:
      tag: ${{ steps.tag.outputs.tag }}
      prerelease: ${{ steps.tag.outputs.prerelease }}
    steps:
      - uses: actions/checkout@v7
        with:
          fetch-depth: 0 # the push path reads the version before the push
      - id: tag
        uses: jaoppb/tools/actions/release-tag@v0.4.0
        with:
          mode: ${{ github.event_name == 'push' && 'push' || 'dispatch' }}
          tag: ${{ inputs.tag }}
          ref: ${{ inputs.ref }}

  release:
    needs: tag
    if: needs.tag.outputs.tag != ''
    uses: ./.github/workflows/release.yml # your release job; mark it a pre-release when prerelease is 'true'
    with:
      tag: ${{ needs.tag.outputs.tag }}
```

| Input | Description | Default |
|-------|-------------|---------|
| `mode` | `push` or `dispatch` (required) | |
| `before` / `after` | `push`: the commit before the push and the pushed head | `github.event.before` / `github.sha` |
| `tag` / `ref` | `dispatch`: the release tag, and the commit, branch or tag to tag when it is missing | `""` / `""` (HEAD) |
| `dry-run` | Decide and report without tagging; the outputs stay empty | `false` |
| `config-path` | `tools.toml` passed as `--config` | `""` |
| `version` | tools release to install | this action's ref when it is a release tag, else `latest` |
| `build-from-source` | Build `tools` with cargo from the action's checkout | `false` |
| `install-dir`, `repo`, `github-token` | As for the setup action | |

Outputs: `tag` (empty when nothing should be released) and `prerelease` (`true` for an `X.Y.Z-rc.N` tag). The binary is also put on `PATH`. This repository's `tag-release.yml` uses the action with `build-from-source`, and CI runs it in `dry-run` on every pull request.

### Release notes and the release page (`tools release notes`)

A release page resolves a relative link of the notes against `/<owner>/<repo>/releases/tag/`, so `[guide](docs/migrations/v0.4.0.md)` that works in `CHANGELOG.md` breaks there. `tools release notes <tag>` prints the `## [<version>]` section of the changelog (`--changelog`, else `[release.changelog] file`) with those links made absolute at the tag, to standard output or `--output`; the repository comes from the global `--owner` and `--repo` (a repository name), each one not given taken from `$GITHUB_REPOSITORY`, else the `origin` remote. A missing or empty section exits 1, and a link to a path missing at the tag is a warning. A release candidate (`vX.Y.Z-rc.N`) uses its own `## [X.Y.Z-rc.N]` section, which `tools release bump` writes.

A release job then needs the notes and one `gh release create`; a release candidate must be a pre-release and never the "latest" release:

```yaml
- name: Write the release notes
  run: tools release notes "${TAG}" --output "${RUNNER_TEMP}/release-notes.md"
- name: Create the release
  env:
    GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}
    TAG: ${{ needs.tag.outputs.tag }}
    PRERELEASE: ${{ needs.tag.outputs.prerelease }} # from actions/release-tag
  run: |
    if [ "${PRERELEASE}" = true ]; then flags=(--prerelease --latest=false); else flags=(--latest); fi
    gh release create "${TAG}" --verify-tag --title "${TAG}" --notes-file "${RUNNER_TEMP}/release-notes.md" "${flags[@]}"
```

This repository's `release.yml` does exactly that (after `tools release check --tag`), and also runs on pushed `vX.Y.Z-rc.N` tags.

### Nix Flake Execution
For environments using Nix, the binary can be executed directly without local installation:

```bash
# Audit issue workflow rules
nix run github:jaoppb/tools -- issues check

# Audit repository drift
nix run github:jaoppb/tools -- repo check
```

### Standalone Script & Cargo Fallback
You can also install the binary directly via the installation script:

```bash
curl -sSL https://raw.githubusercontent.com/jaoppb/tools/main/actions/setup/install-tools.sh | bash
```

Or build from source using Cargo (requires a Rust toolchain):

```bash
cargo install --git https://github.com/jaoppb/tools tools

# A partial build carries only the groups you name
cargo install --git https://github.com/jaoppb/tools tools --no-default-features --features repo
```
