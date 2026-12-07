#!/usr/bin/env bash
# Run one CI step, capture everything, and report a failure back to the commit.
#
#   scripts/ci-run.sh <label> <command> [args...]
#
# Works on Linux, macOS and Windows (Git Bash, which is preinstalled on the
# GitHub Windows runners), so every platform reports failures the same way.
set -uo pipefail

LABEL="${1:-step}"
shift

LOG="${BANU_CI_LOG:-/tmp/banu-ci-step.log}"
mkdir -p "$(dirname "$LOG")" 2>/dev/null || LOG=/tmp/banu-ci-step.log
: > "$LOG"

"$@" 2>&1 | tee -a "$LOG"
STATUS=${PIPESTATUS[0]}

if [ "$STATUS" -ne 0 ]; then
  echo "✗ ${LABEL} (exit ${STATUS})"
  bash "$(dirname "$0")/report-ci.sh" "$LOG" "$LABEL" || true
else
  echo "✓ ${LABEL}"
fi

exit "$STATUS"
