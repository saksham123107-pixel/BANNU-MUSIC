#!/usr/bin/env bash
# Post a CI failure log back to the commit as comments.
#
# Why: raw Actions log downloads and artifacts are served from blob storage that
# some networks cannot reach, while api.github.com is reachable. Commit comments
# make build output readable from anywhere (git log / the GitHub UI / an agent).
#
# The log is posted in chunks so nothing useful is cut away — a Gradle failure
# needs both the compiler errors (early) and the exception (late).
#
# Usage: scripts/report-ci.sh <logfile> [label]
set -uo pipefail

LOG="${1:-/dev/null}"
LABEL="${2:-CI}"
CHUNK=$((50000))   # GitHub comment limit is 65536 chars

CLEAN=$(mktemp 2>/dev/null || echo /tmp/banu-clean.log)
ERR=$(mktemp 2>/dev/null || echo /tmp/banu-report.err)
posted=0
posts_failed=0

post() { # post <bodyfile> <n> <total>
  local file="$1" n="$2" total="$3"
  if [ "$posted" -eq 0 ] && [ "$total" -gt 1 ]; then
    local title
    title="$(printf '**%s failed** (part %s/%s)\n\n' "$LABEL" "$n" "$total")"
    printf '%s' "$title" | cat - "$file" > "$file.tmp" && mv "$file.tmp" "$file"
  fi
  if ! command -v gh >/dev/null 2>&1 || [ -z "${GITHUB_REPOSITORY:-}" ] || [ -z "${GITHUB_SHA:-}" ]; then
    echo "--- report $n/$total (no gh/ctx, printing) ---"
    cat "$file"
    return 0
  fi
  if gh api -X POST "repos/${GITHUB_REPOSITORY}/commits/${GITHUB_SHA}/comments" \
       -F body=@"$file" >/dev/null 2>"$ERR"; then
    echo "reported part $n/$total to commit ${GITHUB_SHA}"
    posts_failed=0
  else
    echo "could not post commit comment $n/$total:"
    cat "$ERR"
    posts_failed=1
  fi
}

if [ ! -s "$LOG" ]; then
  printf '**%s failed** — no log captured.\n' "$LABEL" > "$CLEAN"
else
  # Strip ANSI colours and backticks-in-code fences, then keep everything.
  sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g' "$LOG" | sed 's/```/` ` `/g' > "$CLEAN"
fi

SIZE=$(wc -c < "$CLEAN" | tr -d ' ')
PARTS=1
if [ "$SIZE" -gt "$CHUNK" ]; then
  # Split on line boundaries so each comment holds a readable code block.
  rm -rf "${CLEAN}.parts" && mkdir -p "${CLEAN}.parts"
  awk -v dir="${CLEAN}.parts" -v lim="$CHUNK" '
    BEGIN { n = 1 }
    {
      line = $0
      len = length(line) + 1
      if (bytes + len > lim && bytes > 0) { n++; bytes = 0; close(file) }
      if (bytes == 0) { file = sprintf("%s/part%02d", dir, n) }
      print line >> file
      bytes += len
    }
    END { print n }
  ' "$CLEAN" > "${CLEAN}.count"
  PARTS=$(cat "${CLEAN}.count")
  # Cap the number of comments so one bad build cannot spam the commit.
  [ "$PARTS" -gt 4 ] && PARTS=4
fi

if [ "$PARTS" -le 1 ]; then
  { printf '**%s failed**\n\n```\n' "$LABEL"; cat "$CLEAN"; printf '\n```\n'; } > "${CLEAN}.body"
  post "${CLEAN}.body" 1 1
else
  n=0
  for part in "${CLEAN}.parts"/part*; do
    n=$((n + 1))
    [ "$n" -gt "$PARTS" ] && break
    { printf '\n```\n'; cat "$part"; printf '\n```\n'; } > "${part}.body"
    post "${part}.body" "$n" "$PARTS"
  done
fi
