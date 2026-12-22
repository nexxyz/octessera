#!/usr/bin/env bash
# Fixture-root tests for tools/pi/provision/provision.sh.
# Runs the real provisioning script against a synthetic target root (SYSROOT)
# with fake host commands injected via PATH. Never touches the real host.
# Subshell exports (SC2030/SC2031) are intentional: each scenario isolates env.
# shellcheck disable=SC2030,SC2031
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
PROVISION_SRC="$ROOT/tools/pi/provision/provision.sh"

for tool in python3 curl flock sha256sum unzip install sed tee stat chmod chown rm grep; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "SKIP: missing required host tool: $tool"
    exit 0
  fi
done

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
REAL_PATH="$PATH"

PACKAGE="$TMP/package"
mkdir -p "$PACKAGE"
ln -s "$ROOT/tools/pi/provision/files" "$PACKAGE/files"
ln -s "$ROOT/tools/pi-image/stage4-octessera/files/root" "$PACKAGE/root"
ln -s "$ROOT/tools/pi-image/stage4-octessera/files/boot" "$PACKAGE/boot"
ln -s "$ROOT/tools/pi-image/stage4-octessera/files/install-manifest" "$PACKAGE/install-manifest"
ln -s "$ROOT/userpatches/overlay" "$PACKAGE/overlay"
ln -s "$ROOT/tools/device-update" "$PACKAGE/device-update"
ln -s "$ROOT/tools/storage" "$PACKAGE/storage"
cp "$PROVISION_SRC" "$PACKAGE/provision.sh"

FAKE_BIN="$TMP/fake-bin"
mkdir -p "$FAKE_BIN"

cat > "$FAKE_BIN/sudo" <<'EOF'
#!/bin/sh
if [ -z "${SYSROOT:-}" ] || [ -z "${PACKAGE:-}" ]; then
  echo "fake sudo requires SYSROOT and PACKAGE" >&2
  exit 99
fi
for arg in "$@"; do
  case "$arg" in
    /dev/null) continue ;;
    /etc/*|/etc|/usr/*|/usr|/boot/*|/boot|/opt/*|/opt|/home/*|/home|/var/*|/var)
      norm=$(readlink -f "$arg" 2>/dev/null || printf '%s' "$arg")
      case "$norm" in
        "$SYSROOT"|"$SYSROOT"/*)
          ;;
        *)
          echo "HOST WRITE ATTEMPT: $arg" | tee -a "$FAKE_STATE/sudo-host-writes.log" >&2
          exit 99
          ;;
      esac
      ;;
  esac
done
case "${1:-}" in
  */usr/local/sbin/octessera-usb-role)
    role="$2"
    role_line=host
    [ "$role" = gadget ] && role_line=peripheral
    config="$SYSROOT/boot/firmware/config.txt"
    if ! awk -v role_line="$role_line" '
      BEGIN { section = ""; roles = 0; error = 0 }
      {
        if ($0 ~ /^\[all\]$/) {
          section = "all"
        } else if ($0 ~ /^\[[^]]+\]$/) {
          section = "other"
        }
        if (section == "all" && $0 ~ /^[[:space:]]*dtoverlay=dwc2,dr_mode=(peripheral|host)[[:space:]]*$/) {
          if ($0 != "dtoverlay=dwc2,dr_mode=peripheral" && $0 != "dtoverlay=dwc2,dr_mode=host") {
            error = 1
          }
          roles++
          if (roles == 1) {
            print "dtoverlay=dwc2,dr_mode=" role_line
          }
          next
        }
        print
      }
      END { exit error || roles != 1 }
    ' "$config" > "$config.tmp"; then
      rm -f "$config.tmp"
      exit 1
    fi
    mv "$config.tmp" "$config"
    echo "usb-role $*" >> "$FAKE_STATE/usb-role.log"
    exit 0
    ;;
esac
exec "$@"
EOF

cat > "$FAKE_BIN/systemctl" <<'EOF'
#!/bin/sh
echo "systemctl $*" >> "$FAKE_STATE/systemctl.log"
case "${1:-}" in
  mask)
    for a in "$@"; do
      case "$a" in
        *.service) echo "$a" >> "$FAKE_STATE/masked" ;;
      esac
    done
    ;;
  is-enabled)
    unit=""
    for a in "$@"; do
      case "$a" in
        *.service) unit="$a" ;;
      esac
    done
    if grep -qxF "$unit" "$FAKE_STATE/masked"; then
      echo masked
    else
      echo disabled
    fi
    ;;
esac
exit 0
EOF

cat > "$FAKE_BIN/getent" <<'EOF'
#!/bin/sh
if [ "${1:-}" = passwd ] && [ "${2:-}" = pi ]; then
  echo "pi:x:$(id -u):$(id -g):,,,:/home/pi:/bin/bash"
  exit 0
fi
exit 2
EOF

cat > "$FAKE_BIN/pinctrl" <<'EOF'
#!/bin/sh
echo "pinctrl $*" >> "$FAKE_STATE/pinctrl.log"
if [ "${FAKE_PINCTRL_OUTPUT:-}" = unsafe ]; then
  echo "GPIO14 = alt3"
  echo "GPIO15 = alt3"
else
  echo "GPIO14 = input"
  echo "GPIO15 = input"
fi
exit 0
EOF

cat > "$FAKE_BIN/update-initramfs" <<'EOF'
#!/bin/sh
echo "update-initramfs $*" >> "$FAKE_STATE/update-initramfs.log"
hook="$SYSROOT/etc/initramfs/post-update.d/z50-raspi-firmware"
if [ -x "$hook" ]; then
  echo "firmware hook executable" >> "$FAKE_STATE/update-initramfs.log"
fi
if [ "${FAKE_UPDATE_INITRAMFS_FAIL:-}" = 1 ]; then
  exit 1
fi
if [ "${1:-}" = -c ] && [ "${2:-}" = -k ]; then
  printf 'rebuilt %s\n' "$3" > "$SYSROOT/boot/initrd.img-$3"
fi
exit 0
EOF

for fake in iw nmcli chown visudo apt-get; do
  cat > "$FAKE_BIN/$fake" <<EOF
#!/bin/sh
echo "$fake \$*" >> "\$FAKE_STATE/$fake.log"
exit 0
EOF
done

chmod +x "$FAKE_BIN"/*

new_fixture() {
  FIXTURE="$(mktemp -d "$TMP/fixture-XXXXXX")"
  mkdir -p "$FIXTURE/boot/firmware" "$FIXTURE/home/pi/presets" "$FIXTURE/etc/octessera" "$FIXTURE/etc/bluetooth" "$FIXTURE/etc/avahi"
  printf '%s\n' '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":false,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}' > "$FIXTURE/home/pi/presets/system.json"
  printf '%s\n' '{"kind":"octessera.patch","schemaVersion":2,"runtimeConfig":{}}' > "$FIXTURE/home/pi/presets/default.patch.json"
  printf '%s\n' 'root:x:0:' 'pi:x:1000:' 'input:x:104:' > "$FIXTURE/etc/group"
  printf '# fixture boot config\narm_64bit=1\ndtoverlay=disable-bt\n' > "$FIXTURE/boot/firmware/config.txt"
  printf '[Policy]\nAutoEnable=true\n' > "$FIXTURE/etc/bluetooth/main.conf"
  printf '[server]\nuse-ipv6=yes\n[wide-area]\nenable-wide-area=yes\n[publish]\npublish-workstation=yes\n' > "$FIXTURE/etc/avahi/avahi-daemon.conf"
  printf 'console=serial0,115200 console=tty1 root=/dev/mmcblk0p2 rootfstype=ext4 elevator=deadline fsck.repair=yes rootwait quiet\n' \
    > "$FIXTURE/boot/firmware/cmdline.txt"
  FAKE_STATE="$(mktemp -d "$TMP/state-XXXXXX")"
  export FAKE_STATE
}

boot_managed_role() {
  awk '
    /^\[all\]$/ { section = "all"; next }
    /^\[[^]]+\]$/ { section = "other"; next }
    section == "all" && /^dtoverlay=dwc2,dr_mode=/ { print; exit }
  ' "$FIXTURE/boot/firmware/config.txt"
}

RC=0
run_provision() {
  local mode="${1:-default}"
  set +e
  (
    export SYSROOT="$FIXTURE"
    export PACKAGE="$PACKAGE"
    export BOARD_PROFILE=raspberry-pi-zero-2w
    export SERVICE=octessera.service
    unset UPDATE_INITRAMFS
    case "$mode" in
      default) ;;
      explicit) export UPDATE_INITRAMFS=1 ;;
      *) echo "unknown fixture provisioning mode: $mode" >&2; exit 2 ;;
    esac
    export REMOTE_REPO="${REMOTE_REPO_VALUE:-/home/pi/octessera-dev}"
    export PATH="$FAKE_BIN:$REAL_PATH"
    sh "$PACKAGE/provision.sh"
  ) > "$TMP/last.out" 2> "$TMP/last.err"
  RC=$?
  set -e
}

expect_rc() {
  local label="$1" expected="$2"
  if [ "$RC" -ne "$expected" ]; then
    printf 'FAIL[%s]: expected exit %s, got %s\n' "$label" "$expected" "$RC" >&2
    sed 's/^/  err: /' "$TMP/last.err" >&2
    exit 1
  fi
}

expect_err_match() {
  local label="$1" pattern="$2"
  if ! grep -q "$pattern" "$TMP/last.err"; then
    printf 'FAIL[%s]: stderr missing %s\n' "$label" "$pattern" >&2
    exit 1
  fi
}

assert_file() {
  local label="$1" path="$2"
  if [ ! -f "$path" ]; then
    printf 'FAIL[%s]: missing %s\n' "$label" "$path" >&2
    exit 1
  fi
}

assert_mode() {
  local label="$1" path="$2" mode="$3" actual
  actual="$(stat -c '%a' "$path" 2>/dev/null || echo missing)"
  if [ "$actual" != "$mode" ]; then
    printf 'FAIL[%s]: %s mode %s, expected %s\n' "$label" "$path" "$actual" "$mode" >&2
    exit 1
  fi
}

assert_contains() {
  local label="$1" path="$2" pattern="$3"
  if ! grep -q "$pattern" "$path"; then
    printf 'FAIL[%s]: %s missing %s\n' "$label" "$path" "$pattern" >&2
    exit 1
  fi
}

assert_not_contains() {
  local label="$1" path="$2" pattern="$3"
  if grep -q "$pattern" "$path"; then
    printf 'FAIL[%s]: %s contains %s\n' "$label" "$path" "$pattern" >&2
    exit 1
  fi
}

assert_shutdown_policy() {
  local label="$1" path="$2"
  if [ "$(stat -c '%a' "$path")" != 440 ]; then
    printf 'FAIL[%s]: %s mode is not 440\n' "$label" "$path" >&2
    exit 1
  fi
  if ! printf '%s\n' \
    '# Exact fixed-board power commands only.' \
    'pi ALL=(root) NOPASSWD: /usr/bin/systemctl poweroff, /bin/systemctl poweroff, /usr/sbin/poweroff, /sbin/poweroff, /usr/bin/systemctl reboot, /bin/systemctl reboot, /usr/sbin/reboot, /sbin/reboot' |
    cmp -s - "$path"; then
    printf 'FAIL[%s]: %s is not the exact Raspberry power policy\n' "$label" "$path" >&2
    exit 1
  fi
  if grep -Eiq '^[[:space:]]*[^#]*\bNOPASSWD[[:space:]]*:[[:space:]]*ALL([[:space:]]|$)' "$path"; then
    printf 'FAIL[%s]: %s contains broad passwordless sudo\n' "$label" "$path" >&2
    exit 1
  fi
}

assert_log_contains() {
  local label="$1" log="$2" pattern="$3"
  if [ ! -f "$FAKE_STATE/$log" ] || ! grep -q -- "$pattern" "$FAKE_STATE/$log"; then
    printf 'FAIL[%s]: fake log %s missing %s\n' "$label" "$log" "$pattern" >&2
    exit 1
  fi
}

PASS_COUNT=0
pass() {
  PASS_COUNT=$((PASS_COUNT + 1))
  printf 'ok - %s\n' "$1"
}

# shellcheck source=tools/pi/provision/test-provision-role-cases.sh
source "$ROOT/tools/pi/provision/test-provision-role-cases.sh"

# 1. Invalid service name.
new_fixture
set +e
(
  export SYSROOT="$FIXTURE" PACKAGE="$PACKAGE"
  export SERVICE=other.service
  export PATH="$FAKE_BIN:$REAL_PATH"
  sh "$PACKAGE/provision.sh"
) > "$TMP/last.out" 2> "$TMP/last.err"
RC=$?
set -e
expect_rc "sc1" 2
expect_err_match "sc1" "octessera.service"
pass "invalid service name exits 2"

# 2. Orange profile rejected.
new_fixture
set +e
(
  export SYSROOT="$FIXTURE" PACKAGE="$PACKAGE"
  export BOARD_PROFILE=orange-pi-zero-2w
  export PATH="$FAKE_BIN:$REAL_PATH"
  sh "$PACKAGE/provision.sh"
) > "$TMP/last.out" 2> "$TMP/last.err"
RC=$?
set -e
expect_rc "sc2" 2
expect_err_match "sc2" "Armbian"
pass "orange profile exits 2"

# 3. Unknown profile rejected.
new_fixture
set +e
(
  export SYSROOT="$FIXTURE" PACKAGE="$PACKAGE"
  export BOARD_PROFILE=other
  export PATH="$FAKE_BIN:$REAL_PATH"
  sh "$PACKAGE/provision.sh"
) > "$TMP/last.out" 2> "$TMP/last.err"
RC=$?
set -e
expect_rc "sc3" 2
pass "unknown profile exits 2"

# 4. Relative remote repository paths are rejected before provisioning.
new_fixture
REMOTE_REPO_VALUE=relative-repo
run_provision default
unset REMOTE_REPO_VALUE
expect_rc "sc4-remote" 2
expect_err_match "sc4-remote" "absolute path"
if [ -e "$FIXTURE/etc/systemd/system/octessera.service" ] || [ -e "$FIXTURE/home/pi/relative-repo" ]; then
  printf 'FAIL[sc4-remote]: provisioning changed the fixture before rejecting a relative remote repository\n' >&2
  exit 1
fi
pass "relative remote repository exits 2 before provisioning"

# 5. Missing input group is rejected before service installation.
new_fixture
sed -i '/^input:/d' "$FIXTURE/etc/group"
run_provision default
expect_rc "sc4-input" 1
expect_err_match "sc4-input" "exactly one input group"
if [ -e "$FIXTURE/etc/systemd/system/octessera.service" ]; then
  printf 'FAIL[sc4-input]: provisioning installed the service before rejecting the target group database\n' >&2
  exit 1
fi
pass "missing input group exits before service installation"

# 6. First run installs payload, cleans legacy initramfs animation inputs,
# and requests reboot (exit 75). Initramfs is not refreshed by default.
new_fixture
mkdir -p "$FIXTURE/etc/initramfs-tools/hooks" "$FIXTURE/etc/initramfs-tools/scripts/init-premount"
printf '%s\n' legacy-hook > "$FIXTURE/etc/initramfs-tools/hooks/octessera-boot-splash"
printf '%s\n' legacy-script > "$FIXTURE/etc/initramfs-tools/scripts/init-premount/octessera-boot-splash"
run_provision default
expect_rc "sc4" 75
expect_err_match "sc4" "Boot configuration changed"
assert_mode "sc4" "$FIXTURE/usr/local/sbin/octessera-usb-gadget" 755
assert_mode "sc4" "$FIXTURE/usr/local/sbin/octessera-usb-role" 755
assert_mode "sc4" "$FIXTURE/usr/local/lib/octessera/octessera-sd-card-lib.sh" 644
assert_mode "sc4" "$FIXTURE/usr/local/lib/octessera/device_config.py" 644
assert_mode "sc4" "$FIXTURE/etc/sudoers.d/octessera-usb-role" 440
assert_mode "sc4" "$FIXTURE/etc/systemd/system/octessera.service" 644
assert_mode "sc4" "$FIXTURE/home/pi/octessera-dev" 755
assert_file "sc4" "$FIXTURE/etc/systemd/system/octessera.service.d/audio-realtime.conf"
assert_file "sc4" "$FIXTURE/etc/octessera/board-profile.env"
assert_file "sc4" "$FIXTURE/etc/sudoers.d/octessera-shutdown"
assert_shutdown_policy "sc4" "$FIXTURE/etc/sudoers.d/octessera-shutdown"
assert_contains "sc4" "$FIXTURE/etc/systemd/system/octessera.service" '^NoNewPrivileges=no$'
assert_not_contains "sc4" "$FIXTURE/etc/systemd/system/octessera.service" '^NoNewPrivileges=yes$'
if grep -q $'\r' "$FIXTURE/etc/sudoers.d/octessera-shutdown"; then
  printf 'FAIL[sc4]: extensionless sudoers file contains CR bytes\n' >&2
  exit 1
fi
assert_log_contains "sc4" "visudo.log" "octessera-shutdown"
assert_log_contains "sc4" "visudo.log" "octessera-usb-role"
assert_log_contains "sc4" "chown.log" "chown pi:pi"
assert_log_contains "sc4" "usb-role.log" "gadget"
assert_contains "sc4" "$FIXTURE/etc/octessera/board-profile.env" "OCTESSERA_BOARD_PROFILE_ID=raspberry-pi-zero-2w"
assert_contains "sc4" "$FIXTURE/etc/systemd/system/octessera.service" '^WorkingDirectory=/home/pi/octessera-dev$'
assert_not_contains "sc4" "$FIXTURE/boot/firmware/config.txt" "^dtoverlay=disable-bt$"
assert_contains "sc4" "$FIXTURE/etc/bluetooth/main.conf" "^AutoEnable=false$"
assert_contains "sc4" "$FIXTURE/etc/avahi/avahi-daemon.conf" "^use-ipv6=no$"
assert_contains "sc4" "$FIXTURE/etc/avahi/avahi-daemon.conf" "^publish-workstation=no$"
assert_contains "sc4" "$FIXTURE/etc/avahi/avahi-daemon.conf" "^enable-wide-area=no$"
assert_contains "sc4" "$FIXTURE/boot/firmware/config.txt" "^enable_uart=0$"
assert_contains "sc4" "$FIXTURE/boot/firmware/config.txt" "^\[all\]$"
[[ "$(grep -Ec '^dtoverlay=dwc2,dr_mode=(peripheral|host)$' "$FIXTURE/boot/firmware/config.txt")" == 1 ]]
assert_not_contains "sc4" "$FIXTURE/boot/firmware/cmdline.txt" "serial0"
assert_not_contains "sc4" "$FIXTURE/boot/firmware/cmdline.txt" "ttyAMA0"
assert_not_contains "sc4" "$FIXTURE/boot/firmware/cmdline.txt" "ttyS0"
if [ -e "$FIXTURE/etc/initramfs-tools/hooks/octessera-boot-splash" ] || [ -e "$FIXTURE/etc/initramfs-tools/scripts/init-premount/octessera-boot-splash" ]; then
  printf 'FAIL[sc4]: legacy initramfs animation input remains installed\n' >&2
  exit 1
fi
if [ -e "$FAKE_STATE/update-initramfs.log" ]; then
  printf 'FAIL[sc4]: default provisioning invoked update-initramfs\n' >&2
  exit 1
fi
assert_log_contains "sc4" "systemctl.log" "mask --now serial-getty@ttyAMA0.service"
pass "default provisioning removes legacy animation inputs without rebuilding initramfs"

# 7. Idempotent second run completes cleanly (exit 0).
run_provision default
expect_rc "sc5" 0
assert_log_contains "sc5" "systemctl.log" "enable --now octessera-network-health.timer"
assert_mode "sc5" "$FIXTURE/usr/lib/systemd/system-shutdown/octessera-oled-off" 755
assert_log_contains "sc5" "systemctl.log" "enable octessera-performance-governor.service"
assert_log_contains "sc5" "systemctl.log" "enable octessera.service"
assert_log_contains "sc5" "systemctl.log" "enable octessera-boot-splash.service"
assert_log_contains "sc5" "systemctl.log" "daemon-reload"
assert_mode "sc5" "$FIXTURE/home/pi/octessera-dev" 755
pass "idempotent second run exits 0"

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

# 10. Reboot-required via unsafe GPIO state.
new_fixture
run_provision default
expect_rc "sc7a" 75
FAKE_PINCTRL_OUTPUT=unsafe run_provision default
expect_rc "sc7" 75
expect_err_match "sc7" "GPIO14/15"
pass "unsafe GPIO state exits 75"

# 11. A manifest line with an unknown installer or source stops provisioning.
for bad_line in '0644 sometimes image etc/hostname' '0644 both elsewhere etc/hostname'; do
  rm -f "$PACKAGE/install-manifest"
  { cat "$ROOT/tools/pi-image/stage4-octessera/files/install-manifest"; printf '%s\n' "$bad_line"; } > "$PACKAGE/install-manifest"
  new_fixture
  run_provision default
  expect_rc "sc9" 1
  expect_err_match "sc9" "install-manifest: unknown"
done
rm -f "$PACKAGE/install-manifest"
ln -s "$ROOT/tools/pi-image/stage4-octessera/files/install-manifest" "$PACKAGE/install-manifest"
pass "unknown manifest installer or source fails"

# 12. No host writes anywhere.
if grep -q "HOST WRITE ATTEMPT" "$TMP"/state-*/sudo-host-writes.log 2>/dev/null; then
  printf 'FAIL[sc8]: fake sudo detected a host write attempt\n' >&2
  exit 1
fi
pass "no host writes detected"

printf '\nPASS: %d provisioning fixture scenarios\n' "$PASS_COUNT"
