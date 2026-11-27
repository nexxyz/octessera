#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=tools/armbian-image/validation-assertions.sh
source "$root/tools/armbian-image/validation-assertions.sh"
orange="$root/userpatches/overlay"
raspberry="$root/tools/pi-image/stage4-octessera/files/root"

check_board() {
  local tree="$1" owner="$2" profile="$3"
  local tmpfiles="$tree/etc/tmpfiles.d/octessera-setup-request.conf"
  for required in "$tmpfiles" "$tree/etc/octessera/setup-profile" "$tree/usr/local/share/octessera-setup-ui/index.html"; do
    [[ -f "$required" && ! -L "$required" ]] || { echo "Missing setup source: $required" >&2; exit 1; }
  done
  grep -qxF "$profile" "$tree/etc/octessera/setup-profile"
  grep -qxF "d /run/octessera-setup-request 0711 root root -" "$tmpfiles"
  grep -qxF "d /run/octessera-setup-request/inbox 0700 $owner $owner -" "$tmpfiles"
  grep -qxF "d /run/octessera-setup-status 0750 root $owner -" "$tmpfiles"
  [[ "$(wc -l < "$tmpfiles")" == 3 ]]
  grep -qE '^ReadWritePaths=(.* )?(/run|/run/octessera-setup-request/inbox)( |$)' "$tree/etc/systemd/system/octessera.service"
}

coordinator="$orange/usr/local/sbin/octessera-setup"
config="$orange/usr/local/lib/octessera/setup_config.py"
http="$orange/usr/local/lib/octessera/setup_http.py"
hotspot="$orange/usr/local/lib/octessera/setup_hotspot.py"
status="$orange/usr/local/lib/octessera/setup_status.py"
join="$orange/usr/local/lib/octessera/setup_wifi_join.py"
setup_unit="$orange/etc/systemd/system/octessera-setup.service"
path_unit="$orange/etc/systemd/system/octessera-setup-request.path"
for required in "$coordinator" "$config" "$http" "$hotspot" "$status" "$join" "$setup_unit" "$path_unit" "$orange/usr/local/share/octessera-setup-ui/js/app.js" "$orange/usr/local/share/octessera-setup-ui/css/styles.css"; do
  [[ -f "$required" && ! -L "$required" ]] || { echo "Missing setup source: $required" >&2; exit 1; }
done
grep -qFx 'User=root' "$setup_unit"
grep -qFx 'Group=root' "$setup_unit"
grep -qFx 'NoNewPrivileges=no' "$setup_unit"
grep -qFx 'RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6 AF_NETLINK AF_PACKET' "$setup_unit"
grep -qFx 'ProtectSystem=yes' "$setup_unit"
grep -qFx 'KillMode=mixed' "$setup_unit"
if grep -q '^ReadWritePaths=' "$setup_unit"; then exit 1; fi
octessera_reject_file_match 'Setup coordinator must not restart NetworkManager or log secrets.' -Eiq 'systemctl.*restart|print\(|logger|systemd\.journal|systemd-cat|wpa_passphrase|psk=' "$coordinator" "$config" "$http" "$status"
octessera_reject_file_match 'Setup hotspot and Wi-Fi join must not restart NetworkManager or log secrets.' -Eiq 'systemctl.*restart|print\(|logger|systemd\.journal|systemd-cat' "$hotspot" "$join"

check_board "$orange" octessera-runtime orange-pi-zero-2w
check_board "$raspberry" pi raspberry-pi-zero-2w

python3 -m py_compile "$coordinator" "$config" "$http" "$hotspot" "$status" "$join"

echo "Setup layer units, runtime directories, and secret logging tests passed."
