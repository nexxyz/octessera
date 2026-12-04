#!/bin/bash
set -e

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
STAGE_FILES="$(cd "$SCRIPT_DIR/.." && pwd)/files"
LEGAL_REPOSITORY_ROOT="${OCTESSERA_REPOSITORY_ROOT:?OCTESSERA_REPOSITORY_ROOT must point to the canonical source checkout}"
SHARED_FILES="$LEGAL_REPOSITORY_ROOT/userpatches/overlay"

if [ ! -f "$STAGE_FILES/root/usr/local/sbin/octessera-update" ]; then
    echo "Pi image setup requires the staged updater; run the release staging copy first." >&2
    exit 2
fi

rm -f "$ROOTFS_DIR/etc/sudoers.d/010_pi-nopasswd"

rm -f \
    "$ROOTFS_DIR/etc/initramfs-tools/hooks/octessera-boot-splash" \
    "$ROOTFS_DIR/etc/initramfs-tools/scripts/init-premount/octessera-boot-splash" \
    "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants/octessera-boot-splash.service"

rm -f "$ROOTFS_DIR/usr/local/lib/octessera/rpi_uart_release.py"
while IFS= read -r -d '' legal_file; do
    legal_relative="${legal_file#"$STAGE_FILES/root/usr/share/doc/octessera/"}"
    install -D -o root -g root -m 0644 \
        "$legal_file" \
        "$ROOTFS_DIR/usr/share/doc/octessera/$legal_relative"
done < <(find -P "$STAGE_FILES/root/usr/share/doc/octessera" -type f -print0)
test -s "$STAGE_FILES/install-manifest"
while read -r mode installer source path; do
    case "$installer" in
        image|both|initramfs) ;;
        *) echo "install-manifest: unknown installer '$installer' for $path" >&2; exit 1 ;;
    esac
    case "$source" in
        image) source_file="$STAGE_FILES/root/$path" ;;
        shared) source_file="$SHARED_FILES/$path" ;;
        storage) source_file="$LEGAL_REPOSITORY_ROOT/tools/storage/${path##*/}" ;;
        updater) source_file="$STAGE_FILES/root/usr/local/sbin/${path##*/}" ;;
        *) echo "install-manifest: unknown source '$source' for $path" >&2; exit 1 ;;
    esac
    test -f "$source_file" && [ ! -L "$source_file" ]
    install -D -o root -g root -m "$mode" "$source_file" "$ROOTFS_DIR/$path"
done < <(grep -v '^#' "$STAGE_FILES/install-manifest")
install -d "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants"
install -d "$ROOTFS_DIR/etc/systemd/system/sysinit.target.wants"
install -d "$ROOTFS_DIR/etc/systemd/system/timers.target.wants"
ln -sf ../octessera.service \
    "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants/octessera.service"
ln -sf ../octessera-usb-gadget.service \
    "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants/octessera-usb-gadget.service"
ln -sf ../octessera-performance-governor.service \
    "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants/octessera-performance-governor.service"
ln -sf ../octessera-sd-card.service \
    "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants/octessera-sd-card.service"
ln -sf ../octessera-boot-splash.service \
    "$ROOTFS_DIR/etc/systemd/system/sysinit.target.wants/octessera-boot-splash.service"
ln -sf ../octessera-network-health.timer \
    "$ROOTFS_DIR/etc/systemd/system/timers.target.wants/octessera-network-health.timer"
for unit in octessera-show-hold.path octessera-show-hold.service; do
    ln -sf "../$unit" "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants/$unit"
done
ln -sf ../octessera-setup-request.path \
    "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants/octessera-setup-request.path"

rm -f \
    "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants/octessera-setup.service" \
    "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants/dnsmasq.service" \
    "$ROOTFS_DIR/etc/systemd/system/network-online.target.wants/systemd-networkd-wait-online.service" \
    "$ROOTFS_DIR/etc/systemd/system/network-online.target.wants/NetworkManager-wait-online.service"
rm -f "$ROOTFS_DIR/etc/systemd/system/ssh.service" "$ROOTFS_DIR/etc/systemd/system/ssh.socket"

rm -f "$ROOTFS_DIR/etc/systemd/system/multi-user.target.wants/hciuart.service"
rm -f "$ROOTFS_DIR/etc/systemd/system/getty.target.wants"/serial-getty@*.service
# The runtime owns tty1 for HDMI graphics; the console login lives on tty2.
for unit in serial-getty@ttyAMA0.service serial-getty@ttyS0.service serial-getty@serial0.service hciuart.service getty@tty1.service autovt@tty1.service; do
    rm -f "$ROOTFS_DIR/etc/systemd/system/$unit"
    ln -s /dev/null "$ROOTFS_DIR/etc/systemd/system/$unit"
    test "$(readlink "$ROOTFS_DIR/etc/systemd/system/$unit")" = /dev/null
done
install -d "$ROOTFS_DIR/etc/systemd/system/getty.target.wants"
ln -sf /lib/systemd/system/getty@.service \
    "$ROOTFS_DIR/etc/systemd/system/getty.target.wants/getty@tty2.service"
# BlueZ runs, but the controller stays unpowered until System > Bluetooth is On.
rm -f "$ROOTFS_DIR/etc/systemd/system/bluetooth.service"
install -d "$ROOTFS_DIR/etc/systemd/system/bluetooth.target.wants"
ln -sf /lib/systemd/system/bluetooth.service "$ROOTFS_DIR/etc/systemd/system/bluetooth.target.wants/bluetooth.service"
ln -sf /lib/systemd/system/bluetooth.service "$ROOTFS_DIR/etc/systemd/system/dbus-org.bluez.service"
sed -i -E 's/^#?[[:space:]]*AutoEnable[[:space:]]*=.*/AutoEnable=false/' "$ROOTFS_DIR/etc/bluetooth/main.conf"
# avahi runs next to the DSP workers on cores 2 and 3; answering for the
# hostname over IPv4 is all it needs to do (ssh and the browser use name.local).
sed -i -E \
    -e 's/^#?[[:space:]]*use-ipv6[[:space:]]*=.*/use-ipv6=no/' \
    -e 's/^#?[[:space:]]*publish-workstation[[:space:]]*=.*/publish-workstation=no/' \
    -e 's/^#?[[:space:]]*enable-wide-area[[:space:]]*=.*/enable-wide-area=no/' \
    "$ROOTFS_DIR/etc/avahi/avahi-daemon.conf"
for setting in use-ipv6=no publish-workstation=no enable-wide-area=no; do
    grep -qx "$setting" "$ROOTFS_DIR/etc/avahi/avahi-daemon.conf"
done
install -d "$ROOTFS_DIR/etc/sysctl.d"
printf '# Locked audio memory must not be moved by compaction: the callback would stall on it.\nvm.compact_unevictable_allowed = 0\n' > "$ROOTFS_DIR/etc/sysctl.d/60-octessera-audio.conf"
# The daily apt and man-db jobs install nothing here, but their cache and index
# rebuilds saturate the shared memory bus and make the audio callback underrun.
# The package-database backup only matters for hand-repaired packages.
for unit in apt-daily.timer apt-daily-upgrade.timer man-db.timer e2scrub_all.timer dpkg-db-backup.timer; do
    rm -f "$ROOTFS_DIR/etc/systemd/system/timers.target.wants/$unit"
    ln -sf /dev/null "$ROOTFS_DIR/etc/systemd/system/$unit"
done
# System > Setup > Show Hold postpones the remaining housekeeping during a show.
install -d -m 0755 "$ROOTFS_DIR/var/lib/octessera/show-hold"
for unit in fstrim logrotate systemd-tmpfiles-clean octessera-network-health; do
    install -d "$ROOTFS_DIR/etc/systemd/system/$unit.service.d"
    cat > "$ROOTFS_DIR/etc/systemd/system/$unit.service.d/50-octessera-show-hold.conf" <<'EOF'
[Service]
ExecCondition=/usr/bin/test ! -e /var/lib/octessera/show-hold/length
EOF
done

install -d -m 0755 "$ROOTFS_DIR/var/log/octessera"
bash "$LEGAL_REPOSITORY_ROOT/tools/pi-image/install-musical-assets.sh" "$STAGE_FILES/root" "$ROOTFS_DIR"
install -d -m 0755 "$ROOTFS_DIR/home/pi/presets"
save_documents="$LEGAL_REPOSITORY_ROOT/target/save-documents/pi"
for save_document in system.json default.patch.json; do
    if [ ! -f "$save_documents/$save_document" ] || [ -L "$save_documents/$save_document" ]; then
        echo "Raspberry image setup requires projected save document $save_documents/$save_document." >&2
        exit 2
    fi
    install -D -o root -g root -m 0644 \
        "$save_documents/$save_document" \
        "$ROOTFS_DIR/home/pi/presets/$save_document"
done
pi_record="$(awk -F: '$1 == "pi" { print; count++ } END { if (count != 1) exit 1 }' "$ROOTFS_DIR/etc/passwd")"
IFS=: read -r pi_user _ pi_uid pi_gid _ pi_home pi_shell <<< "$pi_record"
if [ "$pi_home" != /home/pi ] || [ "$pi_shell" != /bin/bash ] || [ ! -d "$ROOTFS_DIR$pi_home" ] || [ -L "$ROOTFS_DIR$pi_home" ]; then
    echo "Pi image setup requires pi:/home/pi:/bin/bash with a real home directory." >&2
    exit 2
fi
printf 'pi:raspberry\n' | chroot "$ROOTFS_DIR" chpasswd
chroot "$ROOTFS_DIR" chage -d 0 pi
chroot "$ROOTFS_DIR" passwd -l root >/dev/null
if [ "$(awk -F: '$1 == "pi" { print $3 }' "$ROOTFS_DIR/etc/shadow")" != 0 ]; then
    echo "Pi login account password is not expired." >&2
    exit 2
fi
case "$(awk -F: '$1 == "root" { print $2 }' "$ROOTFS_DIR/etc/shadow")" in
    '!'*) ;;
    *) echo "Pi root account is not locked." >&2; exit 2 ;;
esac
hushlogin="$ROOTFS_DIR$pi_home/.hushlogin"
if [ -e "$hushlogin" ] || [ -L "$hushlogin" ]; then
    if [ ! -f "$hushlogin" ] || [ -L "$hushlogin" ] || [ "$(stat -c '%u:%g:%a:%s' "$hushlogin")" != "$pi_uid:$pi_gid:644:0" ] || [ -s "$hushlogin" ]; then
        echo "Pi .hushlogin exists with unexpected type, owner, mode, or content." >&2
        exit 2
    fi
else
    install -D -m 0644 /dev/null "$hushlogin"
fi
bashrc="$ROOTFS_DIR$pi_home/.bashrc"
if [ -f "$bashrc" ] && [ ! -L "$bashrc" ]; then
    sed -i -E '/^[[:space:]]*(export[[:space:]]+)?(LANG|LANGUAGE|LC_[[:alnum:]_]+)[[:space:]]*=/d' "$bashrc"
fi
chroot "$ROOTFS_DIR" chown "$pi_user:$pi_user" "$pi_home/.hushlogin"
chroot "$ROOTFS_DIR" chown -R pi:pi /home/pi/samples /home/pi/presets /var/lib/octessera/show-hold
chroot "$ROOTFS_DIR" chmod 0644 /home/pi/presets/system.json /home/pi/presets/default.patch.json
