#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
staging="${1:-$root/userpatches/overlay/usr/share/octessera}"
projection="${2:-$root/target/save-documents/pi}"
system_source="$projection/system.json"
patch_source="$projection/default.patch.json"

[[ -f "$system_source" && ! -L "$system_source" ]] || { echo "Missing native Pi System projection: $system_source" >&2; exit 1; }
[[ -f "$patch_source" && ! -L "$patch_source" ]] || { echo "Missing native Pi Patch projection: $patch_source" >&2; exit 1; }

system_output="$staging/defaults/pi-system.json"
patch_output="$staging/defaults/pi-default.patch.json"
sample_output_root="$staging/samples/files"
rm -f -- "$system_output" "$patch_output"
rm -rf -- "$staging/samples"
mkdir -p "$(dirname "$system_output")"
install -m 0644 "$system_source" "$system_output"
install -m 0644 "$patch_source" "$patch_output"
python3 "$root/tools/samples/sample_library.py" \
  --repository-root "$root" \
  --media-destination "$sample_output_root" \
  --metadata-destination "$staging/samples"
printf 'Staged Pi System/Patch documents and complete sample library under %s\n' "$staging"
