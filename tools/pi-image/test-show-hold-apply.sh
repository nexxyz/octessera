#!/usr/bin/env bash
# Live Show Mode counts powered time, not wall-clock time: drive both boards'
# octessera-show-hold-apply through start, ticks, a reboot, a restart and End
# with stubbed systemd, rfkill and nmcli, and check the timers it asks for.
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin"
cat >"$work/bin/stub" <<'EOF'
#!/bin/sh
echo "$(basename "$0") $*" >> "$STUB_LOG"
during="$STUB_LOG.during-$(basename "$0")"
if [ -e "$during" ]; then sh "$during"; rm -f "$during"; fi
case "$(basename "$0")" in nmcli|rfkill) if [ -e "$STUB_LOG.radio-fails" ]; then exit 1; fi ;; esac
EOF
chmod +x "$work/bin/stub"
for command in nmcli systemctl systemd-run rfkill flock; do
    cp "$work/bin/stub" "$work/bin/$command"
done
# The uptime stands still, as it does when both passes of a run fall in one tick of it.
real_cut="$(command -v cut)"
cat >"$work/bin/cut" <<EOF
#!/bin/sh
for last; do :; done
if [ "\$last" = /proc/uptime ]; then echo 1000.00; else exec "$real_cut" "\$@"; fi
EOF
chmod +x "$work/bin/cut"
# The script reads a show as `stat -c '%i %Y'` of its length: a during-stat hook runs right after
# that read, as a Start renamed into place just after it would land.
real_stat="$(command -v stat)"
cat >"$work/bin/stat" <<EOF
#!/bin/sh
"$real_stat" "\$@" && status=0 || status=\$?
during="\$STUB_LOG.during-stat"
if [ "\$2" = '%i %Y' ] && [ -e "\$during" ]; then sh "\$during"; rm -f "\$during"; fi
exit \$status
EOF
chmod +x "$work/bin/stat"
export STUB_LOG="$work/log"
script=""
dir=""

fail() {
    echo "FAIL: $script: $1" >&2
    cat "$STUB_LOG" >&2
    exit 1
}

apply() {
    : >"$STUB_LOG"
    PATH="$work/bin:$PATH" OCTESSERA_SHOW_HOLD_DIR="$dir" sh "$script" "$@"
}

expect() {
    grep -qF -- "$1" "$STUB_LOG" || fail "expected '$1'"
}

show_id() {
    stat -c '%i %Y' "$dir/length"
}

start_show() {
    printf '%s\n' "$1" >"$dir/length"
    touch -d @1000 "$dir/length"
}

check_board() {
    script="$1"
    dir="$work/hold-$2"
    mkdir -p "$dir"

    start_show 172800
    apply
    expect "rfkill block wlan"
    expect "systemctl stop octessera-show-hold-release-*.timer"
    expect "--unit=octessera-show-hold-release-"
    expect "--on-active=300"
    expect "tick 300 $(show_id)"
    if [ -e "$dir/elapsed" ]; then fail "a fresh show banked time"; fi

    touch "$STUB_LOG.radio-fails"
    apply || fail "a failing nmcli or rfkill stopped the apply"
    rm "$STUB_LOG.radio-fails"
    expect "--on-active=300"

    apply tick 300 "$(show_id)"
    [ "$(sed -n 2p "$dir/elapsed")" = 300 ] || fail "a tick did not bank its five minutes"

    printf '%s\n%s\n' "$(show_id)" 172600 >"$dir/elapsed"
    apply
    expect "rfkill block wlan"
    expect "--on-active=200"

    apply tick 200 "$(show_id)"
    expect "rfkill unblock wlan"
    if [ -e "$dir/length" ] || [ -e "$dir/elapsed" ]; then fail "an expired show left its files"; fi

    start_show 5000
    local old_show
    old_show="$(show_id)"
    printf '%s\n%s\n' "$old_show" 4000 >"$dir/elapsed"
    touch -d @2000 "$dir/length"
    apply tick 600 "$old_show"
    expect "--on-active=300"

    rm "$dir/length"
    apply
    expect "rfkill unblock wlan"
    if [ -e "$dir/elapsed" ]; then fail "End left banked time behind"; fi

    # Start and End written while a run is applying, which the path unit does not see.
    echo "echo 3600 >'$dir/length'" >"$STUB_LOG.during-rfkill"
    apply
    expect "rfkill block wlan"
    expect "--on-active=300"

    echo "rm -f '$dir/length'" >"$STUB_LOG.during-systemd-run"
    apply
    [ "$(grep rfkill "$STUB_LOG" | tail -n 1)" = "rfkill unblock wlan" ] ||
        fail "End during a run left the radio blocked"

    # A new length written while a run arms its timer: the second pass arms one too, under a
    # name of its own, as the first pass's unit may still be loaded.
    start_show 3600
    echo "echo 7200 >'$dir/length'" >"$STUB_LOG.during-systemd-run"
    apply
    [ "$(grep -o -- '--unit=[^ ]*' "$STUB_LOG" | sort -u | wc -l)" = 2 ] ||
        fail "the two passes did not arm two timers under two names"
    rm "$dir/length"
    apply

    # A Start landing just after a pass read no show: the pass must not remove it as an old
    # show's file, and the next pass starts the show.
    echo "echo 3600 >'$dir/length'" >"$STUB_LOG.during-stat"
    apply
    [ -e "$dir/length" ] || fail "a Start landing during a run was removed"
    expect "rfkill block wlan"
    expect "--on-active=300"
    rm "$dir/length"
    apply
}

check_board "$root/tools/pi-image/stage4-octessera/files/root/usr/local/sbin/octessera-show-hold-apply" raspberry
expect "systemctl start octessera-network-health.timer"
check_board "$root/userpatches/overlay/usr/local/sbin/octessera-show-hold-apply" orange
echo "show-hold apply checks passed"
