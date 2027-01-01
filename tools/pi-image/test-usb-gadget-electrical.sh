#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
# shellcheck source=tools/pi-image/test-usb-gadget-fixture.sh
. "$SCRIPT_DIR/test-usb-gadget-fixture.sh"

real_flock=$(command -v flock)
cat > "$FAKE_BIN/flock" <<EOF
#!/bin/sh
if "$real_flock" -n 9; then
    printf '%s: free\n' "\$*" >> "\$FAKE_FLOCK_CALLS"
    exit 0
fi
printf '%s: held\n' "\$*" >> "\$FAKE_FLOCK_CALLS"
exec "$real_flock" 9
EOF
chmod +x "$FAKE_BIN/flock"

root=$TEST_ROOT/concurrency
new_fake_configfs "$root"
started=$root/hold-started
release=$root/hold-release
calls=$root/modprobe-calls
lock_calls=$root/flock-calls
export FAKE_FLOCK_CALLS="$lock_calls"
run_setup "$root" "$AUDIO_CONFIG" FAKE_HOLD_STARTED="$started" FAKE_HOLD_RELEASE="$release" FAKE_MODPROBE_CALLS="$calls" > "$root/first.log" 2>&1 &
first_pid=$!
while [ ! -e "$started" ]; do sleep 0.01; done
run_setup "$root" "$AUDIO_CONFIG" FAKE_HOLD_STARTED="$started" FAKE_HOLD_RELEASE="$release" FAKE_MODPROBE_CALLS="$calls" > "$root/second.log" 2>&1 &
second_pid=$!
while [ "$(wc -l < "$lock_calls")" -lt 2 ]; do
    kill -0 "$second_pid"
    sleep 0.01
done
test "$(cat "$lock_calls")" = '-w 2 9: free
-w 2 9: held'
test "$(wc -l < "$calls" | tr -d '[:space:]')" -eq 1
: > "$release"
wait "$first_pid"
wait "$second_pid"
run_teardown "$root" > "$root/teardown.log"
test ! -e "$root/config/usb_gadget/octessera"
