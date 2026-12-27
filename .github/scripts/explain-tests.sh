#!/usr/bin/env bash
# Shows which tests failed and why, on the run's page and next to the lines in the pull request.
# Usage: explain-tests.sh <what `cargo test` printed>
set -euo pipefail
log=$1
[ -f "$log" ] || exit 0 # it didn't get as far as the tests
summary=${GITHUB_STEP_SUMMARY:-/dev/stdout}

{
  echo "### Tests that failed"
  echo
  sed -n 's/^test \(.*\) \.\.\. FAILED.*/- `\1`/p' "$log" | sort -u
  echo
  echo '```'
  # From each failed test's own output to the end of the list, without the tests that passed.
  awk '/^failures:/ { on = 1 } on' "$log" | head -c 20000
  echo '```'
} >> "$summary"

# thread 'name' (123) panicked at src/db.rs:12:5:
# what went wrong
tr -d '\r' < "$log" | tr '\\' '/' | awk '
  match($0, /panicked at [^ ]+:[0-9]+:[0-9]+:$/) {
    split(substr($0, RSTART + 12, RLENGTH - 13), at, ":")
    if ((getline why) > 0) { gsub(/%/, "%25", why); printf "::error file=%s,line=%s::%s\n", at[1], at[2], why }
  }'
