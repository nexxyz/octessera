#!/bin/sh

set -eu

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
SCRIPT=$SCRIPT_DIR/stage4-octessera/files/root/usr/local/sbin/octessera-usb-gadget
TEST_ROOT=$(mktemp -d "${TMPDIR:-/tmp}/octessera-rpi-gadget.XXXXXX")
FAKE_BIN=$TEST_ROOT/bin

cleanup() { rm -rf "$TEST_ROOT"; }
trap cleanup EXIT

mkdir "$FAKE_BIN"

cat > "$FAKE_BIN/modprobe" <<'EOF'
#!/bin/sh
if [ -n "${FAKE_MODPROBE_CALLS:-}" ]; then
    printf '%s\n' "$$" >> "$FAKE_MODPROBE_CALLS"
fi
if [ -n "${FAKE_HOLD_STARTED:-}" ] && [ ! -e "$FAKE_HOLD_STARTED" ]; then
    : > "$FAKE_HOLD_STARTED"
    while [ ! -e "$FAKE_HOLD_RELEASE" ]; do sleep 0.01; done
fi
exit 0
EOF
chmod +x "$FAKE_BIN/modprobe"
cat > "$FAKE_BIN/mountpoint" <<'EOF'
#!/bin/sh
if [ "$2" = "${FAKE_CONFIGFS_ROOT:-}" ]; then
    exit 0
fi
if [ "$2" = "${FAKE_SD_MOUNT:-}" ] && [ -e "${FAKE_MOUNT_MARKER:-}" ]; then
    exit 0
fi
exit 1
EOF
chmod +x "$FAKE_BIN/mountpoint"
cat > "$FAKE_BIN/logger" <<'EOF'
#!/bin/sh
exit 0
EOF
chmod +x "$FAKE_BIN/logger"
cat > "$FAKE_BIN/aplay" <<'EOF'
#!/bin/sh
printf 'card 0: Octessera USB audio\n'
EOF
chmod +x "$FAKE_BIN/aplay"
cat > "$FAKE_BIN/cat" <<'EOF'
#!/bin/sh
set -eu
if [ "$#" -eq 1 ] && [ "$1" = "${FAKE_GADGET:-}/UDC" ]; then
    if [ "${FAKE_POST_BIND_MISMATCH:-0}" = 1 ] && [ ! -e "${FAKE_POST_BIND_MARKER:-}" ]; then
        : > "$FAKE_POST_BIND_MARKER"
        printf 'wrong-udc\n'
        exit 0
    fi
    if [ "${FAKE_REQUIRE_LINKS:-0}" = 1 ]; then
        test -L "${FAKE_GADGET}/configs/c.1/midi.usb0"
        if [ "${FAKE_REQUIRE_AUDIO:-0}" = 1 ]; then
            test -L "${FAKE_GADGET}/configs/c.1/uac2.usb0"
        fi
    fi
    if [ -d "$1" ] && [ -n "${FAKE_BOUND_UDC:-}" ]; then
        printf '%s\n' "$FAKE_BOUND_UDC"
        exit 0
    fi
    if [ -d "$1" ]; then
        exit 0
    fi
fi
exec /usr/bin/cat "$@"
EOF
chmod +x "$FAKE_BIN/cat"
cat > "$FAKE_BIN/mkdir" <<'EOF'
#!/bin/sh
set -eu
/usr/bin/mkdir "$@"
for argument in "$@"; do
    if [ -n "${FAKE_GADGET:-}" ]; then
        case "$argument" in
            "$FAKE_GADGET"/*)
                [ -e "$FAKE_GADGET/UDC" ] || : > "$FAKE_GADGET/UDC"
                ;;
        esac
    fi
    if [ "$argument" = "${FAKE_UAC2:-}" ]; then
        : > "$argument/function_name"
        : > "$argument/p_chmask"
        : > "$argument/p_ssize"
        : > "$argument/p_srate"
        : > "$argument/c_chmask"
    fi
    if [ "$argument" = "${FAKE_MIDI:-}" ]; then
        : > "$argument/id"
        if [ "${FAKE_MIDI_ID_ONLY:-0}" != 1 ]; then
            : > "$argument/function_name"
            if [ "${FAKE_MIDI_WRITE_FAILURE:-0}" = 1 ]; then
                /usr/bin/mkdir "$argument/interface_string"
            else
                : > "$argument/interface_string"
            fi
        fi
    fi
    if [ "$argument" = "${FAKE_MASS:-}" ]; then
        /usr/bin/mkdir -p "$argument/lun.0"
        : > "$argument/stall"
        : > "$argument/lun.0/ro"
        : > "$argument/lun.0/removable"
        : > "$argument/lun.0/nofua"
        : > "$argument/lun.0/forced_eject"
        : > "$argument/lun.0/file"
    fi
done
EOF
chmod +x "$FAKE_BIN/mkdir"

cat > "$FAKE_BIN/ln" <<'EOF'
#!/bin/sh
set -eu
/usr/bin/ln "$@"
if [ "${FAKE_BIND_FAILURE:-0}" = 1 ] && [ "$#" -eq 3 ] && [ "$3" = "$FAKE_GADGET/configs/c.1/midi.usb0" ]; then
    rm -f "$FAKE_GADGET/UDC"
    /usr/bin/mkdir "$FAKE_GADGET/UDC"
fi
EOF
chmod +x "$FAKE_BIN/ln"

cat > "$FAKE_BIN/cmp" <<'EOF'
#!/bin/sh
set -eu
if [ "$#" -eq 3 ] && [ "$1" = -s ] && [ "$2" = - ] && [ "$3" = "$FAKE_MIDI/interface_string" ]; then
    if [ -n "${FAKE_READBACK_OBSERVED:-}" ] && [ ! -e "$FAKE_READBACK_OBSERVED" ]; then
        cp "$3" "$FAKE_READBACK_OBSERVED"
    fi
    case "${FAKE_READBACK_MODE:-}" in
        short) printf '%s' 'Octessera (Raspberry 1a2' > "$3" ;;
        modified) printf '%s' 'Octessera (Raspberry 1a2X)' > "$3" ;;
        lf) printf '%s\n' 'Octessera (Raspberry 1a2f)' > "$3" ;;
        crlf) printf '%s\r\n' 'Octessera (Raspberry 1a2f)' > "$3" ;;
        internal) printf '%s\n%s' 'Octessera' '(Raspberry 1a2f)' > "$3" ;;
        two-lf) printf '%s\n\n' 'Octessera (Raspberry 1a2f)' > "$3" ;;
        spaces) printf '%s ' 'Octessera (Raspberry 1a2f)' > "$3" ;;
        long) printf '%sX' 'Octessera (Raspberry 1a2f)' > "$3" ;;
        fail) exit 1 ;;
    esac
fi
exec /usr/bin/cmp "$@"
EOF
chmod +x "$FAKE_BIN/cmp"

cat > "$FAKE_BIN/rmdir" <<'EOF'
#!/bin/sh
set -eu
if [ "${FAKE_RMDIR_FAILURE:-0}" = 1 ]; then
    exit 97
fi
if [ -n "${FAKE_GADGET:-}" ]; then
    for path in "$@"; do
        case "$path" in
            "$FAKE_GADGET/configs/c.1/strings"|"$FAKE_GADGET/configs"|"$FAKE_GADGET/strings"|"$FAKE_GADGET/functions")
                printf 'fake ConfigFS default group refuses direct rmdir\n' >&2
                exit 95
                ;;
            "$FAKE_GADGET/functions"/*)
                find "$path" -type f -delete 2>/dev/null || true
                find "$path" -type d -name interface_string -exec /usr/bin/rmdir '{}' \; 2>/dev/null || true
                find "$path" -depth -type d -not -path "$path" -exec /usr/bin/rmdir '{}' \; 2>/dev/null || true
                ;;
            "$FAKE_GADGET/configs/c.1/strings/0x409")
                find "$path" -type f -delete 2>/dev/null || true
                ;;
            "$FAKE_GADGET/configs/c.1")
                find "$path" -maxdepth 1 -type f -delete 2>/dev/null || true
                /usr/bin/rmdir "$path/strings" 2>/dev/null || true
                ;;
            "$FAKE_GADGET/strings/0x409")
                find "$path" -type f -delete 2>/dev/null || true
                ;;
            "$FAKE_GADGET")
                find "$path" -maxdepth 1 -type f -delete 2>/dev/null || true
                if [ -d "$path/UDC" ]; then
                    /usr/bin/rmdir "$path/UDC"
                fi
                /usr/bin/rmdir "$path/configs" "$path/functions" "$path/strings" 2>/dev/null || true
                ;;
        esac
    done
fi
exec /usr/bin/rmdir "$@"
EOF
chmod +x "$FAKE_BIN/rmdir"

cat > "$FAKE_BIN/findmnt" <<'EOF'
#!/bin/sh
set -eu
case " $* " in
    *' -nro SOURCE / '*)
        printf '/dev/fake-root\n'
        ;;
    *"--mountpoint ${FAKE_SD_MOUNT:-} -S"*)
        [ -e "${FAKE_MOUNT_MARKER:-}" ] || exit 1
        ;;
    *"-nro SOURCE --mountpoint ${FAKE_SD_MOUNT:-}"*)
        [ -e "${FAKE_MOUNT_MARKER:-}" ] || exit 1
        printf '%s\n' "${FAKE_STORAGE_DEVICE:-/dev/loop0}"
        ;;
    *"-nro FSTYPE --mountpoint ${FAKE_SD_MOUNT:-}"*)
        [ -e "${FAKE_MOUNT_MARKER:-}" ] || exit 1
        printf 'vfat\n'
        ;;
    *"-nr -S ${FAKE_STORAGE_DEVICE:-/dev/loop0} -o TARGET"*)
        exit 1
        ;;
    *)
        exit 1
        ;;
esac
EOF
chmod +x "$FAKE_BIN/findmnt"
cat > "$FAKE_BIN/lsblk" <<'EOF'
#!/bin/sh
exit 0
EOF
chmod +x "$FAKE_BIN/lsblk"
cat > "$FAKE_BIN/mount" <<'EOF'
#!/bin/sh
printf '%s\n' "$*" >> "$FAKE_MOUNT_LOG"
[ "${FAKE_MOUNT_FAILURE:-0}" = 1 ] && exit 32
for target do :; done
[ "$target" = "${FAKE_SD_MOUNT:-}" ] && : > "$FAKE_MOUNT_MARKER"
exit 0
EOF
chmod +x "$FAKE_BIN/mount"
cat > "$FAKE_BIN/umount" <<'EOF'
#!/bin/sh
[ "$1" = "${FAKE_SD_MOUNT:-}" ] && rm -f "$FAKE_MOUNT_MARKER"
exit 0
EOF
chmod +x "$FAKE_BIN/umount"
cat > "$FAKE_BIN/blkid" <<'EOF'
#!/bin/sh
if [ "$*" = '-o device' ]; then
    for device in ${FAKE_BLKID_DEVICES:-}; do printf '%s\n' "$device"; done
    exit 0
fi
printf 'vfat\n'
EOF
chmod +x "$FAKE_BIN/blkid"
cat > "$FAKE_BIN/dd" <<'EOF'
#!/bin/sh
head -c 65 /dev/zero
if [ "${FAKE_CARD_DIRTY:-0}" = 1 ]; then printf '\001'; else printf '\000'; fi
head -c 446 /dev/zero
EOF
chmod +x "$FAKE_BIN/dd"
cat > "$FAKE_BIN/systemctl" <<'EOF'
#!/bin/sh
printf '%s\n' "$*" >> "$FAKE_SYSTEMCTL_LOG"
EOF
chmod +x "$FAKE_BIN/systemctl"
cat > "$FAKE_BIN/readlink" <<'EOF'
#!/bin/sh
if [ "${1:-}" = -f ]; then
    case "$2" in
        "/sys/class/block/${FAKE_SLOT_BLOCK:-none}")
            printf '%s\n' "/sys/devices/platform/soc/3f204000.spi/spi_master/spi0/spi0.1/mmc_host/mmc2/mmc2:0000/block/mmcblk2/$FAKE_SLOT_BLOCK"
            exit 0
            ;;
        /sys/class/block/*)
            printf '%s\n' "/sys/devices/platform/soc/3f980000.usb/usb1/1-1/1-1:1.0/host0/target0:0:0/0:0:0:0/block/sda/${2##*/}"
            exit 0
            ;;
    esac
fi
exec /usr/bin/readlink "$@"
EOF
chmod +x "$FAKE_BIN/readlink"
cat > "$FAKE_BIN/chown" <<'EOF'
#!/bin/sh
printf '%s\n' "$*" >> "$FAKE_CHOWN_LOG"
EOF
chmod +x "$FAKE_BIN/chown"
cat > "$FAKE_BIN/stat" <<'EOF'
#!/bin/sh
set -eu
if [ "$#" -eq 3 ] && [ "$1" = -c ] && [ "$3" = "${FAKE_STORAGE_CONFIG:-}" -o "$3" = "${FAKE_STORAGE_STATE:-}" ]; then
    case "$2" in
        %u) printf '0\n' ;;
        %a) printf '640\n' ;;
        *) exec /usr/bin/stat "$@" ;;
    esac
    exit 0
fi
exec /usr/bin/stat "$@"
EOF
chmod +x "$FAKE_BIN/stat"

assert_failed() {
    if "$@" >/dev/null 2>&1; then
        printf 'expected command to fail: %s\n' "$*" >&2
        exit 1
    fi
}

assert_file_value() {
    expected=$1
    file=$2
    actual=$(cat "$file")
    [ "$actual" = "$expected" ] || {
        printf 'expected [%s] in %s, got [%s]\n' "$expected" "$file" "$actual" >&2
        exit 1
    }
}

new_fake_configfs() {
    root=$1
    mkdir -p "$root/config/usb_gadget" "$root/udc" "$root/udc-target"; ln -s ../udc-target "$root/udc/fake-udc"
    mkdir -p "$root/net/wlan0"
    printf '%s\n' 'DC:A6:32:12:1A:2F' > "$root/net/wlan0/address"
}

run_action() {
    root=$1
    action=$2
    config=$3
    shift 3
    env \
        "FAKE_GADGET=$root/config/usb_gadget/octessera" \
        "FAKE_MIDI=$root/config/usb_gadget/octessera/functions/midi.usb0" \
        "FAKE_UAC2=$root/config/usb_gadget/octessera/functions/uac2.usb0" \
        "FAKE_MASS=$root/config/usb_gadget/octessera/functions/mass_storage.usb0" \
        "FAKE_CONFIGFS_ROOT=$root/config" \
        "FAKE_SD_MOUNT=$root/sd-card" \
        "FAKE_MOUNT_MARKER=$root/mounted" \
        "FAKE_STORAGE_DEVICE=/dev/loop0" \
        "FAKE_STORAGE_CONFIG=$root/usb-storage.conf" \
        "FAKE_STORAGE_STATE=$root/storage.state" \
        "FAKE_MOUNT_LOG=$root/mount.log" \
        "FAKE_CHOWN_LOG=$root/chown.log" \
        "FAKE_SYSTEMCTL_LOG=$root/systemctl.log" \
        "SD_REPAIR_STATE=$root/needs-repair" \
        "SD_REPAIRED_STATE=$root/repaired" \
        "$@" \
        "OCTESSERA_USB_CONFIG=$config" \
        "OCTESSERA_DEVICE_CONFIG_VALIDATOR=$SCRIPT_DIR/stage4-octessera/files/root/usr/local/lib/octessera/device_config.py" \
        "OCTESSERA_USB_CONFIGFS_ROOT=$root/config" \
        "OCTESSERA_USB_GADGET_ROOT=$root/config/usb_gadget/octessera" \
        "OCTESSERA_USB_UDC_ROOT=$root/udc" \
        "OCTESSERA_USB_STORAGE_CONFIG=$root/usb-storage.conf" \
        "OCTESSERA_USB_SD_MOUNT=$root/sd-card" \
        "OCTESSERA_SD_CARD_LIB=$SCRIPT_DIR/../storage/octessera-sd-card-lib.sh" \
        "SD_DISKSEQ_STATE=$root/diskseq" \
        "OCTESSERA_USB_STORAGE_STATE=$root/storage.state" \
        "OCTESSERA_USB_LIFECYCLE_LOCK=$root/lifecycle.lock" \
        "OCTESSERA_USB_NET_ROOT=$root/net" \
        "OCTESSERA_USB_MACHINE_ID=$root/machine-id" \
        "PATH=$FAKE_BIN:$PATH" \
        sh "$SCRIPT" "$action"
}

run_setup() {
    root=$1
    config=$2
    shift 2
    run_action "$root" setup "$config" "$@"
}

run_teardown() {
    root=$1
    shift
    run_action "$root" teardown /dev/null "$@"
}

run_storage_action() {
    root=$1
    action=$2
    config=$3
    shift 3
    run_action "$root" "$action" "$config" "$@"
}

write_config() { printf '%s\n' "$2" > "$1"; }
prepare_storage_root() {
    root=$1
    new_fake_configfs "$root"
    write_config "$root/usb-storage.conf" 'BACKING_DEVICE=/dev/loop0'
}

MIDI_CONFIG=$TEST_ROOT/midi.json
COMBINED_CONFIG=$TEST_ROOT/combined.json
AUDIO_CONFIG=$TEST_ROOT/audio.json
write_config "$MIDI_CONFIG" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":false,"hdmi":true},"usb":{"midiOutEnabled":true,"dataRole":"gadget"}}}'
write_config "$COMBINED_CONFIG" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":true,"hdmi":false},"usb":{"midiOutEnabled":true,"dataRole":"gadget"}}}'
write_config "$AUDIO_CONFIG" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":true,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'

write_config "$TEST_ROOT/audio-100.json" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":false,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'
write_config "$TEST_ROOT/audio-010.json" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":false,"usb":true,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'
write_config "$TEST_ROOT/audio-001.json" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":false,"usb":false,"hdmi":true},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'
write_config "$TEST_ROOT/audio-110.json" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":true,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'
write_config "$TEST_ROOT/audio-101.json" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":false,"hdmi":true},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'
write_config "$TEST_ROOT/audio-011.json" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":false,"usb":true,"hdmi":true},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'
write_config "$TEST_ROOT/audio-111.json" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":true,"hdmi":true},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'
write_config "$TEST_ROOT/audio-zero.json" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":false,"usb":false,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'
write_config "$TEST_ROOT/legacy-mixed.json" '{"kind":"octessera.config","schemaVersion":2,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":false,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'
write_config "$TEST_ROOT/audio-extra.json" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":false,"hdmi":false,"extra":false},"usb":{"midiOutEnabled":false,"dataRole":"gadget"}}}'
write_config "$TEST_ROOT/usb-extra.json" '{"kind":"octessera.system","schemaVersion":1,"runtimeConfig":{"audioOutputs":{"dac":true,"usb":true,"hdmi":false},"usb":{"midiOutEnabled":false,"dataRole":"gadget","unexpected":true}}}'
write_config "$TEST_ROOT/audio-malformed.json" '{'
