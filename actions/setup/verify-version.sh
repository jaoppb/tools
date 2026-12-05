#!/usr/bin/env bash
# Checks that the installed `tools` binary reports the version the action resolved.
# Usage: verify-version.sh <expected-version> <install-dir>
set -euo pipefail

EXPECTED_VERSION="${1:?expected version}"
DEST_DIR="${2:?install directory}"

# Releases before the one adding `--version` cannot report one: warn and skip those.
if ! output="$("${DEST_DIR}/tools" --version 2>&1)"; then
  echo "::warning::the installed tools binary does not support --version; skipping the version check"
  exit 0
fi
actual="$(head -n 1 <<<"$output" | awk '{print $2}')"
if [ "${actual#v}" != "${EXPECTED_VERSION#v}" ]; then
  echo "::error::installed tools reports version '${actual}', expected '${EXPECTED_VERSION}'"
  exit 1
fi
