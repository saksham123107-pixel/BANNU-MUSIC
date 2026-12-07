#!/usr/bin/env bash
# Post a CI failure log back to the commit as a comment.
# Exists because some environments can read api.github.com but not the
# blob-storage URLs that raw Actions logs are served from.
#
# Usage: scripts/report-ci.sh <logfile> [label]
set -uo pipefail

LOG="${1:-/dev/null}"
LABEL="${2:-CI}"
LIMIT=58000

if [ ! -s "$LOG" ]; then
  BODY="**${LABEL} failed** — no log captured."
else
  # keep the tail (where the compiler/test errors are) and fence it as code
  TRUNC=$(tail -c "$LIMIT" "$LOG")
  BODY="**${LABEL} failed**

\`\`\`
${TRUNC}
\`\`\`"
fi

if ! command -v gh >/dev/null 2>&1; then
  echo "$BODY"
  exit 0
fi

echo "$BODY" | gh api -X POST \
  "repos/${GITHUB_REPOSITORY}/commits/${GITHUB_SHA}/comments" \
  -F body=@- >/dev/null 2>&1 \
  && echo "reported to commit ${GITHUB_SHA}" \
  || { echo "could not post comment; dumping log instead"; echo "$BODY"; }
