#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
# shellcheck source=tools/pi-image/test-usb-gadget-fixture.sh
. "$SCRIPT_DIR/test-usb-gadget-fixture.sh"

root=$TEST_ROOT/storage-round-trip
prepare_storage_root "$root"
: > "$root/mounted"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
gadget=$root/config/usb_gadget/octessera
run_storage_action "$root" storage-start "$COMBINED_CONFIG" > "$root/setup-storage.log"
test -L "$gadget/configs/c.1/mass_storage.usb0"
test ! -e "$gadget/configs/c.1/midi.usb0"
test ! -e "$gadget/configs/c.1/uac2.usb0"
test ! -e "$root/mounted"
grep -q '^DEV=/dev/loop0$' "$root/storage.state"
grep -q '^WAS_MOUNTED=1$' "$root/storage.state"
assert_failed run_setup "$root" "$MIDI_CONFIG"
test -L "$gadget/configs/c.1/mass_storage.usb0"
test ! -e "$gadget/configs/c.1/midi.usb0"
assert_file_value fake-udc "$gadget/UDC"
test -e "$root/storage.state"
run_storage_action "$root" storage-stop "$COMBINED_CONFIG" > "$root/stop-storage.log"
test -L "$gadget/configs/c.1/midi.usb0"
test -L "$gadget/configs/c.1/uac2.usb0"
assert_file_value fake-udc "$gadget/UDC"
test -e "$root/mounted"
test ! -e "$root/storage.state"
test "$(head -n 1 "$root/mount.log")" = "-o ro,uid=pi,gid=pi,umask=002,nosuid,nodev,noexec /dev/loop0 $root/sd-card"
test -d "$root/sd-card/octessera/samples"
run_setup "$root" "$MIDI_CONFIG" > "$root/rebuild.log"
test -L "$gadget/configs/c.1/midi.usb0"
test ! -e "$gadget/configs/c.1/uac2.usb0"
assert_file_value fake-udc "$gadget/UDC"
run_teardown "$root" > "$root/teardown.log"
test ! -e "$gadget"

root=$TEST_ROOT/storage-dirty-after-transfer
prepare_storage_root "$root"
: > "$root/mounted"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
run_storage_action "$root" storage-start "$COMBINED_CONFIG" > "$root/setup-storage.log"
run_storage_action "$root" storage-stop "$COMBINED_CONFIG" FAKE_CARD_DIRTY=1 > "$root/stop-storage.log" 2>&1
grep -q 'was left dirty by the transfer' "$root/stop-storage.log"
grep -qx 'start --no-block octessera-sd-card.service' "$root/systemctl.log"
test ! -e "$root/mounted"
test ! -e "$root/storage.state"
test -L "$root/config/usb_gadget/octessera/configs/c.1/midi.usb0"

root=$TEST_ROOT/storage-stop-after-pull
prepare_storage_root "$root"
: > "$root/mounted"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
run_storage_action "$root" storage-start "$COMBINED_CONFIG" > "$root/setup-storage.log"
sed -i 's|^DEV=.*|DEV=/dev/octessera-test-pulled-card|' "$root/storage.state"
run_storage_action "$root" storage-stop "$COMBINED_CONFIG" > "$root/stop-storage.log" 2>&1
grep -q 'removed during the transfer' "$root/stop-storage.log"
test ! -e "$root/mounted"
test ! -e "$root/storage.state"
test -L "$root/config/usb_gadget/octessera/configs/c.1/midi.usb0"
test ! -e "$root/config/usb_gadget/octessera/configs/c.1/mass_storage.usb0"

root=$TEST_ROOT/storage-stop-unmountable
prepare_storage_root "$root"
: > "$root/mounted"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
run_storage_action "$root" storage-start "$COMBINED_CONFIG" > "$root/setup-storage.log"
assert_failed run_storage_action "$root" storage-stop "$COMBINED_CONFIG" FAKE_MOUNT_FAILURE=1
test ! -e "$root/mounted"
test ! -e "$root/storage.state"
test -L "$root/config/usb_gadget/octessera/configs/c.1/midi.usb0"
test ! -e "$root/config/usb_gadget/octessera/configs/c.1/mass_storage.usb0"

root=$TEST_ROOT/storage-slot-card
new_fake_configfs "$root"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
run_storage_action "$root" storage-start "$COMBINED_CONFIG" FAKE_BLKID_DEVICES='/dev/loop1 /dev/loop0' FAKE_SLOT_BLOCK=loop0 > "$root/setup-storage.log"
grep -q '^DEV=/dev/loop0$' "$root/storage.state"
test -L "$root/config/usb_gadget/octessera/configs/c.1/mass_storage.usb0"
run_storage_action "$root" storage-stop "$COMBINED_CONFIG" > "$root/stop-storage.log"
test ! -e "$root/storage.state"

root=$TEST_ROOT/storage-usb-drive-ignored
new_fake_configfs "$root"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
assert_failed run_storage_action "$root" storage-start "$COMBINED_CONFIG" FAKE_BLKID_DEVICES=/dev/loop1 FAKE_SLOT_BLOCK=loop0
test ! -e "$root/storage.state"
test ! -e "$root/config/usb_gadget/octessera/configs/c.1/mass_storage.usb0"
test -L "$root/config/usb_gadget/octessera/configs/c.1/midi.usb0"

root=$TEST_ROOT/storage-naming-restore-failure
prepare_storage_root "$root"
: > "$root/mounted"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
run_storage_action "$root" storage-start "$COMBINED_CONFIG" > "$root/setup-storage.log"
assert_failed run_storage_action "$root" storage-stop "$COMBINED_CONFIG" FAKE_MIDI_ID_ONLY=1
test -e "$root/mounted"
test ! -e "$root/storage.state"
test ! -e "$root/config/usb_gadget/octessera"

root=$TEST_ROOT/storage-unbind-failure
prepare_storage_root "$root"
: > "$root/mounted"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
run_storage_action "$root" storage-start "$COMBINED_CONFIG" > "$root/setup-storage.log"
gadget=$root/config/usb_gadget/octessera
rm "$gadget/UDC"
mkdir "$gadget/UDC"
assert_failed run_storage_action "$root" storage-stop "$COMBINED_CONFIG" FAKE_BOUND_UDC=fake-udc
test ! -e "$root/mounted"
test -e "$root/storage.state"
test -L "$gadget/configs/c.1/mass_storage.usb0"
test -d "$gadget/functions/mass_storage.usb0"
rm -rf "$gadget"

root=$TEST_ROOT/storage-cleanup-failure
prepare_storage_root "$root"
: > "$root/mounted"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
run_storage_action "$root" storage-start "$COMBINED_CONFIG" > "$root/setup-storage.log"
gadget=$root/config/usb_gadget/octessera
assert_failed run_storage_action "$root" storage-stop "$COMBINED_CONFIG" FAKE_RMDIR_FAILURE=1
test ! -e "$root/mounted"
test -e "$root/storage.state"
test -d "$gadget/functions/mass_storage.usb0"
rm -rf "$gadget"

root=$TEST_ROOT/storage-lock-held
prepare_storage_root "$root"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
lock_ready=$root/lock-ready
lock_release=$root/lock-release
flock "$root/lifecycle.lock" sh -c "printf ready > \"\$1\"; while [ -e \"\$1\" ] && [ ! -e \"\$2\" ]; do sleep 0.01; done" \
    sh "$lock_ready" "$lock_release" &
lock_holder=$!
while [ ! -e "$lock_ready" ]; do
    kill -0 "$lock_holder"
    sleep 0.01
done
assert_failed run_storage_action "$root" storage-start "$COMBINED_CONFIG"
test ! -e "$root/storage.state"
: > "$lock_release"
wait "$lock_holder"

root=$TEST_ROOT/host-role-cleanup
prepare_storage_root "$root"
: > "$root/mounted"
host_config=$root/host.json
write_config "$host_config" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":false,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"host"}}}'
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
run_storage_action "$root" storage-start "$COMBINED_CONFIG" > "$root/setup-storage.log"
run_storage_action "$root" storage-stop "$host_config" > "$root/stop-storage.log"
test -e "$root/mounted"
test ! -e "$root/storage.state"
test ! -e "$root/config/usb_gadget/octessera"

root=$TEST_ROOT/host-role-setup
prepare_storage_root "$root"
host_config=$root/host.json
write_config "$host_config" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":false,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"host"}}}'
assert_failed run_setup "$root" "$host_config"
test ! -e "$root/config/usb_gadget/octessera"
test ! -e "$root/storage.state"

root=$TEST_ROOT/host-role-start
prepare_storage_root "$root"
host_config=$root/host.json
write_config "$host_config" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":false,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"host"}}}'
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
assert_failed run_storage_action "$root" storage-start "$host_config"
test -e "$root/config/usb_gadget/octessera"
test ! -e "$root/storage.state"

root=$TEST_ROOT/storage-stop-without-state
prepare_storage_root "$root"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
assert_failed run_storage_action "$root" storage-stop "$COMBINED_CONFIG"
test -L "$root/config/usb_gadget/octessera/configs/c.1/midi.usb0"

root=$TEST_ROOT/storage-stop-with-malformed-state
prepare_storage_root "$root"
run_setup "$root" "$COMBINED_CONFIG" > "$root/setup-normal.log"
printf '%s\n' 'DEV=/dev/loop0' > "$root/storage.state"
assert_failed run_storage_action "$root" storage-stop "$COMBINED_CONFIG"
test -L "$root/config/usb_gadget/octessera/configs/c.1/midi.usb0"
