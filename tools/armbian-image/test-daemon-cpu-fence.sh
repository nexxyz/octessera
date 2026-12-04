#!/usr/bin/env bash
set -euo pipefail

# System daemons share CPU 0 with the app's runtime thread, off the audio callback (1) and the
# DSP workers (2-3); bluealsa, which encodes audio, stays on 2-3. NetworkManager and wpa_supplicant run on every
# core: on CPU 0 the Raspberry's Wi-Fi scans failed and the link dropped. This pins every drop-in so none can drop out quietly.
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
pi_units="$root/tools/pi-image/stage4-octessera/files/root/etc/systemd/system"
orange_units="$root/userpatches/overlay/etc/systemd/system"
fail() { echo "Daemon CPU fence test failed: $*" >&2; exit 1; }

declare -A body=(
  [zero]=$'[Service]\nAllowedCPUs=0'
  [zero_nice]=$'[Service]\nNice=10\nAllowedCPUs=0'
  [bluealsa]=$'[Service]\nNice=10\nCPUAffinity=2 3'
  [slice]=$'[Slice]\nAllowedCPUs=0'
)
common=(
  "systemd-udevd.service:zero" "dbus.service:zero" "cron.service:zero" "systemd-journald.service:zero"
  "NetworkManager-dispatcher.service:zero" "bluetooth.service:zero" "systemd-logind.service:zero" "systemd-timesyncd.service:zero" "ssh.service:zero"
  "bluealsa-aplay.service:zero" "getty@.service:zero" "user.slice:slice" "bluealsa.service:bluealsa"
  "fstrim.service:zero" "logrotate.service:zero" "systemd-tmpfiles-clean.service:zero"
)
pi=("${common[@]}" "polkit.service:zero_nice" "avahi-daemon.service:zero_nice" "ModemManager.service:zero"
  "udisks2.service:zero" "triggerhappy.service:zero")
orange=("${common[@]}" "rsyslog.service:zero" "systemd-resolved.service:zero" "systemd-networkd.service:zero"
  "aw859a-bluetooth.service:zero" "aw859a-wifi.service:zero")

check_board() {
  local name="$1" fences="$2"
  shift 2
  local entry unit kind expected found
  for entry in "$@"; do
    unit="${entry%%:*}"
    kind="${entry#*:}"
    expected="${body[$kind]}"
    found="$(grep -F "/$unit.d/10-octessera-background.conf" <<< "$fences" || true)"
    [[ -n "$found" && -f "$found" ]] || fail "$name has no CPU fence for $unit"
    [[ "$(cat "$found")" == "$expected" ]] || fail "$name $unit fence is not: ${expected//$'\n'/ }"
  done
  while IFS= read -r found; do
    unit="$(basename "$(dirname "$found")")"
    unit="${unit%.d}"
    printf '%s\n' "$@" | grep -q "^$unit:" || fail "$name has an unexpected CPU fence for $unit"
  done <<< "$fences"
}

# The Raspberry installs the fences its install manifest names, from its own tree or the Orange's.
raspberry_fences="$(awk -v pi="$root/tools/pi-image/stage4-octessera/files/root" -v orange="$root/userpatches/overlay" \
  '$1 !~ /^#/ && $4 ~ /[.]d[/]10-octessera-background[.]conf$/ { print ($3 == "shared" ? orange : pi) "/" $4 }' \
  "$root/tools/pi-image/stage4-octessera/files/install-manifest")"
while IFS= read -r found; do
  grep -qxF "$found" <<< "$raspberry_fences" || fail "the Raspberry install manifest does not name $found"
done < <(find "$pi_units" -path '*.d/10-octessera-background.conf' -print)
check_board Raspberry "$raspberry_fences" "${pi[@]}"
check_board Orange "$(find "$orange_units" -path '*.d/10-octessera-background.conf' -print)" "${orange[@]}"

# shellcheck disable=SC2016
grep -qF 'done < <(grep -v '"'^#'"' "$STAGE_FILES/install-manifest")' "$root/tools/pi-image/stage4-octessera/02-setup-service/00-run.sh" || fail "the Raspberry image does not install its manifest"
grep -qx 'install_manifest_files both' "$root/tools/pi/provision/provision.sh" || fail "Raspberry provisioning does not install its manifest"
# Every tracked file in the Raspberry image tree is one the install manifest names.
image_tree=tools/pi-image/stage4-octessera/files/root
image_paths="$(awk '$1 !~ /^#/ && $3 == "image" { print $4 }' "$root/tools/pi-image/stage4-octessera/files/install-manifest")"
tracked_files="$(git -C "$root" ls-files -- "$image_tree")"
[[ -n "$tracked_files" ]] || fail "git lists no tracked files under $image_tree"
while IFS= read -r tracked; do
  grep -qxF "${tracked#"$image_tree/"}" <<< "$image_paths" || fail "the Raspberry install manifest does not name $tracked"
done <<< "$tracked_files"
# shellcheck disable=SC2016
grep -qF 'for dropin in "$overlay_dir"/etc/systemd/system/*.d/10-octessera-background.conf; do' "$root/userpatches/customize-image.sh" || fail "the Orange image does not install every fence"
# Every Octessera unit except the app itself carries the fence in its own [Service] section.
service_on_cpu0() {
  awk '/^\[/ { in_service = ($0 == "[Service]") } in_service && $0 == "AllowedCPUs=0" { found = 1 } END { exit !found }' "$1"
}
for unit in "$pi_units"/octessera*.service "$orange_units"/octessera*.service; do
  [[ "$(basename "$unit")" == octessera.service ]] && continue
  service_on_cpu0 "$unit" || fail "$unit does not set AllowedCPUs=0 in its [Service] section"
done
grep -qxF 'ExecStartPost=-/bin/systemctl set-property --runtime init.scope AllowedCPUs=0' \
  "$pi_units/octessera-performance-governor.service" || fail "the Raspberry does not keep systemd itself on CPU 0"
grep -qxF 'ExecStartPre=+-/bin/systemctl set-property --runtime init.scope AllowedCPUs=0' \
  "$orange_units/octessera.service" || fail "the Orange does not keep systemd itself on CPU 0"
# Both boards run ksoftirqd above the runtime thread's SCHED_FIFO 1.
# shellcheck disable=SC2016
ksoftirqd_above_runtime='for pid in $(pgrep -x "ksoftirqd/[0-9]+"); do chrt -f -p 2 "$pid"; done'"'"
# They set it before every start, so a board updated in place gets it without a reboot.
for unit in "$pi_units/octessera.service" "$orange_units/octessera.service" \
  "$root/tools/pi/provision/files/etc/systemd/system/octessera.service.template"; do
  grep -qxF "ExecStartPre=+-/bin/sh -c '$ksoftirqd_above_runtime" "$unit" \
    || fail "$unit does not run ksoftirqd at SCHED_FIFO 2"
done

# The Orange demotes its HDMI interrupt thread, whose hot-plug EDID reads preempt the runtime thread on CPU 0.
grep -qxF "ExecStartPre=+-/bin/sh -c 'for pid in \$(pgrep -x \"irq/[0-9]+-6000000[.]hdmi\"); do chrt -o -p 0 \"\$pid\"; done'"   "$orange_units/octessera.service" || fail "the Orange does not demote its HDMI interrupt thread"

printf 'Daemon CPU fence tests passed for both images\n'
