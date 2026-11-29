#!/usr/bin/env bash
# When the gateway stays unreachable, octessera-network-health brings the saved
# Wi-Fi profile back up: the reconnect and the stack reset both ask NetworkManager
# for the saved connection, since a bare device connect with no AP in sight fails.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
source_script="$root/tools/pi-image/stage4-octessera/files/root/usr/local/bin/octessera-network-health"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/state"
export STUB_LOG="$work/calls"

cat >"$work/bin/stub" <<'EOF'
#!/bin/sh
echo "$(basename "$0") $*" >> "$STUB_LOG"
case "$(basename "$0") $*" in
    "nmcli -t -f TYPE,AUTOCONNECT connection show") echo "802-11-wireless:yes" ;;
    "nmcli -t -f NAME,TYPE connection show") echo "Home Wi-Fi:802-11-wireless" ;;
    "nmcli -t -f NAME,TYPE,AUTOCONNECT connection show") echo "Home Wi-Fi:802-11-wireless:yes" ;;
    "nmcli -g 802-11-wireless.hidden"*) echo "no" ;;
    "nmcli device connect"*)
        echo "Error: A 'wireless' setting is required if no AP path was given." >&2
        exit 10 ;;
    "systemctl is-active --quiet"*) exit 3 ;;
    "systemctl is-active"*) echo "active" ;;
esac
EOF
chmod +x "$work/bin/stub"
for command in nmcli systemctl ip ping iw vcgencmd uptime modprobe sleep; do
    cp "$work/bin/stub" "$work/bin/$command"
done

script="$work/octessera-network-health"
sed -e "s|^PATH=.*|PATH=$work/bin:\$PATH|" \
    -e "s|^LOG_DIR=.*|LOG_DIR=$work/log|" \
    -e "s|^STATE_DIR=.*|STATE_DIR=$work/state|" \
    -e "s|^WIFI_OFF_FILE=.*|WIFI_OFF_FILE=$work/wifi-off|" \
    "$source_script" >"$script"
[ "$(grep -c "$work" "$script")" -eq 4 ] || { echo "FAIL: test could not redirect the script's paths" >&2; exit 1; }

fail() {
    echo "FAIL: $1" >&2
    cat "$STUB_LOG" >&2
    exit 1
}

run_check() {
    : >"$STUB_LOG"
    sh "$script" || fail "the health check exited non-zero"
}

expect_reconnect() {
    grep -qxF "nmcli connection up Home Wi-Fi ifname wlan0" "$STUB_LOG" \
        || fail "$1 did not bring the saved connection up"
    if grep -q "^nmcli device connect" "$STUB_LOG"; then fail "$1 still used device connect"; fi
}

run_check
if grep -q "^nmcli connection up" "$STUB_LOG"; then fail "the first miss already reconnected"; fi

run_check
expect_reconnect "the reconnect step"
grep -q "recovery=wifi_reconnect" "$work/log/network-health.log" || fail "the reconnect was not logged"

run_check
grep -q "^modprobe brcmfmac" "$STUB_LOG" || fail "the third miss did not reset the stack"
expect_reconnect "the stack reset"

echo "network health checks passed"
