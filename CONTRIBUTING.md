# Contributing to Tools

Thank you for contributing to the `tools` monorepo. This document outlines the workflow, development environment setup, branching strategies, and commit conventions used across the project.

This repository enforces strict issue hygiene and commit conventions as documented in [AGENTS.md](AGENTS.md).

---

## Table of Contents

- [Code of Conduct & Principles](#code-of-conduct--principles)
- [Developer Setup & Tooling](#developer-setup--tooling)
  - [Prerequisites](#prerequisites)
  - [Initial Setup](#initial-setup)
  - [Git Hooks](#git-hooks)
- [Issue Workflow](#issue-workflow)
  - [Hierarchy & Milestones](#hierarchy--milestones)
  - [Label Taxonomy](#label-taxonomy)
  - [Issue Creation & Templates](#issue-creation--templates)
- [Branch & Commit Conventions](#branch--commit-conventions)
  - [Branch Naming](#branch-naming)
  - [Commit Messages](#commit-messages)
- [Pull Requests & Merge Policy](#pull-requests--merge-policy)
- [Releasing](#releasing)
- [Patch releases from a maintenance branch](#patch-releases-from-a-maintenance-branch)
- [Workspace Verification & Recipes](#workspace-verification--recipes)

---

## Code of Conduct & Principles

- **Simplicity First:** Write the minimum code that cleanly solves the problem. Avoid speculative abstractions.
- **Surgical Changes:** Modify only what is necessary for the task at hand. Match existing style and preserve unrelated code/comments.
- **Fail Loud:** Do not swallow errors or ignore broken workflows. Enforce conventions deterministically via tooling.

---

## Developer Setup & Tooling

### Prerequisites

- **[Nix](https://nixos.org/) with flakes enabled (required):** the `flake.nix` devShell provides the Rust toolchain (one pinned nightly, which the iced design lints need; `packages.tools` and the release builds use stable), `just`, Lefthook and the GitHub CLI (`gh`) and the workflow linters (`actionlint`, `shellcheck`) at the versions pinned by `flake.lock`. CI runs every `just` job in the same devShell, so `just check` means the same thing locally and in CI. Every `just` recipe fails outside it; only `just --list` works anywhere.
- *(Optional)* **[direnv](https://direnv.net/):** enters the devShell automatically through `.envrc` (`direnv allow`).

### Initial Setup

After cloning the repository, enter the devShell with `nix develop` (or `direnv allow` once), then configure Git hooks from inside it:

```bash
just setup
```

To run one recipe without entering the devShell, prefix it: `nix develop -c just setup`, `nix develop -c just check`.

### Build speed (mold, debug info)

Two more settings keep `just check` fast; each was measured, see the table in the pull request of #95.

- **mold.** The devShell links with mold on Linux through `CARGO_TARGET_<triple>_RUSTFLAGS` (`flake.nix`), not a committed `.cargo/config.toml`: that file would also reach `action.yml` build-from-source and the sandbox builds, which have no mold. Opt out for one command with `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS= just check` (use your target triple, upper-cased).
- **Debug info.** The workspace `dev` profile keeps line tables only, so backtraces still show files and lines, and none for dependencies. To inspect variables in a debugger, run with `CARGO_PROFILE_DEV_DEBUG=2`.

### Build cache (sccache)

The devShell sets `RUSTC_WRAPPER=sccache`, so compiled crates are cached in `~/.cache/sccache` and shared by every worktree and every `cargo` run of `just check-features`; a fresh worktree no longer rebuilds the dependency graph from scratch. `sccache --show-stats` prints the hit rate. CI uses the same wrapper with the GitHub Actions cache as its backend. Only the devShell has it: `nix build` and `nix flake check` stay hermetic.

To turn it off, empty the variable:

- for one command: `RUSTC_WRAPPER= just check`;
- for a whole shell: `export RUSTC_WRAPPER=` after entering the devShell, or with direnv put that line in an `.envrc.local` and source it with `source_env_if_exists .envrc.local` added to a local, uncommitted `.envrc`;
- for the hooks only: set `env: { RUSTC_WRAPPER: "" }` on the command in `lefthook-local.yml`.

### Git Hooks

Lefthook automates code quality checks:
- **`pre-commit`:** Runs `just fmt-check` and `just lint` (`cargo fmt --all -- --check`, `cargo clippy --workspace -- -D warnings`) whenever Rust or Cargo files are modified.
- **`pre-push`:** Executes full workspace verification (`just check`). It does not run the issue audit, which inspects every open issue and could block a push over tracker state your commits do not touch; the CI job `Audit Issue Workflow Rules` runs it, and `just issues-check` runs it locally on demand.

The hooks call `just`, so they run only inside the devShell: commit and push from a shell where it is entered (or direnv is allowed). Outside it they fail with the command to use.

Local overrides can be added to `lefthook-local.yml` (ignored by git).

---

## Issue Workflow

### Hierarchy & Milestones

- Open issues must belong to a target release milestone. The milestones are declared in `tools.toml` `[github.milestones]`.
- Native GitHub sub-issues are supported when decomposing complex tasks into discrete steps.

### Label Taxonomy

Every open issue must strictly follow the label schema (declared in `tools.toml` with the issue templates under `[github.issue_templates]`; `just repo-check` fails when this list or the templates drift from them; list each label as a bullet that starts with its backticked name):
<!-- labels:start -->
- **Exactly one `type:` label:**
  - `type:feat` — New behavior or capability
  - `type:fix` — Something is broken
  - `type:chore` — Tooling, CI, housekeeping, dependencies
  - `type:docs` — Documentation, guides, specifications
  - `type:refactor` — Restructuring without changing behavior
  - `type:spike` — Time-boxed research answering a question
- **At least one `area:` label:**
  - `area:core` — `crates/core` (domain models, API clients, config)
  - `area:project-sync` — `tools project` in `crates/cli` (Projects V2 status sync)
  - `area:issues-check` — `tools issues` in `crates/cli` (workflow and integrity auditor)
  - `area:tooling` — Flake, Nix, Just, CI, Cargo workspace
  - `area:docs` — Documentation and workflow specifications
  - `area:design` — `tools design` in `crates/cli` (design tokens, design context check, design lint adapters)
- **Pull requests only:**
  - `skip-changelog` — The pull request needs no `CHANGELOG.md` entry
<!-- labels:end -->

Run `just issues-check` locally to verify that all open issues conform to these rules.

Run `tools issues ready --milestone <title>` to list the issues that may start now, and `tools issues ready <number>` to see why one may not. A task may start only when it has no open blocker and none of its ancestors (its story, its epic) has one; a blocker in another repository counts while it is open. A design task (the label in `[workflow.ready].design_label`, default `type:design`) is the exception: it does not inherit its ancestors' blockers.

### Issue Creation & Templates

File issues using the templates in `.github/ISSUE_TEMPLATE/`. Always select the appropriate issue type, assign the target milestone, and apply the relevant `area:` label.

---

## Branch & Commit Conventions

### Branch Naming

Branches must follow the pattern:
```
<type>/<issue>
```
Examples:
- `feat/12`
- `chore/1`
- `docs/31`
- `fix/42`

A backport to a maintenance branch (see [Patch releases from a maintenance branch](#patch-releases-from-a-maintenance-branch)) adds the line to the name: `<type>/<issue>-v<major>.<minor>` (for example `fix/42-v0.3`).

### Commit Messages

Commit titles must strictly conform to:
```
type: subject (#issue)
```

- **Intermediate commits:** Reference the issue using `Refs #issue`:
  ```
  docs: draft developer quickstart section (Refs #31)
  ```
- **Final commit on a branch:** Use GitHub closing keywords (`Closes #issue` or `Fixes #issue`) in the PR description and/or final commit body:
  ```
  docs: create repository README and overview guide (Closes #31)
  ```

---

## Pull Requests & Merge Policy

- **Merge Commits Only:** Squash and rebase merges are strictly disabled in repository settings. Every commit on your branch reaches the `main` branch through a merge commit.
- **PR Titles:** Follow the same format as commit titles (`type: subject (#issue)`).
- **PR Description:** Include `Closes #issue` to automatically close the associated issue upon merge.
- **CI Gates:** All PRs must pass `cargo fmt`, `cargo clippy`, `cargo test`, and `just arch-check`.
- **Changelog:** A PR that touches `crates/`, `action.yml`, `scripts/` or `.github/workflows/` adds one bullet under `Unreleased` in `CHANGELOG.md` (ending `(#issue, #PR)`), or carries the `skip-changelog` label. The `Changelog` workflow runs `just changelog-check origin/main <labels>`; run it locally the same way.

---

## Releasing

Releases never touch `main` directly:

1. File the bump issue with `just release-issue <target>` (`tools release issue`; the target is the one you will give `release-bump`). It reads the version from `origin/main`, files a `type:chore` issue from `[release.issue]` (labels, title, body; this repository declares them in `[release.issue]`, with the body in `.github/release-issue.md`), puts it in the release's milestone (`vX.Y.Z`, which must exist and be open) and adds it to the board, then prints the issue number to pass as `--issue`. There is one issue per release: `minor --rc`, `rc` and `final` all reuse it, and an open issue already filed for the version (found by its marker line or its exact title, hand-filed ones included) is reused, completing only what it lacks (labels, milestone, parent, card) without editing its title or body. `--dry-run` prints what would be filed. A candidate's pull requests say `Refs #<n>`; for the final release the last one says `Closes #<n>` (the pins pull request when `[[release.bump.pins]]` is declared, as here, else the bump pull request), so the shared issue closes with the release; delete the earlier candidate's `chore/<n>` branch (local and remote) before the next bump, since `release-bump` refuses a `chore/<n>` that is not at `origin/main`.
2. From the bump issue's own worktree (`chore/<n>`, created from `origin/main` with no commits of its own, so `main` can stay checked out elsewhere), run `just release-bump <target> --issue <n>`. The bump also starts from a clean, up-to-date `main` or from a detached `HEAD` at `origin/main` (it creates `chore/<n>`), and refuses any other branch, a `chore/<n>` with commits of its own, and a dirty tree; a failure puts the checkout back where it started. The recipe runs `tools release bump` with this repository's `[release]` settings (add `--dry-run` to preview the version, branch, and PR text without changing anything). The target is `major`, `minor` or `patch`; `minor --rc` (or `major --rc`, `patch --rc`) starts a release candidate `X.Y.Z-rc.1`, `rc` moves to the next candidate, `final` releases the current one, and an explicit `X.Y.Z` or `X.Y.Z-rc.N` also works. It needs an authenticated `gh`, creates `chore/<n>`, commits `chore: bump version to X.Y.Z (#n)` with `Cargo.toml` (plus any workspace manifest whose exact `path` dependency pins moved to the new version), `Cargo.lock` (synced by `cargo update --workspace`), `CHANGELOG.md` and, for a final release, `tools.toml` (see below), pushes the branch, and opens the PR. The workflow pins declared under `[[release.bump.pins]]` (the `version:` of the released `tools` binary the release workflows install) are not in that PR: the bump also commits them at the new tag on `chore/<n>-pins`, stacked on the bump branch with `gh stack` (install it with `gh extension install github/gh-stack`; the bump refuses without it), and opens a second PR, printed as `pins-pr`. It is the release's last step (step 4), since the workflows install that binary and its `Closes #<n>` closes the bump issue. While the stack exists, neither the pins PR nor the bump PR can be merged with `gh pr merge` (GitHub answers that a stacked pull request needs the asynchronous merge API); use `gh api -X PUT repos/<owner>/<repo>/pulls/<n>/merge-async -f merge_method=merge -f sha=<head>` for each, with the PR's current head SHA.
   **Milestone.** A final release (`final`, or any stable `X.Y.Z`) closes its milestone: the bump sets `state = "closed"` on the `<tag_prefix>X.Y.Z` item of `[github.milestones]` in the config file (`tools.toml`, or `--config`), in the bump commit, so no follow-up pull request is needed; after tagging, run `just repo-milestones-sync` (`tools repo milestones sync`) from `main` to close the live one. Until then `tools repo check` accepts the difference with a `pending close` notice, only for the milestone of the checkout's version and only while nothing but the bump issue (its marker line or exact `[release.issue]` title) is open in it. Before changing anything it looks the milestone up on GitHub and refuses the bump, listing the open issues and pull requests (`#n title`), while any is left (close or move them first); a lookup that fails refuses too, and a live milestone that does not exist passes with a notice. A `tools.toml` that declares `[github.milestones]` without an item for the version is an error (add it); one without the table skips with a notice, and an item already `closed` is left alone. A release candidate changes no milestone and only warns about open items. `--dry-run` does the same lookup and prints the planned close. The next milestone is not opened: declare it yourself.
   It also rotates the `Unreleased` section of `CHANGELOG.md` into `## [X.Y.Z] - <date>` (`--date` overrides today's UTC date). It refuses an empty section and a leftover `TODO(bump)` line; resolve those on `main` first. A release candidate gets its own `## [X.Y.Z-rc.N]` section, and `final` folds the candidates' sections into `## [X.Y.Z]`, so the final notes cover the whole cycle. The `Release` workflow publishes that section as the GitHub release notes (`tools release notes <tag>`, which makes its links absolute at the tag); a release candidate is published as a pre-release, never as the "latest" release.
   Before pushing, it runs `[release.bump] verify` (`just check` and `just issues-check`) on the bump commit (a failure puts the checkout back on its starting point: `main` or the detached `HEAD` again with the new branch deleted, or `chore/<n>` reset to where it started), then pushes with `--no-verify`, since the `pre-push` hook would only repeat `just check`. A failed push and a failed PR creation are reported separately, each quoting the error from `git` or `gh` and the command to retry.
3. Merge the PR with a merge commit. The `Tag Release` workflow then tags the merge commit `vX.Y.Z` (with `tools release tag push`, through `actions/release-tag`) and calls the `Release` workflow, which validates the tag against the `Cargo.toml` version (`tools release check --tag`) and publishes the GitHub Release with binaries. A release candidate version `X.Y.Z-rc.N` is tagged `vX.Y.Z-rc.N` the same way, as a pre-release. Pushing a `vX.Y.Z` tag by hand still triggers `Release` directly.
4. Once the release is published, run `just repo-milestones-sync` from `main`, then merge the pins pull request last, with a merge commit, after updating its base to `main` if GitHub did not retarget it (a closing keyword only fires on the default branch).

**Long `pre-push` hooks.** Git opens the connection to the remote before it runs the `pre-push` hook, and `just check` on a cold cache can take long enough (about 15 minutes) for an idle SSH connection to drop, so the push fails after the hook passes. For such a push, keep the connection alive:

```bash
GIT_SSH_COMMAND="ssh -o ServerAliveInterval=30 -o ServerAliveCountMax=60" git push
```

or set `ServerAliveInterval 30` and `ServerAliveCountMax 60` for `github.com` in `~/.ssh/config`.

`Tag Release` tags a push to `main` only when that push changed the `[release]` version (`[workspace.package].version` here). A later `Cargo.toml` change that keeps the version never tags, even when the tag is missing: the run logs a notice naming the missing tag. A push it cannot compare (a new branch, or rewritten history) logs a warning and tags nothing.

**Recovery.** When a bump was merged but never tagged or released (its run failed or was cancelled), run `Tag Release` by hand (Actions → Tag Release → Run workflow, or `gh workflow run tag-release.yml -f tag=vX.Y.Z -f ref=<merge commit>`):

- **Tag missing:** it creates `vX.Y.Z` at `ref` (default: the commit the run uses, the head of the branch you run it from) after checking that `Cargo.toml` there has version `X.Y.Z`, then calls `Release`. The same works locally: `tools release tag dispatch vX.Y.Z <merge commit>` (add `--dry-run` to see what it would do) tags as your git identity and pushes the tag, but does not run `Release`. Give the bump's merge commit as `ref` when `main` has moved on since.
- **Tag present:** it releases the tag as it is; leave `ref` empty or give the tag's commit. It never moves or recreates a tag, so a tag on the wrong commit must be deleted by hand first.
- `Release` replaces an existing GitHub Release for the tag (the tag stays) and uploads every binary again, so re-running is safe. "Re-run failed jobs" on the original run still works when only part of `Release` failed.

`tools release tag` (`crates/cli/src/release/tag.rs`) holds this logic and `crates/cli/tests/release_tag.rs` tests it; `just workflows-check` lints the workflows.

---

## Patch releases from a maintenance branch

[Releasing](#releasing) only covers releases from `main`. When `main` already carries features of the next minor, a patch of the previous line (for example v0.3.1, cut from `v0.3.0` plus backports) is cut from a maintenance branch instead. The commands below are the current ones; they change when the release tooling does.

1. **Create the branch.** `release/v<major>.<minor>`, from the last tag of that line (`git branch release/v0.3 v0.3.0`).
2. **Protect it.** Add `refs/heads/release/v<major>.<minor>` to `include` of the `main` item in `[github.rulesets]` in `tools.toml`, merge that to `main`, and run `tools repo rulesets sync` (`just repo-rulesets-sync`) from `main`. The required outcome is the one `main` has: a pull request is required, merge commit only, the strict required status checks, no deletion and no force-push, and no bypass actors, so not even an admin can merge past a red required check. Check the live ruleset matches it (`tools repo check`).
3. **Keep `tools.toml` in step.** The branch's `tools.toml` is a verbatim copy of `main`'s, re-copied in a dedicated PR after each change to milestones, labels or rulesets has merged on `main` and been synced.
4. **Create the patch milestone first.** The milestone must exist on GitHub before the `main` PR that declares it can merge. `main`'s required checks apply to admins too, so "merge, then sync" fails while any required audit is red: create the milestone (`gh api repos/<owner>/<repo>/milestones`, same title, description and state as `tools.toml`), re-run the checks, merge, then run `just repo-milestones-sync` from `main` to confirm it reports in sync. Closing it after the release is the reverse: `repo-check` is not required on `main`, so the closing PR merges and the sync closes it live, and only then is `tools.toml` re-copied to the maintenance branch.
5. **Backport one fix per PR.** `git cherry-pick -x -m 1 <merge sha>` onto a branch named `<type>/<issue>-v<major>.<minor>`, targeting the maintenance branch, with `Refs #<original issue>` (closing keywords do not fire on a non-default base). A `CHANGELOG.md` conflict resolves to `### Fixed` plus the bullet text as on `main`.
6. **Bump.** File the issue with `just release-issue patch --base release/v<major>.<minor>` (the version comes from that branch's `origin` tip; the issue says to close it by hand). From the bump issue's worktree (branch `chore/<n>-v<major>.<minor>`, created from `origin/release/v<major>.<minor>`, or a detached `HEAD` there, or the up-to-date maintenance branch itself), run `tools release bump patch --base release/v<major>.<minor> --issue <n>` (`just release-bump patch --base release/v0.3 --issue <n>`, with a `tools` that has `release bump`): it starts at that branch's `origin` tip, names the bump branch `chore/<n>-v<major>.<minor>`, rotates its `CHANGELOG.md` and opens the PR against it. Add the migration guide (`docs/migrations/<version>.md`) to the bump branch. Close the bump issue by hand, for the same non-default-base reason.
7. **Tag.** Run `Tag Release` by hand on the maintenance branch with an explicit `ref=<bump merge sha>` (`gh workflow run tag-release.yml --ref release/v0.3 -f tag=v0.3.1 -f ref=<sha>`); it runs that branch's copy of the workflow. Locally, `tools release tag dispatch v0.3.1 <sha>` from a binary that has it creates and pushes the same tag (then run `Tag Release` to release it). Never move a tag: fix forward with the next patch.
8. **Reconcile `main`.** After the tag, `main` gets the `## [X.Y.Z]` `CHANGELOG.md` section (bullets moved out of `Unreleased`, the migration guide copied, `[Unreleased]` still comparing from the last minor) and the milestone close (the patch bump already closes the entry in the maintenance branch's `tools.toml`, when it holds one; `main` needs the same edit by hand).
9. **Freeze it.** When the next minor ships, remove the branch's ref from the ruleset `include` (same `tools.toml` change and `tools repo rulesets sync` from `main`), so no patch of an older line ever becomes the GitHub "latest" release.

Live GitHub configuration (settings, labels, milestones, rulesets) is reconciled only from `main`, never from the maintenance branch.

---

## Workspace Verification & Recipes

Use `just` recipes to validate changes before pushing:

```bash
# Workspace lints, formatting, unit tests, the partial feature builds, and workflows-check
just check

# actionlint over .github/workflows, and shellcheck plus tests for the release scripts
just workflows-check

# Each cargo feature group (issues, repo, project, changelog, actions) alone, and none
just check-features

# Architecture boundaries lint via arch-lint
just arch-check

# Open issues audit against tools.toml rules
just issues-check

# Validate repository settings, labels, and milestones against tools.toml
just repo-check
```

For onboarding additional repositories or standardizing organizations with `tools.toml`, refer to the [Multi-Repository Organization Onboarding Guide](docs/multi-repo-onboarding.md).
