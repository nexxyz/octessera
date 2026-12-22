#!/usr/bin/env bash

# 11. Explicit initramfs handling installs the current static hook inputs before refreshing the image.
new_fixture
run_provision explicit
expect_rc "sc6-unselected" 1
expect_err_match "sc6-unselected" "initramfs octessera/initrd.img-<kernel>"
if [ -e "$FAKE_STATE/update-initramfs.log" ]; then
  printf 'FAIL[sc6-unselected]: rebuilt an initramfs the boot config does not select\n' >&2
  exit 1
fi
if [ -e "$FIXTURE/etc/systemd/system/octessera.service" ] || ! grep -qxF 'dtoverlay=disable-bt' "$FIXTURE/boot/firmware/config.txt"; then
  printf 'FAIL[sc6-unselected]: provisioning changed the fixture before rejecting the boot config\n' >&2
  exit 1
fi
pass "explicit initramfs rebuild fails when the boot config selects no octessera initramfs"

selected_initramfs_fixture() {
  new_fixture
  mkdir -p "$FIXTURE/boot/firmware/octessera" "$FIXTURE/etc/initramfs/post-update.d"
  printf 'initramfs octessera/initrd.img-6.1.0-test-rpi-v8 followkernel\r\n' >> "$FIXTURE/boot/firmware/config.txt"
  printf '%s\n' previous > "$FIXTURE/boot/firmware/octessera/initrd.img-6.1.0-test-rpi-v8"
  printf '#!/bin/sh\n' > "$FIXTURE/etc/initramfs/post-update.d/z50-raspi-firmware"
  chmod 755 "$FIXTURE/etc/initramfs/post-update.d/z50-raspi-firmware"
}

selected_initramfs_fixture
FAKE_UPDATE_INITRAMFS_FAIL=1 run_provision explicit
expect_rc "sc6-failed" 1
expect_err_match "sc6-failed" "update-initramfs failed"
if ! printf 'previous\n' | cmp -s - "$FIXTURE/boot/firmware/octessera/initrd.img-6.1.0-test-rpi-v8"; then
  printf 'FAIL[sc6-failed]: a failed rebuild changed the selected firmware initramfs\n' >&2
  exit 1
fi
if [ -e "$FIXTURE/boot/firmware/octessera/initrd.img-6.1.0-test-rpi-v8.bak" ] || [ -e "$FIXTURE/boot/firmware/octessera/initrd.img-6.1.0-test-rpi-v8.new" ]; then
  printf 'FAIL[sc6-failed]: a failed rebuild left a .bak or .new file\n' >&2
  exit 1
fi
assert_mode "sc6-failed" "$FIXTURE/etc/initramfs/post-update.d/z50-raspi-firmware" 755
pass "a failed initramfs rebuild keeps the selected image and restores the firmware hook"

selected_initramfs_fixture
run_provision explicit
expect_rc "sc6" 75
if grep -q "firmware hook executable" "$FAKE_STATE/update-initramfs.log"; then
  printf 'FAIL[sc6]: the raspi-firmware hook was not masked during the rebuild\n' >&2
  exit 1
fi
assert_mode "sc6" "$FIXTURE/etc/initramfs/post-update.d/z50-raspi-firmware" 755
if [ -e "$FIXTURE/boot/firmware/octessera/initrd.img-6.1.0-test-rpi-v8.new" ]; then
  printf 'FAIL[sc6]: the rebuild left a .new file\n' >&2
  exit 1
fi
assert_log_contains "sc6" "update-initramfs.log" "^update-initramfs -c -k 6.1.0-test-rpi-v8$"
if ! printf 'rebuilt 6.1.0-test-rpi-v8\n' | cmp -s - "$FIXTURE/boot/firmware/octessera/initrd.img-6.1.0-test-rpi-v8"; then
  printf 'FAIL[sc6]: the selected firmware initramfs is not the rebuilt one\n' >&2
  exit 1
fi
if ! printf 'previous\n' | cmp -s - "$FIXTURE/boot/firmware/octessera/initrd.img-6.1.0-test-rpi-v8.bak"; then
  printf 'FAIL[sc6]: the replaced firmware initramfs has no byte backup\n' >&2
  exit 1
fi
assert_file "sc6" "$FIXTURE/etc/initramfs-tools/modules"
assert_contains "sc6" "$FIXTURE/etc/initramfs-tools/modules" "^spi-bcm2835$"
assert_contains "sc6" "$FIXTURE/etc/initramfs-tools/modules" "^spidev$"
assert_contains "sc6" "$FIXTURE/boot/firmware/config.txt" "^dtparam=spi=on$"
assert_not_contains "sc6" "$FIXTURE/boot/firmware/config.txt" "^auto_initramfs="
assert_file "sc6" "$FIXTURE/etc/initramfs-tools/hooks/octessera-boot-splash"
assert_file "sc6" "$FIXTURE/etc/initramfs-tools/scripts/init-premount/octessera-boot-splash"
if ! cmp -s "$FIXTURE/etc/initramfs-tools/hooks/octessera-boot-splash" "$ROOT/tools/pi-image/stage4-octessera/files/root/etc/initramfs-tools/hooks/octessera-boot-splash"; then
  printf 'FAIL[sc6]: explicit initramfs rebuild installed a stale hook\n' >&2
  exit 1
fi
if ! cmp -s "$FIXTURE/etc/initramfs-tools/scripts/init-premount/octessera-boot-splash" "$ROOT/tools/pi-image/stage4-octessera/files/root/etc/initramfs-tools/scripts/init-premount/octessera-boot-splash"; then
  printf 'FAIL[sc6]: explicit initramfs rebuild installed a stale script\n' >&2
  exit 1
fi
pass "explicit initramfs rebuild installs current static inputs and refreshes the selected image"
