#!/usr/bin/env bash
set -euo pipefail

# Tests the `Validate config path` step in `.github/workflows/audit-repo.yml`
# directly by extracting its `run:` block so the test never drifts from CI.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORKFLOW="${ROOT_DIR}/.github/workflows/audit-repo.yml"

extract_validation_script() {
  awk '
    /- name: Validate config path/ { in_step = 1; next }
    in_step && /run: \|/ { in_run = 1; next }
    in_run {
      if (/^          /) {
        sub(/^          /, "")
        print
      } else {
        exit
      }
    }
  ' "${WORKFLOW}"
}

SCRIPT_BODY="$(extract_validation_script)"
if [ -z "${SCRIPT_BODY}" ]; then
  echo "FAIL: could not extract 'Validate config path' script from ${WORKFLOW}" >&2
  exit 1
fi

run_check() {
  local config_path="$1"
  CONFIG_PATH="${config_path}" bash -c "${SCRIPT_BODY}" >/dev/null 2>&1
}

assert_rejects() {
  local config_path="$1"
  if run_check "${config_path}"; then
    echo "FAIL: expected rejection for CONFIG_PATH='${config_path}'" >&2
    exit 1
  fi
}

assert_accepts() {
  local config_path="$1"
  if ! run_check "${config_path}"; then
    echo "FAIL: expected acceptance for CONFIG_PATH='${config_path}'" >&2
    exit 1
  fi
}

# Rejected paths
assert_rejects ""
assert_rejects "/etc/passwd"
assert_rejects "/tools.toml"
assert_rejects "-tools.toml"
assert_rejects "--help"
assert_rejects ".."
assert_rejects "../tools.toml"
assert_rejects "a/../tools.toml"
assert_rejects "a/.."

# Accepted paths
assert_accepts "tools.toml"
assert_accepts ".github/repo-audit-fixture/tools.toml"
assert_accepts "sub/dir/tools.toml"
assert_accepts "tools..toml"
assert_accepts "my-dir/tools.toml"

echo "PASS: audit-repo config path validation tests (14 cases)"
