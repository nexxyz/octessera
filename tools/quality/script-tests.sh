#!/usr/bin/env bash
# Runs the script tests listed in tools/quality/script-tests.txt.
#   script-tests.sh hook        every "both" entry (pre-push hook), after the coverage check
#   script-tests.sh ci <job>    every entry of that CI job
#   script-tests.sh check       fail when a tools/ or hardware/ test script is missing from the list or listed twice
#   script-tests.sh list <hook|job>
set -uo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
manifest="$root/tools/quality/script-tests.txt"
cd "$root" || exit 1

entries() {
  local selector="$1" job where command
  while read -r job where command; do
    command="${command%$'\r'}"
    [[ -z "$job" || "$job" == \#* || "$job" == - ]] && continue
    if [[ "$selector" == hook && "$where" == both ]] || [[ "$job" == "$selector" ]]; then
      printf '%s\n' "$command"
    fi
  done <"$manifest"
}

check() {
  local failed=0 path listed lines
  lines="$(grep -vE '^[[:space:]]*(#|$)' "$manifest")"
  while read -r path; do
    listed="$(awk -v path="$path" '{
      n = split($0, words, /[[:space:];"\047]+/)
      for (i = 1; i <= n; i++) { word = words[i]; sub(/^\.\//, "", word); if (word == path) count++ }
    } END { print count + 0 }' <<<"$lines")"
    [[ "$(basename "$path")" == test_*.py ]] && grep -qE -- "discover -s $(dirname "$path") " <<<"$lines" && listed=$((listed + 1))
    if ((listed > 1)); then
      echo "script test listed $listed times in tools/quality/script-tests.txt: $path" >&2
      failed=1
    fi
    ((listed > 0)) && continue
    echo "script test not listed in tools/quality/script-tests.txt: $path" >&2
    failed=1
  done < <(git ls-files tools hardware | grep -E '(^|/)test[-_][^/]*\.(sh|py|ps1)$')
  return "$failed"
}

run() {
  local failed=0 ran=0 command
  [[ "$1" == hook ]] && { check || failed=1; }
  while IFS= read -r command; do
    ran=$((ran + 1))
    printf '\n> %s\n' "$command"
    bash -c "$command" </dev/null || { echo "FAILED: $command" >&2; failed=1; }
  done < <(entries "$1")
  ((ran > 0)) || { echo "no script tests listed for: $1" >&2; return 1; }
  return "$failed"
}

usage() { echo "usage: $0 hook | ci <job> | check | list <hook|job>" >&2; exit 2; }

case "${1:-}" in
  hook) run hook ;;
  ci) [[ -n "${2:-}" ]] || usage; run "$2" ;;
  check) check ;;
  list) [[ -n "${2:-}" ]] || usage; entries "$2" ;;
  *) usage ;;
esac
