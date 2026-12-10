#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# shellcheck source=tools/armbian-image/validation-assertions.sh
source "$root/tools/armbian-image/validation-assertions.sh"
service="$root/userpatches/overlay/etc/systemd/system/octessera.service"
update_socket="$root/userpatches/overlay/etc/systemd/system/octessera-update.socket"
update_service="$root/userpatches/overlay/etc/systemd/system/octessera-update@.service"
udev_rule="$root/userpatches/overlay/etc/udev/rules.d/70-octessera-orange-runtime.rules"
storage_socket="$root/userpatches/overlay/etc/systemd/system/octessera-orange-storage-control.socket"
storage_service="$root/userpatches/overlay/etc/systemd/system/octessera-orange-storage-control@.service"
storage_control="$root/userpatches/overlay/usr/local/sbin/octessera-orange-storage-control"
storage_helper="$root/userpatches/overlay/usr/local/sbin/octessera-orange-storage"
runtime_assets="$root/userpatches/overlay/usr/local/lib/octessera/orange-runtime-assets-install.sh"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
# shellcheck disable=SC1090
source "$runtime_assets"
ttyperm_fixture="$work/login.defs"
printf '%s\n' 'UID_MIN 1000' $'TTYPERM\t\t0600' > "$ttyperm_fixture"
if ! octessera_configure_orange_production_ttyperm "$ttyperm_fixture"; then
  echo 'Orange production TTYPERM success fixture failed.' >&2
  exit 1
fi
[[ "$(cat "$ttyperm_fixture")" == $'UID_MIN 1000\nTTYPERM\t\t0620' ]] || { echo 'Orange production TTYPERM transformation changed unrelated text.' >&2; exit 1; }
printf '%s\n' 'UID_MIN 1000' $'TTYPERM\t\t0620' > "$ttyperm_fixture"
if octessera_configure_orange_production_ttyperm "$ttyperm_fixture"; then
  echo 'Orange production TTYPERM already-0620 fixture was accepted.' >&2
  exit 1
fi
printf '%s\n' $'TTYPERM\t\t0600' $'TTYPERM\t\t0600' > "$ttyperm_fixture"
if octessera_configure_orange_production_ttyperm "$ttyperm_fixture"; then
  echo 'Orange production TTYPERM duplicate fixture was accepted.' >&2
  exit 1
fi
printf '%s\n' 'Orange production TTYPERM transformation and fail-closed fixtures passed'

[[ -f "$service" ]] || { echo "Missing Orange runtime service." >&2; exit 1; }
[[ -f "$update_socket" && -f "$update_service" ]] || { echo "Missing Orange update broker units." >&2; exit 1; }
for required_line in \
  'ListenStream=/run/octessera-update/update.sock' \
  'SocketMode=0660' \
  'SocketUser=root' \
  'SocketGroup=octessera-runtime' \
  'DirectoryMode=0755' \
  'Accept=yes'; do
  grep -qFx "$required_line" "$update_socket" || { echo "Update socket is missing: $required_line" >&2; exit 1; }
done
for required_line in \
  'User=root' \
  'Group=root' \
  'ProtectSystem=strict' \
  'ReadWritePaths=/opt/octessera /run/octessera'; do
  grep -qFx "$required_line" "$update_service" || { echo "Update broker service is missing: $required_line" >&2; exit 1; }
done
octessera_reject_file_match 'Update broker service has an unsafe privilege path.' -qE 'sudo|octessera-runtime' "$update_service"
for required_line in \
  'ListenStream=/run/octessera-orange-storage-control/storage.sock' \
  'SocketMode=0660' \
  'SocketUser=root' \
  'SocketGroup=octessera-runtime' \
  'DirectoryMode=0755' \
  'RemoveOnStop=yes' \
  'Accept=yes'; do
  grep -qFx "$required_line" "$storage_socket" || { echo "Orange storage socket is missing: $required_line" >&2; exit 1; }
done
for required_line in \
  'User=root' \
  'Group=root' \
  'NoNewPrivileges=yes' \
  'TimeoutStartSec=12s' \
  'RestrictAddressFamilies=AF_UNIX'; do
  grep -qFx "$required_line" "$storage_service" || { echo "Orange storage service is missing: $required_line" >&2; exit 1; }
done
octessera_reject_file_match 'Orange storage control must mount and unmount SD2 in the host mount namespace.' -Eq '^(ProtectSystem|ProtectHome|PrivateTmp|PrivateMounts|PrivateDevices|PrivateUsers|ProtectKernelTunables|ProtectKernelModules|ProtectKernelLogs|ProtectControlGroups|ProtectProc|ProcSubset|ProtectClock|ProtectHostname|ReadWritePaths|ReadOnlyPaths|InaccessiblePaths|ReadWriteDirectories|ReadOnlyDirectories|InaccessibleDirectories|TemporaryFileSystem|BindPaths|BindReadOnlyPaths|MountAPIVFS|MountImages|ExtensionImages|ExtensionDirectories|RootDirectory|RootImage|MountFlags)=' "$storage_service"
restore_tmpfiles="$root/userpatches/overlay/etc/tmpfiles.d/octessera-restore.conf"
[[ "$(cat -- "$restore_tmpfiles")" == $'d /var/lib/octessera/restore 0755 octessera-runtime octessera-runtime -\nf /run/octessera-sd-card.lock 0644 root root -' ]] || { echo 'Orange restore staging tmpfiles rule is not exact.' >&2; exit 1; }
grep -qFx 'install_overlay_file etc/tmpfiles.d/octessera-restore.conf /etc/tmpfiles.d/octessera-restore.conf 0644' "$root/userpatches/customize-image.sh" || { echo 'Orange image does not install the restore staging tmpfiles rule.' >&2; exit 1; }
for required_line in "printf 'octessera:octessera\\n' | chpasswd" 'chage -d 0 octessera' 'passwd -l root >/dev/null' 'rm -f /root/.not_logged_in_yet'; do
  grep -qFx "$required_line" "$root/userpatches/customize-image.sh" || { echo "Orange image account setup is missing: $required_line" >&2; exit 1; }
done
octessera_reject_file_match 'Orange image must not lock the login account; it ships an expired initial password.' -Eq '^passwd -l octessera' "$root/userpatches/customize-image.sh"
octessera_reject_file_match 'Orange storage control has a generic privilege path.' -Eiq 'sudo|systemctl|sh -c|eval' "$storage_control"
octessera_reject_file_match 'Orange storage helper exposes configurable paths.' -Eq -- '--config|OCTESSERA_SD_[A-Z_]+=' "$storage_helper"
for required_line in \
  'User=octessera-runtime' \
  'Group=octessera-runtime' \
  'SupplementaryGroups=audio i2c spi gpio tty video input' \
  'LimitRTPRIO=70' \
  "ExecStopPost=-+/usr/bin/python3 -c 'import fcntl;t=open(\"/dev/tty1\",\"w\");fcntl.ioctl(t,0x4B3A,0);fcntl.ioctl(t,0x5606,2)'" \
  'NoNewPrivileges=yes' \
  'ProtectSystem=strict' \
  'ReadWritePaths=/var/lib/octessera /run/octessera /run/octessera-boot /run/octessera-setup-request/inbox' \
  'PrivateTmp=yes' \
  'ProtectHome=yes' \
  'SuccessExitStatus=75' \
  'RestartForceExitStatus=75' \
  'Wants=octessera-provision-musical-default.service' \
  'Wants=octessera-orange-usb-gadget.service'; do
  grep -qFx "$required_line" "$service" || { echo "Runtime service is missing: $required_line" >&2; exit 1; }
done
grep -qFx 'AmbientCapabilities=CAP_SYS_TTY_CONFIG' "$service"
grep -qFx 'CapabilityBoundingSet=CAP_SYS_TTY_CONFIG' "$service"
[[ "$(grep -E '^(AmbientCapabilities|CapabilityBoundingSet)=' "$service")" == $'AmbientCapabilities=CAP_SYS_TTY_CONFIG\nCapabilityBoundingSet=CAP_SYS_TTY_CONFIG' ]]
[[ "$(grep -c "^SupplementaryGroups=" "$service")" == 1 ]]
octessera_reject_file_match 'Orange runtime service contains a prohibited tty, device, graphics, or forced-mode directive.' -Eiq '^(StandardInput=tty|TTY(VHangup|VTDisallocate|Force|Fail)=|DevicePolicy=|DeviceAllow=)|(^|[^[:alnum:]_])(Xorg|Wayland|Weston|sway|xrandr|wlr-randr|modetest|video=)([^[:alnum:]_]|$)' "$service"
octessera_reject_file_match 'Orange runtime service couples failure or shutdown to NetworkManager or SSH.' -Eiq 'NetworkManager|network-manager|(^|[^[:alnum:]])ssh(d)?([^[:alnum:]]|$)' "$service"
octessera_reject_file_match 'Orange runtime service must still start, and show its restore screen, when the provisioner refuses a damaged store.' -Eq '^(Requires|BindsTo|Requisite)=.*octessera-provision-musical-default' "$service"
expected_udev_rule=$'KERNEL=="i2c-2", GROUP="octessera-runtime", MODE="0660"\nKERNEL=="spidev1.0", GROUP="octessera-runtime", MODE="0660"\nKERNEL=="gpiochip1", GROUP="octessera-runtime", MODE="0660"\nKERNEL=="tty1", GROUP="octessera-runtime", MODE="0620"'
[[ "$(cat -- "$udev_rule")" == "$expected_udev_rule" ]] || { echo 'Orange runtime udev rule content is not exact.' >&2; exit 1; }
if command -v udevadm >/dev/null 2>&1 && getent group octessera-runtime >/dev/null 2>&1 && udevadm help 2>&1 | grep -qE '(^|[[:space:]])verify([[:space:]]|$)'; then
  udevadm verify "$udev_rule"
else
  echo 'udevadm rule verification skipped; target runtime group is unavailable in this host.'
fi
if ! command -v systemd-analyze >/dev/null 2>&1; then
  echo 'systemd-analyze unavailable; static runtime service checks passed.'
  exit 0
fi

mkdir -p "$work/etc/systemd/system/basic.target.wants" "$work/etc/systemd/system/multi-user.target.wants" "$work/etc/systemd/system/sockets.target.wants" "$work/usr/local/bin" "$work/etc"
cp "$service" "$work/etc/systemd/system/octessera.service"
cp "$root/userpatches/overlay/etc/systemd/system/octessera-device-apply-reboot.socket" "$work/etc/systemd/system/octessera-device-apply-reboot.socket"
cp "$root/userpatches/overlay/etc/systemd/system/octessera-device-apply-reboot@.service" "$work/etc/systemd/system/octessera-device-apply-reboot@.service"
cp "$update_socket" "$work/etc/systemd/system/octessera-update.socket"
cp "$update_service" "$work/etc/systemd/system/octessera-update@.service"
cp "$root/userpatches/overlay/etc/systemd/system/octessera-orange-boot-splash.service" "$work/etc/systemd/system/octessera-orange-boot-splash.service"
chmod 0644 "$work/etc/systemd/system/octessera.service"
chmod 0644 "$work/etc/systemd/system/octessera-device-apply-reboot.socket"
chmod 0644 "$work/etc/systemd/system/octessera-device-apply-reboot@.service"
chmod 0644 "$work/etc/systemd/system/octessera-update.socket"
chmod 0644 "$work/etc/systemd/system/octessera-update@.service"
chmod 0644 "$work/etc/systemd/system/octessera-orange-boot-splash.service"
printf '%s\n' '#!/bin/sh' 'exit 0' > "$work/usr/local/bin/octessera-pi"
chmod 0755 "$work/usr/local/bin/octessera-pi"
printf '%s\n' \
  'root:x:0:0:root:/root:/bin/sh' \
  'octessera-runtime:x:990:990:Octessera runtime:/nonexistent:/usr/sbin/nologin' > "$work/etc/passwd"
printf '%s\n' 'root:x:0:' 'octessera-runtime:x:990:' 'audio:x:29:' 'i2c:x:998:' 'spi:x:997:' 'gpio:x:996:' 'tty:x:5:' 'video:x:44:' 'input:x:104:' > "$work/etc/group"
for unit in octessera-provision-musical-default.service octessera-orange-usb-gadget.service; do
  printf '%s\n' '[Unit]' "Description=$unit" '[Service]' 'Type=oneshot' 'ExecStart=/bin/true' > "$work/etc/systemd/system/$unit"
done
printf '%s\n' '[Unit]' 'Description=Orange boot splash' '[Service]' 'Type=oneshot' 'ExecStart=/bin/true' > "$work/etc/systemd/system/octessera-orange-boot-splash.service"
for unit in sysinit.target sound.target local-fs.target sockets.target; do
  printf '%s\n' '[Unit]' "Description=$unit" > "$work/etc/systemd/system/$unit"
done
printf '%s\n' '[Unit]' 'Description=basic.target' 'Requires=sysinit.target sockets.target' 'After=sysinit.target sockets.target' > "$work/etc/systemd/system/basic.target"
printf '%s\n' '[Unit]' 'Description=multi-user.target' 'Requires=basic.target' 'After=basic.target' > "$work/etc/systemd/system/multi-user.target"
ln -s ../sysinit.target "$work/etc/systemd/system/basic.target.wants/sysinit.target"
ln -s ../sockets.target "$work/etc/systemd/system/basic.target.wants/sockets.target"
ln -s ../basic.target "$work/etc/systemd/system/multi-user.target.wants/basic.target"
ln -s ../octessera-device-apply-reboot.socket "$work/etc/systemd/system/sockets.target.wants/octessera-device-apply-reboot.socket"
ln -s ../octessera-update.socket "$work/etc/systemd/system/sockets.target.wants/octessera-update.socket"
ln -s ../octessera-provision-musical-default.service "$work/etc/systemd/system/multi-user.target.wants/octessera-provision-musical-default.service"
ln -s ../octessera.service "$work/etc/systemd/system/multi-user.target.wants/octessera.service"
verify_output="$work/systemd-verify.out"
if ! systemd-analyze --root="$work" verify multi-user.target >"$verify_output" 2>&1; then
  cat "$verify_output" >&2
  exit 1
fi
if grep -Eiq 'ordering cycle|job .* (deleted|deletion)' "$verify_output"; then
  cat "$verify_output" >&2
  echo 'Orange runtime target graph reported an ordering cycle or deleted job.' >&2
  exit 1
else
  status=$?
  [[ "$status" == 1 ]] || { cat "$verify_output" >&2; echo "Unable to inspect Orange runtime target graph (grep status $status)." >&2; exit "$status"; }
fi
rm "$work/etc/systemd/system/octessera-device-apply-reboot.socket"
if systemd-analyze --root="$work" verify octessera.service >"$work/missing-socket.out" 2>&1; then
  echo 'Orange runtime service remained valid without its required socket.' >&2
  exit 1
fi
grep -q 'octessera-device-apply-reboot.socket' "$work/missing-socket.out"
printf '%s\n' 'Orange runtime service static and systemd checks passed'
