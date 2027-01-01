#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
premount_script="$root/userpatches/overlay/etc/initramfs-tools/scripts/init-premount/octessera-orange-boot-splash"
initramfs_shell="${OCTESSERA_INITRAMFS_SHELL:-/usr/lib/klibc/bin/sh}"

[[ -x "$initramfs_shell" ]] || { echo "The Orange init-premount test needs the initramfs shell $initramfs_shell (klibc-utils)." >&2; exit 1; }
command -v python3 >/dev/null 2>&1 || { echo "The Orange init-premount test needs python3." >&2; exit 1; }
command -v setsid >/dev/null 2>&1 || { echo "The Orange init-premount test needs setsid." >&2; exit 1; }

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

helper="$work/oled-logo"
cat > "$helper" <<'EOF'
#!/usr/bin/env python3
import os
import sys
import time

with open(os.environ["OCTESSERA_TEST_HELPER_PID"], "w") as handle:
    handle.write(str(os.getpid()))
while not os.path.exists(os.environ["OCTESSERA_TEST_WATCHDOG_STARTED"]):
    time.sleep(0.01)
time.sleep(float(os.environ["OCTESSERA_TEST_HELPER_SECONDS"]))
open(os.environ["OCTESSERA_TEST_HELPER_FINISHED"], "w").close()
sys.exit(0)
EOF
chmod 0755 "$helper"

script="$work/premount"
sed \
    -e "s|/usr/local/sbin/octessera-orange-oled-logo|$helper|g" \
    -e "s|/usr/bin/python3|$(command -v python3)|g" \
    -e "s|/usr/bin/setsid|$(command -v setsid)|g" \
    -e "s|/bin/sh -c|$initramfs_shell -c|" \
    -e "s|/dev/kmsg|$work/kmsg|" \
    "$premount_script" > "$script"
grep -qF "$helper boot-static" "$script" || { echo "The init-premount helper invocation changed; update this test." >&2; exit 1; }
watchdog_seconds="$(sed -n 's/.* -c "sleep \([0-9][0-9]*\); kill .*/\1/p' "$script")"
[[ "$watchdog_seconds" =~ ^[1-5]$ ]] || { echo "The init-premount watchdog must wait one whole number of seconds from 1 to 5, found '$watchdog_seconds'." >&2; exit 1; }

run_premount() {
    local helper_seconds="$1"
    local watchdog_wait="$2"
    local outcome="$3"
    local description="$4"
    local status
    local helper_pid

    rm -f "$work/helper.pid" "$work/helper.finished" "$work/watchdog.started"
    sed "s| -c \"sleep [0-9]*; | -c \": > $work/watchdog.started; $watchdog_wait; |" "$script" > "$work/premount-case"
    set +e
    OCTESSERA_TEST_HELPER_PID="$work/helper.pid" OCTESSERA_TEST_HELPER_SECONDS="$helper_seconds" \
        OCTESSERA_TEST_HELPER_FINISHED="$work/helper.finished" \
        OCTESSERA_TEST_WATCHDOG_STARTED="$work/watchdog.started" \
        timeout --kill-after=2 60 setsid "$initramfs_shell" "$work/premount-case" > "$work/premount.out" 2>&1
    status=$?
    set -e
    if [[ "$status" != 0 ]]; then
        echo "Orange init-premount splash $description exited with status $status." >&2
        cat "$work/premount.out" >&2
        exit 1
    fi
    if [[ "$outcome" == finished && ! -e "$work/helper.finished" ]]; then
        echo "Orange init-premount splash $description was stopped before it finished." >&2
        exit 1
    fi
    if [[ "$outcome" == stopped && -e "$work/helper.finished" ]]; then
        echo "Orange init-premount splash $description ran to its end." >&2
        exit 1
    fi
    [[ -s "$work/helper.pid" ]] || { echo "Orange init-premount splash $description never started the helper." >&2; exit 1; }
    helper_pid="$(cat "$work/helper.pid")"
    if kill -0 "$helper_pid" 2>/dev/null; then
        echo "Orange init-premount splash $description left the helper running." >&2
        kill -KILL "$helper_pid" 2>/dev/null || true
        exit 1
    fi
    printf 'Orange init-premount splash %s passed\n' "$description"
}

run_premount 0 'sleep 600' finished 'with a helper faster than the watchdog'
run_premount 600 "while [ ! -s $work/helper.pid ]; do sleep 0.05; done" stopped 'with a helper the watchdog must stop'

printf 'Orange init-premount splash tests passed\n'
