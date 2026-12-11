#!/usr/bin/env bash
# When the gateway stays unreachable, octessera-network-health brings the saved
# Wi-Fi profile back up by UUID: the reconnect and the stack reset both ask NetworkManager
# for the saved client connection, never a hand-made access-point profile, since a
# bare device connect with no AP in sight fails.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
source_script="$root/tools/pi-image/stage4-octessera/files/root/usr/local/bin/octessera-network-health"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/state"
export STUB_LOG="$work/calls"
export ACCESS_POINT=0b9c1c52-4f4e-4b7b-9b4e-6b8f2b0a0001 HOME_WIFI=5d0e3f1a-2c6b-4a8e-8f3d-1e2a3b4c0002

cat >"$work/bin/stub" <<'EOF'
#!/bin/sh
echo "$(basename "$0") $*" >> "$STUB_LOG"
case "$(basename "$0") $*" in
    "nmcli -t -f UUID,TYPE,AUTOCONNECT connection show")
        echo "$ACCESS_POINT:802-11-wireless:yes"
        echo "$HOME_WIFI:802-11-wireless:yes" ;;
    "nmcli -g 802-11-wireless.mode connection show uuid $ACCESS_POINT") echo "ap" ;;
    "nmcli -g 802-11-wireless.mode"*) echo "infrastructure" ;;
    "nmcli -g 802-11-wireless.hidden"*) echo "no" ;;
    "nmcli -g 802-11-wireless.ssid connection show uuid $HOME_WIFI") echo "Home" ;;
    "nmcli -t -f SSID dev wifi list --rescan no") cat "$STUB_LOG.visible" 2>/dev/null || true ;;
    "nmcli -g GENERAL.STATE device show wlan0")
        count=$(cat "$STUB_LOG.polls" 2>/dev/null || echo 0)
        echo $((count + 1)) > "$STUB_LOG.polls"
        [ "$count" -lt "${UNAVAILABLE_POLLS:-0}" ] && echo "20 (unavailable)" || echo "30 (disconnected)" ;;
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
    grep -qxF "nmcli --wait 30 connection up uuid $HOME_WIFI ifname wlan0" "$STUB_LOG" \
        || fail "$1 did not bring the saved connection up"
    if grep -q "^nmcli device connect" "$STUB_LOG"; then fail "$1 still used device connect"; fi
    if grep -q "connection up uuid $ACCESS_POINT" "$STUB_LOG"; then fail "$1 brought an access-point profile up"; fi
}

run_check
if grep -q "^nmcli connection up" "$STUB_LOG"; then fail "the first miss already reconnected"; fi

run_check
expect_reconnect "the reconnect step"
grep -q "recovery=wifi_reconnect" "$work/log/network-health.log" || fail "the reconnect was not logged"

export UNAVAILABLE_POLLS=3
rm -f "$STUB_LOG.polls"
run_check
grep -qxF "modprobe -r brcmfmac_wcc brcmfmac brcmutil" "$STUB_LOG" || fail "the third miss did not unload the Wi-Fi driver with its vendor module"
grep -qxF "modprobe brcmfmac" "$STUB_LOG" || fail "the third miss did not reload the Wi-Fi driver"
grep -qxF "modprobe brcmfmac_wcc" "$STUB_LOG" || fail "the third miss did not reload the Wi-Fi vendor module"
[ "$(cat "$STUB_LOG.polls")" -eq 4 ] || fail "the stack reset did not wait for wlan0 to leave unavailable"
if grep -q "still unavailable" "$work/log/network-health.log"; then fail "a wlan0 that came up was logged as unavailable"; fi
expect_reconnect "the stack reset"

export UNAVAILABLE_POLLS=99
rm -f "$work/state/fail-count" "$work/state/wifi-stack-recovery-at"
run_check
run_check
run_check
grep -q "still unavailable after 15s" "$work/log/network-health.log" || fail "a wlan0 that never came up was not logged"
expect_reconnect "the stack reset with wlan0 still unavailable"
export UNAVAILABLE_POLLS=0

printf 'Other\n' >"$STUB_LOG.visible"
rm -f "$work/state/fail-count" "$work/state/wifi-stack-recovery-at"
run_check
grep -qF "reason=no_saved_network_in_range visible_ssids=1 fail_count=1" "$work/log/network-health.log" \
    || fail "a scan without the saved network did not log its skip with the visible count"
[ "$(cat "$work/state/out-of-range-count")" -eq 1 ] || fail "an out-of-range skip reset its count"
run_check
if grep -q "connection up" "$STUB_LOG"; then fail "the second out-of-range miss already reconnected"; fi
run_check
expect_reconnect "the third out-of-range miss"
date +%s >"$work/state/wifi-stack-recovery-at"
for miss in 4 5 6 7 8 9 10 11 12; do
    run_check
    if grep -q "^modprobe" "$STUB_LOG"; then fail "out-of-range miss $miss reset the Wi-Fi stack"; fi
    if [ $((miss % 3)) -eq 0 ]; then
        expect_reconnect "out-of-range miss $miss"
    elif grep -q "connection up" "$STUB_LOG"; then
        fail "out-of-range miss $miss reconnected between the every-third reconnects"
    fi
done
grep -qF "reason=no_saved_network_in_range visible_ssids=1 fail_count=11" "$work/log/network-health.log" \
    || fail "the out-of-range count stopped climbing"

rm -f "$work/state/fail-count" "$work/state/out-of-range-count" "$work/state/wifi-stack-recovery-at"
for miss in 1 2 3 4 5; do
    run_check
    if grep -q "^modprobe" "$STUB_LOG"; then fail "out-of-range miss $miss reset the Wi-Fi stack before the sixth"; fi
done
run_check
grep -qxF "modprobe -r brcmfmac_wcc brcmfmac brcmutil" "$STUB_LOG" || fail "the sixth out-of-range miss did not reset the Wi-Fi stack"
grep -qF "recovery=wifi_stack_reset reason=no_saved_network_in_range out_of_range_count=6" "$work/log/network-health.log" \
    || fail "the out-of-range stack reset was not logged"
expect_reconnect "the out-of-range stack reset"
for miss in 7 8 9 10 11 12; do
    run_check
    if grep -q "^modprobe" "$STUB_LOG"; then fail "out-of-range miss $miss reset the Wi-Fi stack within the hour"; fi
done
echo $(($(date +%s) - 3601)) >"$work/state/wifi-stack-recovery-at"
run_check
if grep -q "^modprobe" "$STUB_LOG"; then fail "a later miss in the same out-of-range streak reset the Wi-Fi stack again"; fi
printf 'Other\nHome\n' >"$STUB_LOG.visible"
run_check
printf 'Other\n' >"$STUB_LOG.visible"
for miss in 1 2 3 4; do
    run_check
    if grep -q "^modprobe" "$STUB_LOG"; then fail "miss $miss of a new out-of-range streak reset the Wi-Fi stack before the sixth"; fi
done
run_check
grep -qxF "modprobe brcmfmac" "$STUB_LOG" || fail "the sixth miss of a new out-of-range streak did not reset the Wi-Fi stack"

rm -f "$work/state/fail-count" "$work/state/out-of-range-count" "$work/state/wifi-stack-recovery-at"
printf 'Other\n' >"$STUB_LOG.visible"
run_check
run_check
printf 'Other\nHome\n' >"$STUB_LOG.visible"
run_check
if grep -q "connection up" "$STUB_LOG"; then fail "the first in-range miss after an out-of-range streak reconnected"; fi
run_check
expect_reconnect "the second in-range miss after an out-of-range streak"
if grep -q "^modprobe" "$STUB_LOG"; then fail "the second in-range miss reset the Wi-Fi stack"; fi
run_check
grep -qF "recovery=wifi_stack_reset fail_count=3" "$work/log/network-health.log" || fail "the third in-range miss did not reset the stack"

flicker() {
    rm -f "$work/state/fail-count" "$work/state/out-of-range-count" "$work/state/wifi-stack-recovery-at"
    : >"$work/reconnects"
    for _ in 1 2 3 4; do
        for state in $1; do
            if [ "$state" = out ]; then printf 'Other\n' >"$STUB_LOG.visible"; else printf 'Other\nHome\n' >"$STUB_LOG.visible"; fi
            run_check
            if grep -q "^modprobe" "$STUB_LOG"; then fail "a flickering saved network ($1) reset the Wi-Fi stack"; fi
            if grep -q "connection up" "$STUB_LOG"; then echo x >>"$work/reconnects"; fi
        done
    done
    [ -s "$work/reconnects" ] || fail "a saved network flickering in and out of the scan ($1) never reconnected"
}
flicker "out out in"
flicker "out in"

printf '3\n' >"$work/state/fail-count"
: >"$work/wifi-off"
run_check
grep -q "reason=wifi_off" "$work/log/network-health.log" || fail "a switched-off radio did not skip recovery"
[ "$(cat "$work/state/fail-count")" -eq 0 ] || fail "a switched-off radio kept the fail count"
rm -f "$work/wifi-off"

printf 'Other\nHome\n' >"$STUB_LOG.visible"
rm -f "$work/state/fail-count"
run_check
run_check
expect_reconnect "a reconnect with the saved network in the scan"

echo "network health checks passed"
