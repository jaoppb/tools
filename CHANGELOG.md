# Changelog

All notable changes to this project are documented in this file. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows [Semantic Versioning](https://semver.org/).

Every pull request that changes config, the CLI, the action, the release flow or behaviour adds an entry under `Unreleased` (one bullet, ending `(#issue, #PR)`), or carries the `skip-changelog` label. `just bump-version` moves `Unreleased` under the new version heading, and the Release workflow publishes that section as the GitHub release notes. Each version section links its migration guide, `docs/migrations/<version>.md`.

## [Unreleased]

## [0.8.2] - 2027-01-02

> **Migration guide:** [v0.8.1 → v0.8.2](docs/migrations/v0.8.2.md).

### Breaking

- Callers of `.github/workflows/audit-repo.yml` must re-pin it and pass `AUDIT_APP_CLIENT_ID` and `AUDIT_APP_PRIVATE_KEY` by name under `secrets:`; without that the full audit gets empty values (see [the migration note](docs/migrations/v0.8.2.md#shared-audit-workflow-secrets-329)) (#329, #330)

### Added

- `just audit-app OWNER/REPO` creates a repository's audit GitHub App from a manifest, stores its secrets in `repo-audit` and verifies the installation (#329, #330)

### Changed

- The root action, `actions/setup` and `actions/release-tag` use `actions/cache@v6`, which needs a node24-capable runner (#329, #330)
- This repository enables `[actions] latest_major` and runs `just actions-check` in CI; its workflows moved to the latest action majors (#329, #330)

### Fixed

- The shared audit workflow declares the App secrets so that they reach its `repo-audit` job, and mints the App token with `actions/create-github-app-token` v3.5.0, which accepts `client-id` (#329, #330)

## [0.8.1] - 2026-12-30

> **Migration guide:** [v0.8.0 → v0.8.1](docs/migrations/v0.8.1.md).

### Fixed

- `tools agents spawn --scratch` refuses, before creating anything, a directory `cleanup` would keep, and `cleanup` accepts directories inside `/tmp`, its `TMPDIR` or the one `spawn` saw, so a different `TMPDIR` (as under `nix develop`) no longer leaves scratch behind (#320, #322)
- `tools agents spawn` creates the worktree and branch in the repository of the current directory, not in the one of the focused Herdr workspace (#321, #323)

## [0.8.0] - 2026-12-30

> **Migration guide:** [v0.7.1 → v0.8.0](docs/migrations/v0.8.0.md).

### Added

- `[[design.constraints]]` CEL assertions over numeric design tokens in `tools design check`, reporting `design/constraint-violated` and `design/constraint-unknown-token` with per-`(platform, theme)` `differs` evaluation and `[design.severity]` support (#235)
- Jetpack Compose design lint adapter (`packages/design-lints-compose/`, detekt 2.x rule set `design`) checking `no-raw-color`, `no-inline-text-style`, `tap-target-min`, `atoms-location`, `missing-semantics`, `no-pure-surface`, and `min-body-font-size` against `rules.json` with K2 type resolution, delivered via Gradle git source dependency (#234)
- `tools agents` (cargo feature `agents`, on by default) coordinates agents running in Herdr: `report`, `go` and `hold` send tagged messages that are never typed into an open dialog, `spawn` creates a worktree, starts an agent, confirms a recognised trust prompt unless `--no-confirm-trust`, and sends the brief, and `status` shows the run from the state file, Herdr and GitHub (#305, #307)
- `tools agents finish`, `pr check`, `pr merge`, `cleanup` and `overlap` take a task's work from a pushed branch to a removed worktree: `finish` pushes, opens or updates the pull request and sends `[DONE]`; `pr merge` merges only a clean pull request at its verified head; `cleanup` deletes only what is proven on the base or merged; `spawn --scratch` records a directory for `cleanup` to delete (#306, #308)
- `tools design generate [--platform <name>]` renders platform theme files deterministically from the DTCG token file via `[[design.platforms.<name>.outputs]]` MiniJinja templates (`$extensions` pass-through, `resolved` `differs` overrides, `missing` omitted, repo-root/`.git/` path confinement, atomic render-all-then-write), and `tools design check` reports `design/generated-stale` on missing or differing outputs (#232)
- `tools design generate` adds the built-in `emitter = "compose"` output for Material 3 `ColorScheme`s (36 roles), `Typography` (15 slots), and `radius`/`spacing` `Dp` constants with `package`, `typography_name`, and `color_schemes` configuration, plus `design/emitter-target-unknown` and `design/emitter-target-unhandled` checks (#298)
- `tools design check` adds platform-neutral `lint_files` and opt-in `[design.platforms.<name>.extract]` (`css-custom-properties` and `pattern` extractors with colour normalisation, per-theme `target`/value verification, repo-root path confinement, and load-time validation) (#217)
- Shared reusable repository and ruleset audit workflow (`.github/workflows/audit-repo.yml`) for consumer repositories: runs the full `tools repo check` with a `repo-audit` environment GitHub App token on default-branch pushes and falls back to `GITHUB_TOKEN` with `--skip settings --skip rulesets` and a notice on pull requests and other events (#289)

### Changed

- `flate2`, `object` and `tar` are built only with the `release` feature (still included in `default`) (#291)

## [0.7.1] - 2026-12-22

> **Migration guide:** [v0.7.0 → v0.7.1](docs/migrations/v0.7.1.md).

### Added

- `tools repo check --skip <entity>` (repeatable: `settings`, `labels`, `milestones`, `rulesets`) leaves that part of the configuration out of the audit, for a token that cannot read it, and names what was skipped (#285, #288)

### Fixed

- `tools repo sync` no longer reports success for settings GitHub accepted but did not apply: the reply to the write, and a re-read after the other writes, are compared with `tools.toml`, and any setting that did not take effect is named and makes `sync` exit 1 after applying the rest (#286, #290)
- `tools repo check` no longer reports "in sync" for values its token cannot read: the merge settings are read through GraphQL and any that GitHub withholds make `check` and `sync` exit 2 naming them (before any write), withheld ruleset `bypass_actors` are compared by their number instead of read as none (#285, #288)
- `tools repo check` (and `repo milestones check`) no longer fails on a final bump pull request: the `<tag prefix>X.Y.Z` milestone of the checkout's version, declared closed and still open on GitHub, passes with a notice while nothing but the release's bump issue is open in it; with `[[release.bump.pins]]`, the pins pull request now carries `Closes #<issue>` and the bump says `Refs`, so the issue no longer closes before the release's last step (#284, #287)

## [0.7.0] - 2026-12-22

> **Migration guide:** [v0.6.0 → v0.7.0](docs/migrations/v0.7.0.md).

### Added

- `[release.package] static` also accepts a target pattern or an array of them (`static = ["*-linux-musl"]`): `tools release package` runs the static ELF check only for matching targets and archives the others without it; `true` and `false` keep their meaning (#243, #265)
- `[workflow.params] backlog_milestone` (unset by default) in `builtin:tools` and `builtin:cosmo` declares one unscheduled milestone such as `Backlog` next to the semver releases: `unreadable-milestone` and `invalid-milestone-format` accept it, and `release_after(a, b, backlog)` takes an optional third argument so the backlog ranks after every release (`blocks-earlier-release` flags a release issue blocked by a backlog issue, `parent-earlier-release` a backlog child under a release parent) (#236, #266)
- `[github.rulesets]` declares tag rulesets: `target = "tag"` loads with tag patterns in `include`/`exclude`, the `creation` and `update` rules are modeled (on branch and tag rulesets, authoritative like `deletion`), `pull_request` and `required_status_checks` on a tag ruleset fail to load, and `tools repo check|sync` reconcile tag rulesets like branch ones (#242, #267)
- `builtin:tools` and `builtin:cosmo` move an open card whose Ready gate holds to In progress when it has an assignee or a linked branch (the new `started` rule, after `pull-request-open` and before `gate-holds`); the fact schema gains `issue.assignees`, `issue.linked_branches` and `repo.branches` (`repo` is now an object, a bare `repo` stays its name), `[workflow.params] start_signals` narrows or switches the rule off, and `project cards check --explain <n>` names it (#238, #270)
- `tools release bump` of a final release closes its milestone: it sets `state = "closed"` on the `<tag prefix>X.Y.Z` item of `[github.milestones]` in the bump commit, and refuses (listing the open issues and pull requests) while the live milestone has any, when the item is missing from a declared table, or when the lookup fails; a release candidate changes nothing and only warns, and `--dry-run` runs the same check (#222, #271)

- `tools release issue <target> [--rc] [--base BRANCH] [--parent N] [--dry-run]` (and `just release-issue`) files the release's version bump issue from the new `[release.issue]` table (`labels`, `title`, `body` or `body_file`, `parent`; placeholders `{version}`, `{previous}`, `{tag}`, `{milestone}`, `{base}`): the version is read at `origin/<base>`, one issue per release is shared by its candidates and the final release, an open issue with the marker line or the exact title is reused and only completed (never edited), the `<tag prefix>X.Y.Z` milestone must exist and be open, and the board card is added; this repository declares it with `.github/release-issue.md` (#239, #272, #273)
- `tools release bump` points the declared `kind = "release"` PKGBUILDs (`[[release.arch.packages]]`) at the new version in the bump commit (`pkgver`, `pkgrel=1`; checksums stay with `arch update`; a release candidate and `-git` packages change nothing), and `tools release arch check --manifest` compares them with the version of the `[release.version]` manifest, so a gate can pin to it after a bump (#237, #276)

### Changed

- `tools release bump` ignores its own `--issue` when it checks the milestone's open items, and the `[release.bump]` templates gain `{closes}` (`Closes`, or `Refs` for a release candidate): the default pull request body of a candidate now says `Refs #<n>`, so the bump issue shared by a release and its candidates closes with the final release (#239, #272)
- `tools release bump` runs from the bump issue's own `chore/<n>` worktree (clean, at `origin/<base>`, no commits of its own) or from a detached `HEAD` at `origin/<base>`, besides the base branch, so `main` can stay checked out in another worktree; a failure rolls back to the starting point (the existing branch reset, the detached `HEAD` restored) and the printed discard hint matches it, and the dry run prints a `Start:` line. On a maintenance base `release/vX.Y` the default bump branch is now `chore/<n>-vX.Y` (an explicit `[release.bump] branch` is unchanged) (#229, #269)
- This repository declares `[[release.bump.pins]]` for `release.yml`, `tag-release.yml` and `ci.yml`, so `tools release bump` moves the workflows' `tools` version pins and `tools release check` verifies them; the "declare pins after v0.5.0" note is gone from CONTRIBUTING "Releasing" (#219, #268)
- This repository declares `[release.issue]` in `tools.toml` (`body_file = ".github/release-issue.md"`, labels `type:chore` and `area:tooling`) now that the workflow pins install a `tools` that knows the key, and CONTRIBUTING notes that a stacked pins or bump pull request is merged through the `merge-async` REST endpoint, not `gh pr merge` (#273, #279)

## [0.6.0] - 2026-12-19

> **Migration guide:** [v0.5.1 → v0.6.0](docs/migrations/v0.6.0.md).

### Added

- `tools review plan snapshot|diff` and the offline `review` cargo feature: a `review-plan/v1` snapshot of an issue body (scope, non-goals, acceptance criteria, grill decisions, dependencies, touched files) read from fixed Markdown headings, and a semantic diff that ignores prose-only edits and reports field changes, dependency edge additions and removals, and cycles (#162, #255)
- `tools review diff classify <base>..<head> [--prev <sha>] [--ledger ledger.json] [--json]`: a `review-diff/v1` classification that replaces the 20/30/50/80 line thresholds with signals read from `git diff` (file kinds by glob, added or removed `pub` items and `fn` signatures, Markdown headings, top-level config keys). Declarative CEL rules, with built-in defaults and optional `[review.kinds]`, `[review.lenses.*]` and `[review.baselines.*]` overrides in `tools.toml`, pick the baselines and lenses and, for a later round, the invalidated and newly activated lenses and the baselines to re-run; every decision names its rule and a file of unknown kind re-runs everything by an explicit rule (#163, #256)
- `tools review findings parse` and `tools review ledger init|add|dispose|brief|verdict|shift`: reviewer pipe-line output parsed into `review-finding/v1` with every malformed line, a missing verdict, `approve` with a blocking finding and `reject` with none reported as a specific error, and a `review-ledger/v1` round ledger in scratch space with the `open -> fixed|rejected|deferred` state machine (a reason is mandatory, blocker/material findings cannot be deferred), line-free finding ids, line re-mapping across the hunks of a delta, a per-lens brief that holds only that lens's findings, a computed round verdict (exit 0 approve, 1 reject) and a max-round flag (#164, #257)
- `tools review diff classify` decides four more lenses with built-in rules: `frontend` (a new `ui` file kind: `.tsx`, `.jsx`, `.vue`, `.svelte`, `.css`, `.scss`, `.html`), `seo`, `performance` and `observability`, backed by new `log_call`, `meta_tag` and `async_io` line signals; the product lenses (`product-owner`, `product-manager`) are reported in a new `prose_lenses` field of `review-diff/v1` (and the text report) as judged from prose, until a `[review.lenses.<name>]` rule makes the engine decide them. `testing` and the `code-quality` baseline treat `ui` like `code`, so their decisions do not change (#258, #259)
- `[[release.changelog.required_sections]]` in `tools.toml` (`heading`, optional `until` and `prereleases`) declares headings a release's changelog section must hold. `tools release bump <X.Y.Z>` refuses (exit 1, nothing changed, also with `--dry-run`) when the rotated section lacks one, the new `tools release changelog check <version>` is the gate for a tag job, and `tools release notes` enforces the same rule; this replaces per-repository scripts such as tyr's `release-notes-guard.sh` (#254, #260)

## [0.5.1] - 2026-12-17

> **Migration guide:** [v0.5.0 → v0.5.1](docs/migrations/v0.5.1.md).

### Fixed

- `tools release arch publish` and `tools release arch check` run `makepkg --printsrcinfo -p <file>` on the declared PKGBUILD instead of the directory's `PKGBUILD`, so two packages declared in one directory (for example `PKGBUILD` and `PKGBUILD-bin`) each get their own `.SRCINFO` and each is linted (#240, #248)
- `tools release arch update` and `tools release arch check` refuse a release package whose PKGBUILD has a `sha256sums` or `sha256sums_<arch>` array holding digests that no `sums` entry covers (an array of `SKIP` entries is exempt), instead of reporting success while `update` kept the previous release's stale digests; `update` writes nothing and exits 1, `check` exits 1. The README names when `sums` is required (#241, #249)

## [0.5.0] - 2026-12-12

> **Migration guide:** [v0.4.0 → v0.5.0](docs/migrations/v0.5.0.md).

### Added

- `tools issues ready --milestone <title>` lists the open issues of a milestone that may start now (no open sub-issue, no open blocker, no ancestor with an open blocker; a blocker in another repository counts while it is open, an unreadable one counts as open), and `tools issues ready <number>` says why one may not (exit 1). A design task, labelled `[workflow.ready].design_label` (default `type:design`, no `[workflow]` block needed), does not inherit its ancestors' blockers. The issues query also reads each issue's title, the repository of its parent and the state of its blockers (#209, #216)
- `tools architecture check` and an `architecture` cargo feature (on by default): the structural Rust checks shared by aegis and cosmo (struct field count, public fields, primitive fields and collections in modelled layers, tuple groupings, bag struct names, file size, lint exceptions and suppression comments, manifest rules) configured by an `[architecture]` table in `tools.toml`, each rule switchable with `disable`. `tools-core` gains the `architecture` feature with `adapters::architecture::check` (#151, #212)
- `[release.version]` declares `[[release.version.mirrors]]` (`file`, `format`, `key`: other TOML or JSON manifests that hold the same version) and an optional `version_code` target for an Android `versionCode` derived from the version (`major*1_000_000 + minor*10_000 + patch*100 + slot`, the slot being the rc number or 99 for the final release, so every later version gets a higher code). `tools release bump` writes both in the same commit and refuses to bump over one that is out of sync; `tools release check` (also with `--tag`) exits 1 listing every difference and outputs `version-code` (#208, #215)
- `tools release bump` also rewrites the exact versions of workspace path dependencies: every `path` + `version` entry of `[workspace.dependencies]` and of the `dependencies`, `dev-dependencies` and `build-dependencies` tables (also under `target.<cfg>`) of the root manifest and each `[workspace].members` manifest (literal paths and `dir/*`) that holds the previous release version moves to the new one, keeping its operator (`=`, `^`, `~`), comments and layout; other pins are left alone with a notice, and the rewritten manifests are committed with the bump. This lets `cargo update --workspace` succeed for crates published with `version = "=X.Y.Z"` pins. On for `builtin:cargo`, `pins = false` under `[release.version]` turns it off (#207, #211)
- `tools design check|rules|migrate` (the new `design` cargo feature, on by default) check a project's design tokens against the documents and per-screen surface files that describe them, and print the lint rule catalogue the adapters consume. A `[design]` table in `tools.toml` declares the W3C DTCG token file (`tokens`, `themes`), the `docs` and `product` files, `[design.surfaces]`, extra token `[design.groups.<name>]`, `[design.platforms.<name>]` CSS sources, the `[design.lint]` rule parameters, `[design.adapters].rules_copies` and per-finding `[design.severity]`. `check [--format text|json|sarif]` exits 1 on any error, reports each finding with an id, `file:line` and a fix hint, and fails when an adapter's checked-in copy of `tools design rules --format json` is stale; `migrate <design.json>` converts a legacy Impeccable file once. The `area:design` label is declared in `tools.toml`. See `docs/design-linter.md` (#113, #213)

- The web design lint adapter, `packages/design-lints-web/`: an ESLint plugin (JS, TS, JSX, TSX) and a Stylelint plugin configured by the checked-in `tools design rules --format json` catalogue. The catalogue gains `design/no-inline-text-style` (`[design.lint] typography_layer`), `design/missing-semantics` (a preset over `eslint-plugin-jsx-a11y`) and, behind the opt-in `[design.rules] presets = ["anti-patterns"]`, `design/no-gradient-text`, `design/no-side-stripe-border`, `design/no-bounce-easing`, `design/no-pure-surface` and `design/min-body-font-size` (`[design.lint] body_font_min`); `design/atoms-location` now covers raw widgets. An unknown preset fails the config. `just design-web-test` (Node in the devShell) runs the plugin tests in `just check`. Existing `rules.json` copies need regenerating to carry the new rules. See `docs/design-linter.md` (#115, #214)
- `[[release.bump.pins]]` (`file`, `uses`) in `tools.toml` names workflow files whose `with.version` pin of the steps running those actions (the released `tools` binary a workflow installs) follows the release. `tools release bump` commits the pins at the new tag on a second branch stacked on the bump branch with `gh stack` (which it requires up front) and opens its own pull request (output `pins-pr`), to merge once the release is published; the bump PR never touches the workflows. `tools release check` exits 1 when the pins disagree, are not release tags or are ahead of the version, and only notices a lagging pin; a bump refuses inconsistent pins and a declared file with no step to pin. This repository declares its workflow files once v0.5.0 is released, because the pinned v0.4.0 binary rejects the key (#219) (#200, #218)

- The iced design lint adapter, `packages/design-lints-iced/`: a Dylint library (`design_iced`) that enforces the design rule catalogue on Rust code using iced, with the web adapter's rule ids and parameters read from the checked-in `tools design rules --format json` copy: `design/no-raw-color`, `design/no-inline-text-style`, `design/tap-target-min`, `design/atoms-location` and, with the anti-patterns preset, `design/no-pure-surface` and `design/min-body-font-size`. `design/missing-semantics` and the CSS-only anti-patterns do not apply to iced. `[design.platforms.<name>]` accepts `rust_files` (paths that must exist); a platform that declares only `rust_files` is lint-only and its tokens need no mapping status. The devShell and CI now run on one pinned nightly (a `fenix` flake input, plus `cargo-dylint` and `dylint-link` built from `nix/dylint.nix` and `rustup` for Dylint's toolchain lookup); `packages.tools` and the action keep their stable build. `just design-iced-test` runs in `just check`. See `docs/design-linter.md` (#116, #220)
- `tools release arch update <X.Y.Z> [--dry-run]` and `tools release arch check [<X.Y.Z>]` maintain the Arch PKGBUILDs declared as `[[release.arch.packages]]` (`file`, `kind = "git"` for a package that follows the branch, and `sums`: per checksum array a `url` to download and hash or a `checksum_url` to read, with `{version}`, `{tag}` and `{repo}` placeholders). `update` rewrites only `pkgver`, `pkgrel=1` and the declared `sha256sums` arrays, all-or-nothing, and refuses a release candidate; `check` verifies the lines offline, the version when given, `bash -n` and `makepkg --printsrcinfo` where `makepkg` is installed. `tools-core` gains the `sha2` dependency (#206, #223)
- `tools release arch publish <X.Y.Z> [--dry-run]` pushes the Arch packages that declare `aur = "<package>"` (and optional `files`) under `[[release.arch.packages]]` to their AUR repositories: PKGBUILD, extra files and a `.SRCINFO` from `makepkg --printsrcinfo`, committed and pushed plainly, skipping `-git` packages and unchanged ones. It refuses unless every PKGBUILD is at the version, and a dry run clones anonymously, shows each diff and pushes nothing. `[release.arch.aur]` sets the key variable (`ssh_key_env`, default `AUR_SSH_KEY`) and the commit `message`; the key goes to a `0600` temporary file and is never printed (#210, #224)
- `tools release image tags <tag>` prints the container image tags of a release tag, one per line: `vX.Y.Z` gives `X.Y.Z`, `X.Y` and `latest`, and a release candidate gives only `X.Y.Z-rc.N`, so it never moves a floating tag. In GitHub Actions it also writes the outputs `tags`, `version` and `prerelease`. `[release.image] floating = false` drops `X.Y` and `latest` (#205, #225)
- `tools release package <tag> <target> <out>` archives the binaries and extra paths declared under `[release.package]` (`name`, `binaries` and `extra` paths with `{target}`, `extra` as a path or `{ from, to }`, `static`) as `<name>-<tag>-<target>.tar.gz` with a `.sha256` in `sha256sum` format, reproducibly, and refuses a binary that is not a statically linked ELF file unless `static = false`. In GitHub Actions it writes the outputs `archive`, `checksum`, `sha256` and `name`. `tools` gains the `tar`, `flate2` and `object` dependencies (#204, #226)

### Changed

- The release workflows (`tag-release.yml`, the CI `release-tag-dry-run` job and `release.yml`'s validate step) now install the released `v0.4.0` binary instead of `v0.4.0-rc.1`. The pin stays a literal `version` (a local action path has no ref, so `latest` is the only alternative and it floats), bumped each release (#197, #202)

## [0.4.0] - 2026-12-06

> **Migration guide:** [v0.3.1 → v0.4.0](docs/migrations/v0.4.0.md).

### Breaking

- The command line follows one shape, `tools <noun> [<sub-noun>] <verb>`, with `check`, `sync`, `migrate` and `create` meaning the same everywhere. `tools repo settings|labels|milestones|rulesets check|sync` narrow a run to one resource, and bare `tools repo check|sync` still covers all four; the `--settings`, `--labels`, `--milestones` and `--rulesets` flags are removed and exit 2 naming the sub-noun. The Project is created by `tools project create` (was `tools project settings create`). `tools release notes` drops its own `--repo <owner>/<repo>` for the global `--owner` and `--repo <name>`, each one not given taken from `$GITHUB_REPOSITORY`, then `origin`. The composite action's `check-project`/`sync-project` inputs are now `check-project-cards`/`sync-project-cards`; the old names fail the action, naming the new input. The just recipes follow the commands: `repo-settings-sync`, `repo-labels-sync`, `repo-milestones-sync`, `repo-rulesets-sync`, `project-cards-check|sync`, new `project-settings-check|sync`, and `release-bump` (was `bump-version`) (#178, #187)
- `tools issues check` runs the `[[workflow.audit]]` rules of `[workflow]` (`id`, `when`, a `message` with `{cel}` holes, optional `each`) through the workflow engine, and `tools issues check --explain <issue>` prints one issue's audit trace. `[github.issues.rules]` is removed and fails to load (`tools config migrate` turns each `false` toggle into a `when = 'false'` shadow and drops the table), `--no-parent` and `--no-membership` are gone, and `issues check` now needs a `[workflow]` block. `builtin:cosmo` also reports the triage gaps of open cards (`no-priority`, `no-effort`, `effort-over-limit`), and an issue whose parent cannot be read is reported as frozen instead of skipped (#59, #166)
- `tools project check|sync` are now `tools project cards check|sync` (the old verbs fail with exit 2 naming the replacement); the composite action's `check-project-cards`/`sync-project-cards` inputs and `just project-cards-check|project-cards-sync` run the new verbs (#178 renamed them). `tools repo check|sync --project` is removed: the Project title moved to `tools project settings` (#71, #183)

### Added

- `tools issues migrate` rewrites the labels of every issue and pull request of the history, open, closed and merged, not only the open ones: pull requests are read apart from the audit, which still sees issues only, and `issues check` previews the same items. The `repo sync` label delete guard now counts closed issues and pull requests too (it searches without a state filter), so the order create (`--no-delete`) → `tools issues migrate` → delete is safe for the whole history; a repository with unmigrated closed items now gets exit 1 from `sync` until `migrate` has run. An issue or pull request with more labels than one page returns aborts the read before any write, and a write that fails (for example a rate limit) stops the run and reports how many items were already rewritten: running `migrate` again resumes (#189, #192)
- `tools repo sync` (bare, or `labels sync`) no longer deletes a deprecated or pruned label that issues or pull requests still carry: it applies everything else, lists the label with its count, and exits 1; `check` reports it as drift annotated `blocked`. `tools repo sync --no-delete` (also on every `<sub-noun> sync`) skips every deletion and reports what it skipped, so the new labels can exist before `tools issues migrate` rewrites the issues and a plain `sync` removes the deprecated ones. (#149, #190)

- `tools project create` creates the Project `[github.project]` declares: GitHub assigns the number, so `number` is now optional in `[github.project]` (it was required once any other key was set) and `create` writes `number = N` into `tools.toml` (comments kept), then reconciles the new Project like `settings sync`; `--dry-run` prints the plan. It needs a `title`, and refuses a declared `number` or an owner Project with the same title. Without a number, `settings check|sync` and `cards` exit 2 and name `create`. The new `visibility = "public" | "private"` key is set on creation, reported by `check` and applied by `sync`; this repository declares `public` (#179, #186)
- `tools project settings check|sync` reconciles the Project with `[github.project]`: `title`, the linked repositories (the run's targets; `sync` links a missing one, extras are only reported), `[[github.project.fields]]` (`text`, `number`, `date`, `single_select`, `multi_select`, `iteration`) with ordered `options` (`color`/`description` compared when declared), field and option `renames` that keep option ids, `deprecated` and `unmanaged = "ignore" | "warn" | "error" | "prune"`; a missing `[[github.project.views]]` entry is created (`layout`, `filter`, `visible_fields`, `sort_by`, `group_by`, `vertical_group_by` by field name; a board defaults its columns to `Status`), while differences on an existing view and the read-only `[[github.project.workflows]]` are printed as `manual:` steps. At load, a declared `Status` field must hold every board column of `[workflow].statuses`, and declared fields must cover every `issue.fields.<Name>` the workflow reads (`Priority` a `single_select`, `Effort` a `number`). This repository declares its Project #10 (#71, #183)

- `tools --version` (and `-V`) prints the version, then the build commit, target and enabled cargo features; the composite action checks the installed binary's version against the resolved one and fails on a mismatch (skipping, with a warning, a release too old to report one), and the `action-test` job asserts it (#108, #160)
- `tools actions check` audits the `uses:` references of `.github/workflows/` against the opt-in rules of a new `[actions]` table in `tools.toml` (`latest_major`, `pin_format`, `sha_matches_comment`, `allow`/`deny`/`ignore`), understanding `@vX` and `<sha> # vX`. It is a new `actions` cargo feature (default on) and the composite action gets `check-actions` and `actions-args` (#120, #121)
- `tools release check` prints the version a new `[release]` table in `tools.toml` declares, the tag it is released under (`tag_prefix`, default `v`) and whether `origin` has that tag; `--tag <tag>` exits 1 unless the tag is the version's release tag. `[release.version]` picks where the version lives with a `builtin:cargo`, `builtin:npm`, `builtin:pnpm` or `builtin:yarn` preset whose `file`, `format` (`toml` or `json`), `key` and `lock` can each be overridden, or declares them without a preset. Inside GitHub Actions the messages are workflow commands and the outputs go to `$GITHUB_OUTPUT`. It is a new `release` cargo feature (default on) (#101, #174)
- `tools release tag push <before> <after>` tags the pushed head when the push changed the `[release]` version, and `tools release tag dispatch <tag> [<ref>]` creates a missing tag at `ref` (default `HEAD`) after checking the version there or releases an existing one as it is; a tag is never moved, `--dry-run` only reports, and the outputs are `tag` and `prerelease`. Release candidates `X.Y.Z-rc.N` are tagged too, as pre-releases (`tools release check` accepts them and outputs `prerelease`). The new `jaoppb/tools/actions/release-tag` action runs it in a consumer's workflow; this repository's `Tag Release` uses it and `Release` validates with `tools release check --tag`. `scripts/release-tag.sh` and its harness are removed, and the devShell no longer ships `python3` (#170, #180)
- `tools release bump <major|minor|patch [--rc]|rc|final|X.Y.Z[-rc.N]>` opens the pull request that bumps the `[release]` version, replacing `scripts/bump-version.sh` and `scripts/rotate-changelog.sh` (removed with their harness; `just release-bump` calls it). It starts on the base branch (`[release.bump] base`, default `main`, or `--base`, so a maintenance branch bumps the same way), writes the version, runs the lock command, rotates `[release.changelog] file` (compare links follow `tag_prefix`; a release candidate gets its own section and `final` folds them into the release), commits on the branch, runs `[release.bump] verify`, pushes and opens the PR; `branch`, `title` and `body` are templates over `{version}`, `{previous}`, `{tag}` and `{issue}`, `--date` sets the release date and `--dry-run` only checks. `[release.version] lock` becomes a table `{ command, file }` (`lock = false` turns it off) naming the lockfile the bump commits (#171, #181)
- `[github.rulesets]` declares repository branch rulesets (matched by name, with `[github.overrides.<repo>.rulesets]`), and `tools repo check|sync` reconciles them like labels and milestones; `tools repo rulesets check|sync` and `just repo-rulesets-sync` select them. The modeled rule types (`deletion`, `non_fast_forward`, `pull_request`, `required_status_checks`, `required_linear_history`, `required_signatures`) are authoritative, their parameters are compared only when declared, and rule types or parameters `tools.toml` does not model are kept on update and reported. `allowed_merge_methods` must agree with `[github.repository.settings]` (#126, #161)
- `[github.rulesets]` and `[github.overrides.<repo>.rulesets]` take `deprecated` (ruleset names `sync` deletes, reported by `check` while they exist; skipped by `--no-delete`) and `renames` (`{ old = "new" }`, like labels): `sync` PUTs the new name onto the existing ruleset, matched by its old name, instead of creating a second one. The overlay unions `deprecated` and merges `renames`; a name both declared and deprecated, a rename chain or cycle, and an undeclared rename target fail to load, and a rename whose old and new names both exist on GitHub is reported as a collision (#154, #191)
- A `[[workflow.status]]` rule can change labels: `labels = { add = [...], remove = [...] }`, with `set` now optional. Status stays first-match among rules with `set`; label actions accumulate over every matching rule, so a labels-only rule never swallows a later one. `tools project check` previews them (`<issue> labels +a -b (<rules>)`, exit 1 while pending, `--explain` shows them), `sync` writes the resulting set after the status move and is idempotent; a rule that adds and another that removes the same label freezes the card, and a label the rules name must be declared in `[github.labels].items`. Presets ship none (#78, #173)
- `[workflow].statuses` accepts `{ name = "In progress", column = "Doing" }` next to plain names, so a board whose columns are named differently from the workflow statuses syncs without renaming them: a card in column `Doing` has `issue.status == "In progress"`, a move to `In progress` writes option `Doing`, and `project check --explain` prints `In progress (Doing)`. Columns must be unique, an alias may not be another status's name, and rules, `set` and `default` keep using the workflow names. `tools config migrate` now converts a renaming `[github.project.status_mapping]` into these aliases (writing the preset's status list out when the file declares none) instead of refusing (#88, #175)
- `tools release notes <tag> [--owner <owner>] [--repo <name>] [--changelog <file>] [--output <file>]` prints the `## [<version>]` section of the changelog (`[release.changelog] file` by default; a release candidate has its own section) with its relative links made absolute at the tag, warning on a link to a path missing there and exiting 1 on a missing or empty section. `Release` uses it with `gh release create --verify-tag`, replacing `taiki-e/create-gh-release-action`, and a release candidate (`vX.Y.Z-rc.N`, which now also triggers it by push) is published as a pre-release that is never the GitHub "latest" release. `scripts/release-notes-links.sh` and its harness are removed (#172, #184)
- `jaoppb/tools/actions/setup` is a new install-only action (`version`, `install-dir`, `repo`, `build-from-source`, `github-token`, `cache`; outputs `installed-version`, `tools-dir`) that puts `tools` on `PATH`. It owns the install scripts, which the root `action.yml` and `actions/release-tag` now run too (`actions/release-tag` also verifies the installed version). The root action is unchanged for consumers (#176)

### Changed

- `scripts/install-tools.sh` moved to `actions/setup/install-tools.sh`; the `curl .../main/scripts/install-tools.sh` URL of a v0.3.0 README no longer resolves, so use the new path or the action (#176)
- `just check` is faster locally: the devShell links with mold (`CARGO_TARGET_<triple>_RUSTFLAGS`, Linux only; no committed `.cargo/config.toml`, so `action.yml` build-from-source is unchanged), the workspace `dev` profile keeps line tables only (`debug = "line-tables-only"`, none for dependencies; `CARGO_PROFILE_DEV_DEBUG=2` restores full debug info), `cargo check --workspace` is gone (clippy in `just lint` covers it), and `just test` is a recipe of its own. The CI job split proposed in the issue was measured and not kept (#95, #182)
- The flake devShell sets `RUSTC_WRAPPER=sccache`, sharing compiled crates across worktrees and `just check-features` builds (opt out with `RUSTC_WRAPPER=`, see CONTRIBUTING.md), and the CI `just` jobs use sccache with the GitHub Actions cache backend and `CARGO_INCREMENTAL=0`, printing `sccache --show-stats`; `swatinem/rust-cache` is narrowed to the registry and git caches (`cache-targets: false`). `nix build` and `nix flake check` do not use the wrapper (#119, #169)
- The Lefthook `pre-push` hook no longer runs `just issues-check`, so a push is not refused over issue-tracker state its commits do not touch; it runs `just check` only, and the `Audit Issue Workflow Rules` CI job keeps auditing the open issues (#140, #153)
- `tools actions check` quotes the trailing comment of a SHA that is not a `# vX` version (for example `# pinned v4`) in the `pin-format` and `sha-matches-comment` findings, instead of reporting a missing comment (#125, #156)
- The release workflows no longer build `tools` from source: `tag-release.yml`, the CI `release-tag-dry-run` job and `release.yml`'s validate step install the released `v0.4.0-rc.1` binary, pinned with an explicit `version` (a local action path has no ref, so the default `latest` would skip the pre-release). The pins move to `v0.4.0` once it ships (#177, #198)

### Fixed

- `tools project cards check|sync` no longer fails with `invalid type: null, expected struct Blocking` when a card is blocked by an issue the token cannot read (another private repository, a transferred issue): GitHub answers `null` for it. It counts as an open blocker, so the Ready gate fails closed, the run warns `<issue> has N blocker(s) the token cannot read (counted as open)`, and the new fact `issue.blockers_unreadable` exposes the count; `tools issues check` tolerates it the same way. A readable cross-repository blocker still gates by its own state (#152, #188)
- `just release-bump` runs `just check` and `just issues-check` on the bump commit and then pushes with `--no-verify`, so a slow `pre-push` hook can no longer drop the SSH connection mid-push; a failed push and a failed PR creation are reported separately with the underlying `git` or `gh` error (#109, #128)
- `tools actions check` no longer stops with exit 2 when the versions of a repository cannot be read: each of its references gets a `[versions]` finding and the audit goes on, and a repository already forbidden by `allow` or `deny` is not looked up, so only its `allow`/`deny` finding is reported (#124, #133)
- `tools actions check --config <repo>/tools.toml` scans the default `.github/workflows` and `.github/actions` next to that file, not those of the working directory's checkout; `tools repo check` and `tools actions check` now share one rule for the repository root (#122, #134)
- `tools actions check` no longer takes a bare-number tag or release such as `2024.05` or `20240101` for a major next to `v`-prefixed versions, so `latest_major` stops reporting "latest is v2024" against `@v4`, and `sha_matches_comment` ignores such tags too. A bare number (`1.2.3`) still counts in a repository with no `v`-prefixed version at all (#123, #135)
- The Nix package puts `git` on the `tools` binary's `PATH`, so `tools changelog check` works in an environment without `git` (a minimal container, a pure Nix shell); the new `checks.tools-runtime-git` flake check runs the packaged binary with no `git` on `PATH` (#130, #158)

## [0.3.1] - 2026-11-20

> **Migration guide:** [v0.3.0 → v0.3.1](docs/migrations/v0.3.1.md).

### Fixed

- The Nix package builds in the sandbox: `git` is declared as a check input, so consumers can drop their `nativeCheckInputs` workaround, and `nix flake check` now builds and tests the package (#117, #127)
- Release notes link the migration guide and other repository files at the tag (`https://github.com/<owner>/<repo>/blob/<tag>/<path>`) instead of a relative path that a release page resolves under `/releases/tag/` (#107, #129)

## [0.3.0] - 2026-11-12

> **Release-day break.** `jaoppb/tools@v0.2.0` defaults to `version: latest`. Once v0.3.0 is published it resolves to a release that has no `issues-check`, `repo-sync` or `project-sync` assets, and the install step fails. Pin `version: v0.2.0` to stay on v0.2.0, or move to `jaoppb/tools@v0.3.0` with `version: v0.3.0`. There are no compatibility shims.
>
> **Migration guide:** [v0.2.0 → v0.3.0](docs/migrations/v0.3.0.md).

### Breaking

- The three binaries `issues-check`, `repo-sync` and `project-sync` are replaced by one `tools <group> <verb>` CLI (`tools issues check|migrate`, `tools repo check|sync`, `tools project check|sync`, `tools config check|migrate`). Read-only verbs are always `check` and exit 1 when something is left to fix; `--dry-run` is gone except on `tools config migrate`. Release assets are one `tools-vX.Y.Z-<target>` archive and `scripts/install-tools.sh` installs only `tools` (its second argument is now the install directory) (#66, #73)
- Composite action: `tools` is removed, `issues-check-args` is now `issues-args`, `repo-sync-args` is now `repo-args`, and `version` must name a release that ships `tools` (#63, #66, #68, #73)
- `[github.project.status_mapping]` is removed and fails to load; board columns must equal `[workflow].statuses` exactly (trimmed, case-sensitive). `tools config migrate` rewrites the file (#57, #58, #84, #90)
- `tools project check|sync` refuse to run without a `[workflow]` block; there is no implicit preset (#57, #84)
- The `builtin:cosmo` gate is strict: a card is Ready only with Priority and Effort set (Effort at most `params.effort_limit`, 8), so adopters of the old default rules (Priority and Effort off) must keep their gate with a `triaged` fact. Run `tools project check` before the first `sync` (#57, #84)
- `references` and `text` in `[github.issues.rules]`, and any misspelled key, now fail to load (#60, #72)
- `prune_unmanaged` is replaced by `unmanaged = "ignore" | "warn" | "error" | "prune"` on `[github.labels]` and `[github.milestones]`, and unknown keys in those tables are rejected. Milestones default to `error`: every GitHub milestone missing from `[github.milestones].items` fails `tools repo check` (#76, #86)
- Label migrations come only from `[github.labels.migrations]`: the built-in legacy map is gone, and `tools issues check` exits 1 while a migration is pending (#61, #77)
- `--default-type` and `--default-area` are removed from `tools issues migrate` (#62, #85)

### Added

- `[workflow]` in `tools.toml`: statuses, facts and rules as CEL expressions evaluated first match wins, with the `builtin:cosmo` and `builtin:tools` presets, local `params`, `facts` and `[[workflow.status]]` rules overriding the preset, and AST-based analysis of every expression at load (#54, #55, #56, #70)
- `tools project check --explain <issue>` prints the facts and rules behind one card; `check` lines read `<issue> A -> B (<rule-id>)` or `<issue> frozen: <cause>`, then `N kept, M moved, K frozen` (#57, #84)
- `tools config check|migrate` (always built) rewrites a v0.2.0 `tools.toml` into `[workflow]` keeping comments; idempotent, with `--dry-run` (#58, #90)
- Action inputs `config-path`, `repo`, `check-project`, `sync-project`, `project-args` and `build-from-source` (#63, #66, #68, #73)
- `[github.issue_templates]` maps each issue template to its label and title prefix, and `tools repo check` starts with an offline check of the templates and of the label lists in `AGENTS.md` and `CONTRIBUTING.md` (#64, #69)
- `unmanaged` severities report undeclared labels and milestones by name (#76, #86)
- Release flow: `just bump-version` opens a PR instead of pushing to `main`, and the merged bump is tagged by the `Tag Release` workflow only when the push changed the workspace version (#52, #89, #91, #100)
- `CHANGELOG.md`, the `skip-changelog` label and `tools changelog check`, which fails a pull request that touches `crates/`, `action.yml`, `scripts/` or `.github/workflows/` without a changelog entry; the bump rotates `Unreleased` and the Release workflow publishes the section as release notes (#83)
- Migration guides `docs/migrations/v0.2.0.md` and `v0.3.0.md` (#79, #80, #87, #96)

### Changed

- `tools repo check`'s offline template and doc checks are opt-in: doc label lists are read only from the files named in `[github.labels].docs` (default empty, paths relative to `tools.toml`, rejected in `[github.overrides.<repo>.labels]`), and templates only when `[github.issue_templates]` is declared. The step runs only on `check` of the configured repository alone that covers labels, so a repository without `AGENTS.md` or `CONTRIBUTING.md` no longer fails, and a one-entry `[github].repositories` list now skips it (#93, #103)
- A task whose story is not on the Project waits for that story (fetched on demand); before it was never held (#57, #84)
- A param in `[workflow.params]` must keep the TOML type of the preset value, with a load error naming line and column; `area_prefix` is a list, and `tools config check` reports a single value and `migrate` wraps it (#58, #90, #92, #99)
- `[github.issues.rules]` is deprecated: `tools issues check` still reads it and prints a warning, `tools project` no longer does (#58, #90)
- The `tools.toml` repository schema is decoupled from the domain repository types (#97, #102)
- CI jobs run through the flake devShell, the toolchain pinned by `flake.lock` (#94, #98)
- `cel-interpreter` 0.10 and `cel-parser` 0.10 are replaced by `cel` 0.15 (#92, #99)
- Cosmo-specific code and wording removed from the core (`Target::cosmo`, dead rule flags) (#60, #72)

### Fixed

- A parent cycle froze nothing and overflowed the stack; the cycle and every card below a frozen parent are now frozen, reported, and exit 1 on `check` (#65, #67)
- An expression that crashes the interpreter or ranges over a non-list freezes its card instead of aborting `tools project check|sync` (#92, #99)
- `Tag Release` tags only when the push changed the workspace version (#91, #100)

## [0.2.0] - 2026-11-06

Migration guide: [v0.1.0 → v0.2.0](docs/migrations/v0.2.0.md).

### Added

- Packaged CLI binaries, the composite GitHub Action (`jaoppb/tools`) and `scripts/install-tools.sh` (#39)
- Configurable milestone format and phase naming in the audit rules (#38)
- Configurable, accent-insensitive area label prefixes (#32)
- Per-repository label and milestone overrides (#34)
- Multiple `--repo` arguments and organization targets in `repo-sync` (#37)
- Repository-qualified issue identity, cross-repository blockers and organization-level Projects V2 (#10, #11, #12)
- Configurable Project status field mapping, with Priority and Effort optional (#13)
- Organization-wide label and repository migration, and a default-type fallback for unlabeled issues in `issues-check --migrate` (#14, #33)
- Repository README and contributing guide (#31)

### Changed

- ADR and SPDD reference checks are removed from the core audit (#36)

### Fixed

- Nested comments and reviews are paginated by the repository text reader (#35)

## [0.1.0] - 2026-10-30

Migration guide: none, this is the first release.

### Added

- `issues-check`, `repo-sync` and `project-sync` binaries: the issue workflow audit, declarative repository and Project bootstrapping (settings, labels, milestones) and Project status sync (#4)
- Renaming of labels, milestones and Project names (#16)
- Issue templates, the PR template, merge-commit settings, Lefthook hooks, CI and the release workflow (#1, #3, #6, #7, #19)
- Workspace architecture rules with arch-lint (#5)

[Unreleased]: https://github.com/jaoppb/tools/compare/v0.8.2...HEAD
[0.8.2]: https://github.com/jaoppb/tools/compare/v0.8.1...v0.8.2
[0.8.1]: https://github.com/jaoppb/tools/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/jaoppb/tools/compare/v0.7.1...v0.8.0
[0.7.1]: https://github.com/jaoppb/tools/compare/v0.7.0...v0.7.1
[0.7.0]: https://github.com/jaoppb/tools/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/jaoppb/tools/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/jaoppb/tools/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/jaoppb/tools/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/jaoppb/tools/compare/v0.3.0...v0.4.0
[0.3.1]: https://github.com/jaoppb/tools/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/jaoppb/tools/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/jaoppb/tools/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/jaoppb/tools/releases/tag/v0.1.0
