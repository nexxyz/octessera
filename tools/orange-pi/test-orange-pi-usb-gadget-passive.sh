#!/bin/sh
set -eu

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
# shellcheck source=tools/orange-pi/test-orange-pi-usb-gadget-fixture.sh
. "$SCRIPT_DIR/test-orange-pi-usb-gadget-fixture.sh"

assert_refused_missing_udc() {
    if run_setup_command "$1" midi > "$1/setup.log" 2>&1; then
        printf 'setup accepted a board without the Orange UDC: %s\n' "$1" >&2
        exit 1
    fi
    grep -F -q 'UDC was not found: musb-hdrc.4.auto' "$1/setup.log"
}

root=$TEST_ROOT/no-gadget
new_fake_configfs "$root"
run_setup_command "$root" none > "$root/setup.log"
test ! -e "$root/config/usb_gadget/octessera-orange-pi"
root=$TEST_ROOT/invalid-config
new_fake_configfs "$root"
assert_failed run_setup_command "$root" invalid
root=$TEST_ROOT/malformed-config
new_fake_configfs "$root"
cp "$TEST_ROOT/config-malformed.json" "$TEST_ROOT/config-invalid.json"
assert_failed run_setup_command "$root" invalid
root=$TEST_ROOT/unknown-usb-config
new_fake_configfs "$root"
cp "$TEST_ROOT/config-unknown-usb.json" "$TEST_ROOT/config-invalid.json"
assert_failed run_setup_command "$root" invalid
root=$TEST_ROOT/existing
new_fake_configfs "$root"
mkdir "$root/config/usb_gadget/octessera-orange-pi"
assert_failed run_setup "$root" midi
root=$TEST_ROOT/prebound
new_fake_configfs "$root"
mkdir "$root/config/usb_gadget/other-gadget"
printf 'musb-hdrc.4.auto\n' > "$root/config/usb_gadget/other-gadget/UDC"
assert_failed run_setup "$root" midi
root=$TEST_ROOT/missing-udc
mkdir -p "$root/config/usb_gadget" "$root/udc"
assert_refused_missing_udc "$root"
root=$TEST_ROOT/mass-storage
new_fake_configfs "$root"
assert_failed run_setup "$root" mass-storage
root=$TEST_ROOT/mismatch
new_fake_configfs "$root"
run_setup "$root" midi > /dev/null
gadget=$root/config/usb_gadget/octessera-orange-pi
grep -F -q musb-hdrc.4.auto "$gadget/UDC"
run_teardown "$root" > /dev/null
root=$TEST_ROOT/unexpected-udc
mkdir -p "$root/config/usb_gadget" "$root/udc/other-udc"
assert_refused_missing_udc "$root"
bind_line=$(grep -n "printf .*\"\$UDC\" > \"\$GADGET/UDC\"" "$SCRIPT" | cut -d: -f1)
link_line=$(grep -n "ln -s .\\\$GADGET/functions" "$SCRIPT" | tail -n 1 | cut -d: -f1)
test -n "$bind_line" && test -n "$link_line" && test "$bind_line" -gt "$link_line"
