# Tools monorepo task recipes

# Recipes run only inside the flake devShell (`nix develop`, or direnv with `.envrc`), so local runs
# and CI use the same toolchain, pinned by flake.lock. `eager` makes just evaluate this guard before
# running any recipe, even under `set lazy`, so it covers every recipe, new ones included;
# `just --list` evaluates nothing and still works anywhere. flake.nix sets TOOLS_DEVSHELL.
eager _devshell := if env("TOOLS_DEVSHELL", "") == "" { error("run just inside the flake devShell: 'nix develop -c just <recipe>', or enter it with 'nix develop' or 'direnv allow'") } else { "" }

default:
    @just --list

# Set up development environment and Git hooks
setup:
    lefthook install

# Run workspace checks, lints, and test suite. clippy in `lint` type-checks the workspace, so there is no separate `cargo check`
check:
    just fmt-check
    just lint
    just test
    just check-features
    just workflows-check
    just design-web-test
    just design-iced-test
    just design-compose-test

# Test the web design lint plugins (ESLint and Stylelint) against the web fixture catalogue; `npm ci` needs the network
design-web-test:
    cd packages/design-lints-web && npm ci --no-audit --no-fund && npm test

# Test the iced design lints (a dylint library on the devShell nightly) against the iced fixture; cargo fetches dylint's crates and builds its driver once, so it needs the network
design-iced-test:
    cd packages/design-lints-iced && cargo fmt --check && cargo test

# Test the Jetpack Compose design lints (a detekt 2.x rule set) against the Compose fixture
design-compose-test:
    gradle -p packages/design-lints-compose test

# Lint the GitHub workflows and run workflow script tests
workflows-check:
    actionlint
    shellcheck scripts/test-audit-repo-config.sh
    bash scripts/test-audit-repo-config.sh
    node --test scripts/create-audit-app.test.mjs

# Create the audit GitHub App of OWNER/REPO and store its secrets in `repo-audit` (writes; run it yourself)
audit-app repository:
    node scripts/create-audit-app.mjs {{quote(repository)}}

# Run the workspace tests
test:
    cargo test --workspace

# Check Rust formatting
fmt-check:
    cargo fmt --all -- --check

# Lint the workspace with Clippy, denying warnings
lint:
    cargo clippy --workspace -- -D warnings

# Build every cargo feature group alone, and with none, to keep partial builds compiling
check-features:
    #!/usr/bin/env bash
    set -euo pipefail
    for feat in "" agents issues repo project changelog actions release architecture design review; do
        args=(clippy -p tools --no-default-features --all-targets)
        if [ -n "$feat" ]; then
            args+=(--features "$feat")
        fi
        out=$(cargo "${args[@]}" -- -D warnings 2>&1) || { printf '%s\n' "$out" >&2; exit 1; }
        printf '%s\n' "$out"
        if printf '%s\n' "$out" | grep -q 'warning: unused dependency'; then
            echo "error: unused dependency warning detected (features: ${feat:-none})" >&2
            exit 1
        fi
    done

# Run workspace architecture rules validation via arch-lint
arch-check:
    cargo test -p tools-architecture-tests

# Fail when the change since `base` touches crates/, action.yml, scripts/ or .github/workflows/ without CHANGELOG.md (waived by the skip-changelog label in `labels`, comma-separated)
changelog-check $base $labels="":
    cargo run -q -p tools -- changelog check --base "$base" --labels "$labels" --skip-label skip-changelog --changelog CHANGELOG.md --watch crates/ --watch action.yml --watch scripts/ --watch .github/workflows/

# Audit open GitHub issues against repository workflow rules
issues-check:
    cargo run -q -p tools -- issues check

# Audit the `uses:` references against [actions] in tools.toml (reads releases through `gh`)
actions-check:
    #!/usr/bin/env bash
    set -euo pipefail
    # --workflows takes directories only, so the root action.yml is scanned as a copy.
    root="$(mktemp -d)"
    trap 'rm -rf "${root}"' EXIT
    cp action.yml "${root}/"
    cargo run -q -p tools -- actions check --workflows .github/workflows --workflows .github/actions --workflows actions --workflows "${root}"

# Audit GitHub repository settings, labels, milestones and rulesets against tools.toml
repo-check:
    cargo run -q -p tools -- repo check

# Synchronize all GitHub repository configuration (settings, labels, milestones, rulesets) to match tools.toml
repo-sync:
    cargo run -q -p tools -- repo sync

# Synchronize GitHub repository settings only to match tools.toml
repo-settings-sync:
    cargo run -q -p tools -- repo settings sync

# Synchronize GitHub repository labels only to match tools.toml
repo-labels-sync:
    cargo run -q -p tools -- repo labels sync

# Synchronize GitHub repository milestones only to match tools.toml
repo-milestones-sync:
    cargo run -q -p tools -- repo milestones sync

# Synchronize GitHub repository rulesets only to match tools.toml
repo-rulesets-sync:
    cargo run -q -p tools -- repo rulesets sync

# Bootstrap and reconcile all repository configuration (settings, labels, milestones, rulesets)
repo-bootstrap: repo-sync

# Synchronize all GitHub repository configuration across an organization (or override owner)
org-sync org="":
    cargo run -q -p tools -- repo sync {{ if org != "" { "--org " + org } else { "" } }}

# Rewrite legacy issue labels to the configured taxonomy (writes; preview with `just issues-check`)
issues-migrate *args:
    cargo run -q -p tools -- issues migrate {{ args }}

# Print the planned Project Status moves without writing (exits 1 when there are any)
project-cards-check:
    cargo run -q -p tools -- project cards check

# Write the planned Project Status moves
project-cards-sync:
    cargo run -q -p tools -- project cards sync

# Print the drift of the Project settings against [github.project] without writing (exits 1 on drift)
project-settings-check:
    cargo run -q -p tools -- project settings check

# Reconcile the Project settings with [github.project]
project-settings-sync:
    cargo run -q -p tools -- project settings sync

# Open a PR bumping the version (major, minor, patch [--rc], rc, final, or X.Y.Z[-rc.N]) with `tools release bump`: `just release-bump minor --issue 90 [--dry-run]`
release-bump target *args:
    cargo run -q -p tools -- release bump {{target}} {{args}}

# File (or reuse) the version bump issue of a release with `tools release issue`: `just release-issue minor [--rc] [--base release/v0.3] [--parent N] [--dry-run]`
release-issue target *args:
    cargo run -q -p tools -- release issue {{target}} {{args}}
