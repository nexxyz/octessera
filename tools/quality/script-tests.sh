#!/usr/bin/env bash
# Runs the script tests listed in tools/quality/script-tests.txt.
#   script-tests.sh hook        every "both" entry (pre-push hook), after the coverage check
#   script-tests.sh ci <job>    every entry of that CI job
#   script-tests.sh check       fail when a tools/ or hardware/ test script is missing from the list or listed twice,
#                               a column is wrong, or a job - entry is not run by its runner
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

word_count() {
  awk -v path="$1" '{
    n = split($0, words, /[[:space:];"\047]+/)
    for (i = 1; i <= n; i++) { word = words[i]; sub(/^\.\//, "", word); if (word == path) count++ }
  } END { print count + 0 }' <<<"$2"
}

# True when a non-comment line of $2 names $1 by its repository path, or by its file name from the same directory.
mentions() {
  local path="$1" runner="$2" local_name=""
  [[ "${path%/*}" == "${runner%/*}" ]] && local_name="${path##*/}"
  awk -v path="$path" -v name="$local_name" '
    /^[[:space:]]*#/ { next }
    {
      n = split($0, words, /[^A-Za-z0-9_.\/-]+/)
      for (i = 1; i <= n; i++) {
        word = words[i]; sub(/^\.\//, "", word)
        if (word == path || substr(word, length(word) - length(path)) == "/" path) found = 1
        if (name != "" && (word == name || substr(word, length(word) - length(name)) == "/" name)) found = 1
      }
    } END { exit !found }' "$runner"
}

check() {
  local failed=0 job where command rest path runner listed depth commands="" ci_jobs
  local -A runner_of=() job_entries=()
  ci_jobs="$(grep -vE '^[[:space:]]*#' .github/workflows/ci.yml | grep -oE 'script-tests\.sh ci [A-Za-z0-9_]+' | awk '{ print $3 }' | sort -u)"
  while read -r job where rest; do
    rest="${rest%$'\r'}"
    [[ -z "$job" || "$job" == \#* ]] && continue
    if [[ "$job" == - ]]; then
      read -r path runner command <<<"$rest"
      if [[ "$where" != - || -z "$runner" || -n "$command" ]]; then
        echo "job - entry must read \"- - <test path> <runner path|manual>\": - $where $rest" >&2
        failed=1
      elif [[ -n "${runner_of[$path]+x}" ]]; then
        echo "script test listed twice in tools/quality/script-tests.txt: $path" >&2
        failed=1
      else
        runner_of[$path]="$runner"
      fi
      continue
    fi
    case "$where" in
      both | linux | windows) ;;
      *) echo "unknown where \"$where\" (both, linux or windows) for: $job $where $rest" >&2; failed=1 ;;
    esac
    if ! grep -qxF -- "$job" <<<"$ci_jobs" || ! grep -qxF -- "  $job:" .github/workflows/ci.yml; then
      echo "job \"$job\" is not a ci.yml job that runs script-tests.sh ci $job: $job $where $rest" >&2
      failed=1
    fi
    job_entries[$job]=1
    commands+="$rest"$'\n'
  done <"$manifest"

  while read -r job; do
    [[ -z "$job" || -n "${job_entries[$job]+x}" ]] && continue
    echo "ci.yml runs script-tests.sh ci $job, but no entry has job $job" >&2
    failed=1
  done <<<"$ci_jobs"

  for path in "${!runner_of[@]}"; do
    runner="${runner_of[$path]}"
    [[ "$runner" == manual ]] && continue
    if ! git ls-files --error-unmatch -- "$path" >/dev/null 2>&1; then
      echo "listed test does not exist: $path" >&2
      failed=1
      continue
    fi
    depth=0
    while :; do
      if [[ ! -f "$runner" ]] || ! mentions "$path" "$runner"; then
        echo "$runner does not run $path" >&2
        failed=1
        break
      fi
      [[ "$runner" == .github/workflows/* ]] && break
      (($(word_count "$runner" "$commands") > 0)) && break
      depth=$((depth + 1))
      if [[ -z "${runner_of[$runner]+x}" || "${runner_of[$runner]}" == manual || depth -gt 10 ]]; then
        echo "runner $runner of $path is neither listed nor run by a listed script or a workflow" >&2
        failed=1
        break
      fi
      path="$runner"
      runner="${runner_of[$runner]}"
    done
  done

  while read -r path; do
    listed="$(word_count "$path" "$commands")"
    [[ -n "${runner_of[$path]+x}" ]] && listed=$((listed + 1))
    [[ "${path##*/}" == test_*.py ]] && grep -qE -- "discover -s ${path%/*} " <<<"$commands" && listed=$((listed + 1))
    if ((listed > 1)); then
      echo "script test listed $listed times in tools/quality/script-tests.txt: $path" >&2
      failed=1
    fi
    ((listed > 0)) && continue
    echo "script test not listed in tools/quality/script-tests.txt: $path" >&2
    failed=1
  done < <(git ls-files tools hardware | grep -E '(^|/)test[-_][^/]*\.(sh|py|ps1|mjs)$')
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
