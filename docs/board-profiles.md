# Board profiles

The board-specific facts for the two supported boards. Octessera uses explicit
profile IDs at every build and artifact boundary:

- `raspberry-pi-zero-2w` for the Raspberry Pi Zero 2 W;
- `orange-pi-zero-2w` for the Orange Pi Zero 2W.

Contracts both boards share (scheduler, threads, audio routing, OLED boot
handoff, setup portal, device apply, updater) live in
[`runtime-boundaries.md`](runtime-boundaries.md). Orange image details are in
the [Orange production reference](../hardware/docs/orange-pi-production-reference.md).

## Naming

| Layer | Names |
| --- | --- |
| General native crates | `crates/platform-core`, `crates/playback-runtime`, other board-agnostic crates |
| Desktop simulator | `apps/desktop`, `@octessera/desktop`, `octessera-desktop` |
| Shared hardware host | `apps/pi-zero`, `octessera-pi` (serves both boards) |
| Raspberry Pi Zero 2 W | `raspberry-pi-zero-2w`, `tools/pi` |
| Orange Pi Zero 2W | `orange-pi-zero-2w`, `tools/orange-pi` |

Cargo features:

- HAL (`octessera-hal`): `raspberry-pi-zero-2w` and `orange-pi-zero-2w`.
- App (`octessera-pi`): `hardware-raspberry-pi-zero-2w` and
  `hardware-orange-pi-zero-2w`. Both pull in the routing-tree executor.

## Shared AArch64 target

Both boards are Cortex-A53. `.cargo/config.toml` builds with
`target-cpu=cortex-a53` and `-aes,-sha2`: NEON and CRC are on both boards, but
the Raspberry does not expose the optional AES and SHA2 extensions.

## Build metadata and cross-builds

- `tools/pi/build-rpi-opi-cross.ps1` accepts exactly the two IDs (default
  Raspberry), selects the matching app feature, and for Raspberry builds writes
  `octessera-pi.metadata.json`.
- The Raspberry deploy, provision, preflight, pi-gen, and Raspberry Pi Imager
  tools accept only `raspberry-pi-zero-2w`. They reject Orange rather than
  guess at pins, GPIO numbering, or an audio backend. Orange image work stays
  on the Armbian path.
- Raspberry binaries expose `--print-build-metadata`. Release manifests,
  installed service metadata, and device ZIP names carry the same ID, so a
  mismatched binary or artifact fails closed wherever the host can check.
- On Orange, the installed
  `/opt/octessera/releases/<version>/octessera-runtime.json` is the
  production-runtime contract; a deployed development binary is identified by
  its `sha256sum`.

## Accounts, stores, and setup

| | Raspberry | Orange |
| --- | --- | --- |
| Image path | pi-gen | Armbian |
| Runtime account | `pi` | locked `octessera-runtime` |
| Setup/admin account | `pi` | `octessera` |
| Initial admin password | `raspberry`, expired | `octessera`, expired |
| `root` | locked | locked |
| Presets | `/home/pi/presets` | `/var/lib/octessera/presets` |
| Samples | `/home/pi/samples` | `/var/lib/octessera/samples` |
| Service limits | `LimitRTPRIO=80`, `CAP_SYS_NICE` + `CAP_SYS_TTY_CONFIG` (drop-in `audio-realtime.conf`) | `LimitRTPRIO=70`, no `CAP_SYS_NICE` |

Both boards expose the same `System > Connections > Wi-Fi > Setup Portal` flow
and the same `System > Maintenance > Backup / Restore` service on the regular
`wlan0` IPv4 address, port 8081. Desktop reports both as unsupported. Fresh
images never start a hotspot on their own. See the
[setup portal boundary](runtime-boundaries.md#setup-portal-boundary).

The Orange service's only ambient and bounding capability is
`CAP_SYS_TTY_CONFIG`, for native VT leasing. The Raspberry service sandbox is
described in [Raspberry service sandbox](runtime-boundaries.md#raspberry-service-sandbox).

## OLED boot handoff

Both boards play the same boot sweep and use the same exclusive
`/run/octessera-boot` lock and status protocol. They differ only in the early
writer:

- Raspberry's selected initramfs writes one static logo+wordmark frame, then a
  root-installed systemd service runs the sweep through the Pi SPI/GPIO
  adapter.
- Orange's selected initramfs writes one static RGB565 frame with its fixed
  Python closure, then a root-installed Python OLED utility runs the H618
  SPI/GPIO sweep.

Either board may stay blank until its first writer runs, which writes its first
frame before it switches the panel on. The full contract,
including HDMI terminal and VT ownership, is the
[OLED boot handoff boundary](runtime-boundaries.md#oled-boot-handoff-boundary).
Constructor outputs and repository checks do not replace looking at the actual
panel.

## Audio routes

Jack is always on and is the readiness route. USB Audio and HDMI Audio are
independently selectable mirrors of the Jack mix, so the Pi menus omit the
no-op Jack toggle (desktop keeps its own). See
[Jack and mirror outputs](runtime-boundaries.md#jack-and-mirror-outputs).

The HAL fixes each board's ALSA PCMs (`crates/hal/src/board_profiles.rs`):

| Route | Raspberry | Orange |
| --- | --- | --- |
| Jack | `hw:CARD=sndrpihifiberry,DEV=0` | `hw:CARD=octesseradac,DEV=0` |
| USB | `hw:CARD=UAC2Gadget,DEV=0` | `hw:CARD=UAC2Gadget,DEV=0` |
| HDMI | `hw:CARD=vc4hdmi,DEV=0` | `hw:CARD=HDMI,DEV=0` |

- Both boards open and watch the Jack stream through the same code. Only the
  stream-config selection differs: the Raspberry forces stereo at the project
  rate onto the HiFiBerry PCM's default config, and the Orange picks the best
  supported stereo config of the `octessera-dac` PCM.
- The Orange Jack card is built during image construction from the AHUB0
  vendor dummy-codec route. No manual or experimental overlay is involved.
- Both boards use the HDMI connector `/sys/class/drm/card0-HDMI-A-1`; Raspberry
  code pins that card0 identity and never falls back to card1. This
  establishes the connector, not that HDMI audio is audible.
- MIDI goes through the native host adapter, including USB MIDI when the
  configured gadget port is present.

Thread CPUs and priorities are in the
[board thread map](runtime-boundaries.md#board-thread-map).

## Raspberry USB data role

`usb.dataRole` in `/home/pi/presets/system.json` selects the role:

- `gadget` (the default; `Computer` in the menu) enables the image-side Audio/MIDI gadget and the SD2
  transfer path.
- `host` (`USB Gear`) disables both, and turns USB Audio and MIDI to the computer off in the same apply.

Finishing the `USB To` edit saves System and applies the role live (see
[Raspberry USB data role](runtime-boundaries.md#raspberry-usb-data-role)). The
helper also rewrites the exact `[all]` boot-config line, so the next boot keeps
the role; if the live step fails, the OLED shows
`USB apply failed, reboot to apply`. An active SD2 transfer rejects USB Gear before
`system.json` is written. See
[Live device settings](menu-tree/system.md#live-device-settings).

Full image construction or Pi provisioning installs the role helper and boot
contract. Runtime updates and fast binary deploys never touch boot
configuration.

## Orange specifics

### USB gadget

The image-side gadget reads `/var/lib/octessera/presets/system.json`:
`audioOutputs.usb` enables the fixed 44.1 kHz stereo UAC2 function and
`usb.midiOutEnabled` the MIDI function, giving no gadget, MIDI only, UAC2 only,
or combined. HDMI and Jack do not affect it. The Linux Foundation VID/PID
values are for local validation only, not a public product identity. Composer
details are in
[Orange Pi tools](../tools/orange-pi/README.md#orange-pi-usb-gadget-composer).

### Shutdown cleanup

On SIGINT the runtime shows the normal shutdown frame, clears the LEDs with a
bounded 750 ms cleanup/retry (the shared `render_loop.rs` and `seesaw_io.rs`
timeouts), and waits for the OLED-off acknowledgement. Workers are joined only
after that acknowledgement, never after a cleanup timeout. Synchronous device
calls can still outlast the bound.

### Control surface and buses

- The NeoTrellis needs its exact validated bus, wiring, and addresses; there is
  no alternate bus, address, or fallback.
- Seesaw INT and the encoders use the HAL's gpiocdev v2 edge backend. All four
  Orange encoder descriptors reverse literal board A/B direction at the Orange
  event boundary.
- The production image applies the input-routing overlay before the service
  starts, so all four encoder switches work. SW3's switch is physical pin 8
  (H618 PH0, line 224), which is UART0 TX until the overlay disables UART0.
- The shared Seesaw INT net is physical pin 10, H618 PH1 (UART0 RX), line 225.
  It is only free once the overlay has released UART0.
- On both boards the runtime claims every encoder A/B/switch line and the
  Seesaw INT line at startup. Any line it cannot claim enters hardware fault
  mode with `HARDWARE FAULT` naming `Encoders` or `Key signal`, instead of
  falling back to polling.
- The HAL descriptors record `/dev/i2c-2` at `5002400.i2c`, `/dev/spidev1.0` at
  `5011000.spi`, and encoder offsets on `300b000.pinctrl`. The OLED runs at
  16 MHz.

Like the Raspberry, the Orange scans the NeoTrellis and NeoKey when INT falls or
stays low, plus a 100 ms safety poll. The NeoKey only reports key levels: a
key's change counts at once when an immediate reread agrees, then the key
ignores changes for 8 ms. While a key read differently inside that lockout, or
its two reads disagreed, the scan repeats every 4 ms until it settles. A line
that is still low after a scan found no input is held, not signalling, and is
rescanned at most every 10 ms until it rises or a new edge arrives.

Runtime readiness means healthy required audio, initialized control-surface
devices, and the first rendered snapshot.

### Production image

Orange images are named `octessera-<version>-orange-pi-zero-2w.img.xz`; their
SHA-256 is in the release's `SHA256SUMS.txt`. They contain the hash-bound
runtime bundle (`octessera-pi`, `octessera-runtime.json`, `SHA256SUMS`) and
declare `artifact_kind=production-runtime` and `runtime_ready=true`. There is
no separate diagnostic image; bring-up uses the production image and its menu
Hardware Test.

## Raspberry Seesaw bus

The Raspberry Seesaw bus is the hardware I2C controller at 400 kHz, scanned on
interrupt rather than by polling. An LED frame writes and latches only the
NeoTrellis boards whose pixels changed (all four after a restart or a failed
write), then leaves the bus idle for 1 ms while they refresh. The sleep twinkle
keeps at most three grid tiles lit, plus at most one that just went dark, so a
frame usually writes one or two NeoTrellis boards and never more than four.

A loose contact in the grid cable can hang a Seesaw so that SDA and SCL stay low
until a power cycle; a soft reboot does not clear it. This was reproduced by
moving the cable. The controller's clock-stretching defect may do the same, very
rarely. The hardware fault screen asks for a power cycle, and
`i2c-fault-lines.log` beside the store records the SDA and SCL levels at the
fault. 400 kHz stays because lower rates read more flipped bits. The
bit-banged `i2c-gpio` overlay, which handles clock stretching, is rejected
because its busy-wait shares CPU 0 with the runtime loop and costs milliseconds
of runtime lateness.
