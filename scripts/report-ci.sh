#!/usr/bin/env bash
# Post a CI failure log back to the commit as a comment.
#
# Why: raw Actions log downloads are served from blob storage that some
# networks cannot reach, while api.github.com is reachable. A commit comment
# makes build output readable from anywhere (git log / the GitHub UI / an agent).
#
# Usage: scripts/report-ci.sh <logfile> [label]
set -uo pipefail

LOG="${1:-/dev/null}"
LABEL="${2:-CI}"
LIMIT="${3:-55000}"   # GitHub comment limit is 65536 chars

BODY_FILE="$(mktemp 2>/dev/null || echo /tmp/banu-report.md)"

if [ ! -s "$LOG" ]; then
  printf '**%s failed** — no log captured.\n' "$LABEL" > "$BODY_FILE"
else
  # Compilers print the useful lines first (`e:` / `error`) and Gradle buries
  # them under stack traces, so keep the error lines *and* the tail.
  {
    printf '**%s failed**\n\n' "$LABEL"
    printf '```\n'
    grep -E "^(e: |error(\[[A-Z0-9]+\])?:|FAILED|panicked|assertion|\s*--> )" "$LOG" 2>/dev/null \
      | head -60 | sed 's/```/` ` `/g'
    printf '\n```\n\n```\n'
    tail -c "$LIMIT" "$LOG" | sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' | sed 's/```/` ` `/g'
    printf '\n```\n'
  } > "$BODY_FILE"
fi

if ! command -v gh >/dev/null 2>&1 || [ -z "${GITHUB_REPOSITORY:-}" ] || [ -z "${GITHUB_SHA:-}" ]; then
  echo "--- report (no gh/ctx, printing) ---"
  cat "$BODY_FILE"
  exit 0
fi

ERR="$(mktemp 2>/dev/null || echo /tmp/banu-report.err)"
if gh api -X POST "repos/${GITHUB_REPOSITORY}/commits/${GITHUB_SHA}/comments" \
     -F body=@"$BODY_FILE" >/dev/null 2>"$ERR"; then
  echo "reported failure to commit ${GITHUB_SHA}"
else
  echo "could not post commit comment:"
  cat "$ERR"
  echo "--- log ---"
  cat "$BODY_FILE"
fi
