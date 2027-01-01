# Orange Pi production image and runtime reference

The technical reference for the Orange Pi Zero 2W production Armbian image:
artifacts, boot configuration, storage, overlays, kernel checks, and USB
identity. Use the [Orange bring-up procedure](orange-pi-armbian-bringup.md) for
a board session and
[`docs/workflows/image-construction.md`](../../docs/workflows/image-construction.md)
to build an image. Accounts, store paths, audio PCMs and service limits for
both boards are in [`docs/board-profiles.md`](../../docs/board-profiles.md);
the service, power, updater and SD2 lanes are in
[`docs/runtime-boundaries.md`](../../docs/runtime-boundaries.md).

## Artifact contract

The fixed production path is Armbian Debian 13/Trixie for the exact board ID
`orangepizero2w`. A production image uses a version-qualified
`octessera-<version>-orange-pi-zero-2w.img.xz` name with a matching SHA-256
file. Its build metadata in `/etc/octessera/build-metadata.env` records
`OCTESSERA_BOARD_PROFILE_ID=orange-pi-zero-2w` and the runtime hashes, and its
runtime metadata declares `artifact_kind=production-runtime`,
`runtime_ready=true`, and `orange-pi-zero-2w`.

Production stages the exact hash-bound three-file runtime bundle:
`octessera-pi`, `octessera-runtime.json`, and `SHA256SUMS`. There is no
diagnostic image.

`octessera.service` runs the runtime as the locked `octessera-runtime`
account; the interactive `octessera` account is for setup and administration.
Readiness follows selected-route state, initialized control-surface devices,
and the first rendered runtime frame.

## HDMI plug-event log mitigation

A loose or intermittent HDMI plug can make the fixed H618 controller repeat
`sun8i-dw-hdmi 6000000.hdmi: EVENT=plugin` until Armbian's 50 MB RAM log fills.
Orange images install `/etc/rsyslog.d/00-octessera-orange-hdmi-plugin.conf`
(root-owned, mode `0644`). Its exact `$msg` match stops only that rsyslog
file-writing copy, before the default file rules; other HDMI and kernel
messages stay visible, and journald keeps its bounded copy.

If it happens, power the board down and reseat the hardware. For read-only
checks use `rsyslogd -N1 -f /etc/rsyslog.conf` and `journalctl -k --no-pager`.

## Boot configuration writes

`/boot/armbianEnv.txt` is written only at image build. Armbian's
`armbian-hardware-optimize.service` normally runs `add_usb_storage_quirks` on
every boot, which rewrites the file with appends and `sed -i` passes and no
fsync; a power cut in that window could truncate it.

- `userpatches/customize-image.sh` writes the BSP's default
  `usbstoragequirks=0x2537:0x1066:u,0x2537:0x1068:u` line (Armbian's build does
  not), then replaces only that one call in
  `/usr/lib/armbian/armbian-hardware-optimization` with a no-op. The rest of
  the service still runs.
- The build fails if the BSP script no longer has exactly that call and
  function, and the built-image smoke check verifies both the line and the
  disabled call.
- A BSP package upgrade on a board restores the call until the next Octessera
  image.

## SD2 and USB storage

The rules below hold on both boards.

- USB host mode is for keyboards and MIDI controllers. The kernel enumerates
  USB drives, but Octessera keeps samples and saves on the microSD card, extra
  samples on SD2, and mounts nothing else.
- SD2 is the single FAT32/exFAT partition (or a whole card formatted that way),
  whatever its label, on the card behind the SPI SD host from the SPI1 overlay
  (`/sys/devices/platform/soc/5011000.spi/spi_master/spi1/spi1.1/mmc_host/`;
  the Raspberry uses `3f204000.spi/.../spi0.1`). An empty slot or a card
  without such a partition means no SD2, a card with several is refused, and
  USB drives are ignored.
- SD2 is mounted read-only: nothing on either board writes to it during play
  (recordings, saves, presets and backups live on SD1, and restore never
  crosses into the mount). It is remounted read-write only for the moment the
  helper needs to create a missing `octessera/samples` folder. SD2 transfers
  write through the USB gadget with the card unmounted, so a pull outside a
  transfer leaves a clean volume.
- Before mounting, the shared SD helper reads the volume's dirty flag (exFAT
  VolumeFlags, FAT boot-sector state). If it is set, it runs `fsck.exfat -p` or
  `fsck.vfat -a` with a 60 s timeout (killed 5 s later if it ignores the stop)
  and logs the result. Only a check that leaves the flag clear counts as a
  repair, since exit code 1 also covers read errors; exit 1 with a flag that
  can no longer be read is a failed check.
- A repair writes `/run/octessera-sd-card.repaired` (device, disk sequence and
  a timestamp) once the repaired card has mounted. The app opens the
  `SD card repaired` popup once per new value (after the startup splash if it
  arrives during it) and keeps the last value it showed in
  `sd-card-repair-shown` in its store folder, so an app restart does not show
  the same repair again. A repaired card that then fails to mount gets the
  needs-repair marker instead.
- A failed or timed-out check leaves SD2 unmounted and writes
  `/run/octessera-sd-card.needs-repair`, so the sample browser says the card
  needs repair. The marker goes when a card mounts or the slot is empty.
- Pulling the card fires the slot's udev `remove` rule, which starts the SD
  card service. Finding no card, it lazily unmounts the stale SD2 mount and
  clears both markers, unless an SD2 transfer owns the card.
- After an SD2 transfer, a card the computer left dirty is not checked inside
  the transfer's 12 s budget: the transfer starts the SD card service with
  `--no-block`, which owns the check. A transfer stopped after the card was
  pulled restores the normal USB gadget and leaves SD2 absent.
- Both images install `dosfstools` and `exfatprogs`.

## Setup portal and first boot

The setup portal source is `userpatches/overlay`; the Raspberry image installs
it from there and keeps only its own setup profile, request directories and
page in `tools/pi-image/stage4-octessera/files/root`. Setup changes ship
through a full constructor image.

- The portal owns first-boot setup: anyone who joins the setup hotspot before
  completion can configure it. The production constructor removes
  `/root/.not_logged_in_yet` so Armbian's interactive vendor wizard does not
  compete with it.
- `armbian-firstrun.service` stays enabled with
  `OPENSSHD_REGENERATE_HOST_KEYS=true`, and `armbian-resize-filesystem.service`
  stays enabled for first-boot filesystem growth.
- Octessera adds no shared SSH password or baked SSH key. Fresh images mask the
  profile's SSH units until the portal finalizes SSH; host keys are generated
  on-device only.
- SSH choices: Key mode installs the selected key and keeps password
  authentication off. Password mode sets the selected `octessera` password and
  enables password authentication. None removes the key, locks the account,
  and leaves SSH masked.
- The image boots offline without waiting for a network. `NetworkManager`
  stays installed, while `dnsmasq.service`,
  `systemd-networkd-wait-online.service`, and
  `NetworkManager-wait-online.service` are disabled. The setup service is
  disabled, and only `octessera-setup-request.path` is enabled. Networking and
  SSH are opt-in from
  `System > Connections > Wi-Fi > Setup Portal > Open Portal`; the image does
  not start a hotspot or SSH automatically.

After boot, useful setup checks are:

```sh
systemctl status octessera-setup.service
journalctl -u octessera-setup.service --no-pager
systemctl is-enabled ssh.service || true
ls /etc/ssh/ssh_host_* 2>/dev/null || true
cat /etc/octessera/build-metadata.env
```

## Device-tree overlays

### SPI1 OLED and SD2

- Source: `userpatches/overlay/usr/local/share/octessera/device-tree/octessera-h618-spi1-oled-sd2.dts`.
- Installed source: `/usr/local/share/octessera/device-tree/octessera-h618-spi1-oled-sd2.dts`.
- Installed DTBO: `/boot/overlay-user/octessera-h618-spi1-oled-sd2.dtbo`.
- Boot enablement: `user_overlays=octessera-h618-spi1-oled-sd2` in `/boot/armbianEnv.txt`.
- Required I2C enablement: `overlays=i2c1-pi` in `/boot/armbianEnv.txt`.

It enables SPI1 data plus CS0 and CS1 on the reviewed H618 pin groups, creates
one `rohm,dh2228fv` OLED device capped at 16 MHz, and creates an
`mmc-spi-slot` SD2 device on CS1 capped at 10 MHz. On the fixed PCB, SD2 chip
select is header pin 26: H618 PH9, the SPI1 CS1 pin with mux `0x4`. The OLED
stays on SPI1 CS0.

The SD2 card detect is the OLED module's CD line on header pin 38 (H618 PI4,
pull-up, high when a card is present), set through the binding's legacy
`gpios` property. Without it the kernel polls the empty slot over SPI1 many
times a second, which floods the journal on the debug-enabled Armbian kernel.
The overlay adds no GPIO chip select, broken-card-detect, or non-removable
properties.

Image customization resolves the boot-selected DTB; DTBO and
boot-environment writes are atomic. Before any OLED transfer on a board,
verify the live SPI1 node and pinmux, the coexistence of the OLED and microSD
wiring with the live kernel and electrical setup, and keep a recovery path for
`/boot/armbianEnv.txt`.

SD2 requires `CONFIG_MMC=y` and `CONFIG_MMC_BLOCK=y`. `CONFIG_MMC_SPI` may be
built in or modular: a modular build installs `mmc_spi` through
`/etc/modules-load.d/octessera-orange-sd-card.conf`; a built-in build installs
no module-load entry or `mmc_spi` module.

### Audio

The production DAC is owned by the Octessera AHUB audio overlay and is enabled
only by the mandatory `octessera_audio` Armbian extension. The boot composition
is the selected H618 DTB, stock `sun50i-h616-i2c1-pi.dtbo`, SPI1, input-routing,
then `octessera-ahub0-pcm5102.dtbo`. The audio overlay uses APB0/DMA3/TDM0,
PI1/PI2 `i2s0`, and PI3 `i2s0_dout0` to expose the playback-only
`octessera-dac` card (ALSA id `octesseradac`, route
`hw:CARD=octesseradac,DEV=0`). It uses the vendor dummy-codec topology, does
not claim MCLK, and does not depend on a `CONFIG_SND_SOC_PCM5102A` driver or a
PCM5102A codec node/link.

### Input routing

The image frees the UART0 pins for input: SW3's encoder switch (PH0, physical
pin 8) and the shared Seesaw INT line (PH1, physical pin 10).

- Source: `userpatches/overlay/usr/local/share/octessera/device-tree/octessera-h618-input-routing.dts`.
- Installed source: `/usr/local/share/octessera/device-tree/octessera-h618-input-routing.dts`.
- Installed DTBO: `/boot/overlay-user/octessera-h618-input-routing.dtbo`.

It is a separate overlay, not combined with the SPI or AHUB overlays. Against
the boot-selected `sun50i-h618-orangepi-zero2w.dtb`, the image build checks
that the merge disables UART0, selects the PH0/PH1 `gpio_in` pull-up group and
clears `/chosen/stdout-path`. It also removes the exact `console=ttyS0`
boot-argument tokens and masks `serial-getty@ttyS0.service`, so there is no
serial console. Do not enable the overlay on another board or kernel.

Without the overlay the running kernel does not get SW3's click line or the
Seesaw INT line, and the runtime enters hardware fault mode naming `Encoders`
and `Key signal`.

## Samples and musical defaults

The image stages the complete `samples/` library. The musical-default
provisioner seeds `system.json` and `default.patch.json` when both are missing,
and validates an existing pair without replacing it. It refuses a legacy mixed
`default.json` or an incomplete pair. Boot does not copy or replace sample
media. The technical manifest records each sample file's path, size, and
SHA-256.

Stage and inspect those assets before an Armbian build:

```sh
bash tools/armbian-image/stage-musical-assets.sh
bash tools/armbian-image/test-musical-assets.sh
```

## Kernel and audio checks

The `octessera_midi` extension requests only `CONFIG_SND_SEQUENCER=m`,
`CONFIG_SND_RAWMIDI=m`, and `CONFIG_SND_USB_AUDIO=m`, and forces
`# CONFIG_RT_GROUP_SCHED is not set`. Keep cgroup v2,
`kernel.sched_rt_period_us=1000000`, and `kernel.sched_rt_runtime_us=950000`.
The installed module-load file contains only `snd_seq` and `snd_seq_midi`.

Run these on the installed image, against the matching kernel package and
Armbian image:

```sh
uname -r
modinfo snd_seq
modinfo snd_seq_midi
modinfo snd_usb_audio
test -c /dev/snd/seq
aconnect -l
kernel_config=/boot/config-$(uname -r)
grep -qxF '# CONFIG_RT_GROUP_SCHED is not set' "$kernel_config"
! grep -qE '^CONFIG_RT_GROUP_SCHED=' "$kernel_config"
test "$(stat -fc %T /sys/fs/cgroup)" = cgroup2fs
test "$(sysctl -n kernel.sched_rt_period_us)" = 1000000
test "$(sysctl -n kernel.sched_rt_runtime_us)" = 950000
```

These reject an enabled or modular RT group scheduler and verify the global
throttle and cgroup mode. A FIFO callback result does not replace them.

To check the callback's FIFO 70 outside the service, leave the default priority
unset. The binary starts only through the boot OLED handoff, so stop the
service after it has run this boot and start the candidate as the service user
with the board profile and `OCTESSERA_OLED_BOOT_HANDOFF=v1` (the unit's
`OCTESSERA_CANDIDATE_HEALTH_PATH` is optional and left out), as
[the profiling workflow](../../docs/workflows/pi-development-and-profiling.md#pi-ui-and-audio-profiling)
describes. Then inspect the running process:

```sh
sudo systemctl stop octessera.service
chmod 0755 /tmp/octessera-pi
sudo systemd-run --unit=octessera-fifo --property=Restart=no \
  --property=User=octessera-runtime --property=Group=octessera-runtime \
  --property=LimitRTPRIO=70 --property=LimitMEMLOCK=infinity \
  --property=RuntimeDirectory=octessera --property=RuntimeDirectoryMode=0755 \
  "--property=SupplementaryGroups=audio i2c spi gpio tty video input" \
  --setenv=OCTESSERA_EXPECTED_BOARD_PROFILE=orange-pi-zero-2w \
  --setenv=OCTESSERA_OLED_BOOT_HANDOFF=v1 \
  --setenv=OCTESSERA_PI_STORE_DIR=/var/lib/octessera/presets \
  --setenv=OCTESSERA_PI_SAMPLES_DIR=/var/lib/octessera/samples /tmp/octessera-pi
sleep 5
pid=$(systemctl show -p MainPID --value octessera-fifo)
ps -L -p "$pid" -o pid,tid,cls,rtprio,comm
ps -L -p "$pid" -o cls=,rtprio= | awk '$1 == "FF" && $2 == 70 { found = 1 } END { exit found ? 0 : 1 }'
! journalctl -u octessera-fifo | grep -q 'audio callback RT promotion not qualified'
sudo systemctl stop octessera-fifo
sudo systemctl start octessera.service
```

## USB identity boundary

The combined configfs service accepts only the verified UDC
`musb-hdrc.4.auto`; absence, a different controller, a bound controller, or an
existing configfs gadget fails closed. It creates only UAC2 and MIDI functions,
binds the UDC last, and exposes no mass storage during normal operation.
Teardown unbinds first, removes configuration links and functions, then removes
the gadget tree. Setup and teardown share one exclusive lifecycle lock; a
concurrent operation fails before changing the gadget.

SD2 transfer is a separate fixed root-owned storage-control action using the
same UDC and lifecycle lock. It unmounts the slot-bound SD2 card before binding
a writable/removable mass-storage LUN and restores the normal UAC2/MIDI gadget
after host eject and stop.

Every host-visible name is `Octessera (Orange <suffix>)` in all three modes:
the product string, configuration string, UAC2 `function_name`, and MIDI
`interface_string`. `<suffix>` is the same last four lowercase hex digits of
the `wlan0` MAC that the `Octessera Setup <suffix>` hotspot uses, so the
computer and the OLED name the same board. Without a valid `wlan0` MAC the
suffix falls back to the last four hex digits of `/etc/machine-id`, then to
`0000`. The board-local f_midi `id`, which becomes the ALSA card id, stays
`Octessera MIDI`, and the serial number stays `octessera-orange-pi`. The legacy
Windows MEDIA `FriendlyName` may remain `MIDI function`.

MIDI and combined modes require the patched production kernel's writable
`interface_string`. The composer writes the board name without a trailing LF,
verifies byte-for-byte readback, and only then creates the MIDI link and binds
the UDC. Missing, write, readback, and bind failures roll back the partial
gadget. The Linux Foundation VID/PID values are local-validation values, and
defaults remain disabled.

Inspect the installed service without binding a new gadget:

```sh
systemctl status octessera-orange-usb-gadget.service
cat /sys/class/udc/musb-hdrc.4.auto/function
ls /sys/kernel/config/usb_gadget/octessera-orange-pi/functions
```

The standalone composer follows the same contract and lifecycle for
fake-configfs tests:

```sh
bash ./tools/orange-pi/test-orange-pi-usb-gadget.sh
```
