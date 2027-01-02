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

# A called workflow gets environment secrets only when it declares them and the caller passes them
# by name (#329); a missing line on either side shows up only on a push to the default branch.
CALLER="${ROOT_DIR}/.github/workflows/ci.yml"

for secret in AUDIT_APP_CLIENT_ID AUDIT_APP_PRIVATE_KEY; do
  if ! grep -A1 "^      ${secret}:$" "${WORKFLOW}" | grep -q 'required: false'; then
    echo "FAIL: ${WORKFLOW} does not declare ${secret} under workflow_call.secrets" >&2
    exit 1
  fi
  if ! grep -qF "      ${secret}: \${{ secrets.${secret} }}" "${CALLER}"; then
    echo "FAIL: ${CALLER} does not pass ${secret} by name" >&2
    exit 1
  fi
done

if grep -q '^ *secrets: *inherit' "${CALLER}"; then
  echo "FAIL: ${CALLER} must not pass 'secrets: inherit'" >&2
  exit 1
fi

echo "PASS: audit-repo secrets are declared and passed by name"
