# Orange Pi Zero 2W Armbian bring-up

The ordered workbench procedure for bringing up an Orange Pi Zero 2W on the
production Armbian image. Image, service, storage, audio, and USB contracts
live in the [Orange production reference](orange-pi-production-reference.md);
image construction is in
[`docs/workflows/image-construction.md`](../../docs/workflows/image-construction.md).

This is a hardware gate. Do not copy Raspberry Pi constants, overlays, or
`rppal` GPIO assumptions into Orange support until these checks pass on the
target board and image. The Raspberry and Orange images, pinouts, ports, and
recovery paths are not interchangeable.

## Target

- Board: Orange Pi Zero 2W, 2 GB RAM.
- Production image: Armbian Debian 13/Trixie for Orange Pi Zero 2W.
- Wiring: the same Octessera PCB and harness as the Raspberry build, with
  Orange-specific pin and port mapping.
- Profile `orange-pi-zero-2w`; Armbian board ID `orangepizero2w`. See
  [`docs/board-profiles.md`](../../docs/board-profiles.md).

## Encoder mapping

H618 offsets use `port base + pin` (`PC12 = 76`, `PI14 = 270`). Do not use
Raspberry BCM numbering.

| Encoder | A physical / H618 / offset | B physical / H618 / offset | Switch physical / H618 / offset | Implementation |
| --- | --- | --- | --- | --- |
| SW1 main | 29 / PI0 / 256 | 31 / PI15 / 271 | 32 / PI11 / 267 | available |
| SW2 aux1 | 33 / PI12 / 268 | 22 / PI6 / 262 | 11 / PH2 / 226 | available |
| SW3 aux2 | 13 / PH3 / 227 | 7 / PI13 / 269 | 8 / PH0 / 224 | available once UART0-disabled routing is applied |
| SW4 aux3 | 37 / PI16 / 272 | 18 / PH4 / 228 | 15 / PI5 / 261 | available |

The Orange event boundary reverses all four literal board A/B directions; the
Raspberry path stays `rppal`-based. The SW3 switch line is UART0 TX until the
[input-routing overlay](orange-pi-production-reference.md#input-routing) disables UART0; without it,
startup shows `HARDWARE FAULT` naming the encoders and the key signal. Switch
debounce is 45 ms.

## 1. Choose and inspect the image

Use the Orange production image; never a Raspberry image or a runtime-only
updater ZIP. There is no separate diagnostic image: bring-up uses the
production image and its menu `System > Maintenance > Hardware Test` (see the
[manual hardware test suite](manual-hardware-test-suite.md#on-device-hardware-test)).

Before any board change, inspect the basic Armbian state:

```sh
cat /etc/os-release
uname -a
cat /proc/device-tree/model 2>/dev/null || true
cat /boot/armbianEnv.txt
ls -R /boot/dtb/*/overlay /boot/dtb/overlay 2>/dev/null || true
ls /sys/class/udc 2>/dev/null || true
ls /dev/i2c-* /dev/spidev* 2>/dev/null || true
gpioinfo 2>/dev/null || true
aplay -l 2>/dev/null || true
USB_CONFIG_RE='CONFIGFS_FS|USB_LIBCOMPOSITE|USB_CONFIGFS|USB_F_UAC2|USB_F_MIDI'
zcat /proc/config.gz 2>/dev/null | grep -E "$USB_CONFIG_RE" || true
grep -E "$USB_CONFIG_RE" /boot/config-$(uname -r) 2>/dev/null || true
```

Install `gpiod` if `gpioinfo` is missing. Armbian uses `/boot/armbianEnv.txt`
and U-Boot overlays, not Raspberry `/boot/config.txt`, `dtoverlay=` names, or
BCM numbering. Use the reviewed
[SPI1 OLED+SD2 overlay](orange-pi-production-reference.md#spi1-oled-and-sd2),
not the stock `spidev1_0` overlay, and verify the shared OLED/microSD wiring
with the live kernel and the electrical setup before using it.

## 2. Verify setup and SSH

To exercise the setup portal (the same on both boards):

- at the instrument, choose `System > Connections > Wi-Fi > Setup Portal > Open Portal`;
- join the setup AP and load the captive page;
- apply Wi-Fi, hostname, SSH mode, and login settings;
- wait for the OLED terminal result before reconnecting;
- observe the 10-minute user window after portal readiness and its timeout;
- inspect AP traffic, HTTP responses, the status file at
  `/run/octessera-setup-status/current.json`, logs, and artifacts for secret
  leakage.

An AP disconnect while settings apply is expected. Setup requires a usable
global `wlan0` IPv4 address; it does not require Internet access, a default
route, DNS, or ICMP.

## 3. Check passive peripherals

Before active transfers, GPIO requests, audio, or gadget binding:

- confirm the live DT/pinmux for I2C, SPI1/CS0, OLED D/C/reset, I2S, USB role,
  and UDC;
- check device nodes, GPIO ownership, `aplay -l`, and `/sys/class/udc`;
- scan I2C for the NeoTrellis/NeoKey devices on the correct physical bus;
- run a minimal OLED transfer and confirm MOSI, SCLK, CS, DC, and reset pins;
- use `gpioinfo` and edge events for encoders, buttons, NeoKey, and NeoTrellis;
- record polarity and pull-up/pull-down requirements;
- expose the `octessera-dac` card, use `hw:CARD=octesseradac,DEV=0` at
  44.1 kHz, and run a short playback plus underrun check.

An HDMI/default ALSA sound does not establish the I2S route. Use the DAC pins
and live audio card when checking that route.

## 4. Check USB gadget behavior

Before binding, verify which USB-C port is OTG/data, the power topology, VBUS,
CC and role handling, and host sleep/replug behavior. An empty
`/sys/class/udc`, an unproven role, backfeed, brownout, pre-bound controller,
or failed teardown is a stop condition. Do not use Raspberry `dwc2` assumptions
or bind a pre-existing gadget. The gadget-capable MUSB/peripheral controller is
officially USB0; name physical connectors unambiguously instead of inferring
them from user numbering.

Before connecting a computer to USB0, follow the [safety and power
guidance](../../userdocs/hardware/safety-and-power.md#usb-data). The computer
connects with a USB-C-to-USB-C cable, and its VBUS back-feeds the board: that
is unintended but unavoidable, and no connector choice isolates it. Plug the
computer in only once the instrument is on from the enclosure USB-C input, and
ideally unplug it before a shutdown or power cycle.

1. Run the fake-configfs contract check:

   ```sh
   bash ./tools/orange-pi/test-orange-pi-usb-gadget.sh
   ```

2. On the exact release constructor image, inspect `lsusb -v` and Windows
   `DEVPKEY_Device_BusReportedDeviceDesc`. The product, UAC2 function, MIDI
   interface descriptor, bus-reported value, and MIDI Services endpoints must
   all equal `Octessera (Orange <suffix>)`, matching the
   `Octessera Setup <suffix>` hotspot (see the
   [USB identity boundary](orange-pi-production-reference.md#usb-identity-boundary)).
3. Verify high-speed combined UAC2+MIDI, 44.1 kHz stereo capture of a
   board-generated 1 kHz tone on both channels, and exact MIDI traffic in both
   directions.
4. Verify physical connector mapping, VBUS/CC electrical behavior, physical
   reconnect and host suspend/resume, SD2 mass-storage start/eject/stop
   recovery, and the configured VID/PID values.

## 5. Run the board check

From the workstation, pipe the board check over SSH; it installs and writes
nothing on the board:

```powershell
$OrangeTarget = "octessera@<ORANGE_HOST>"
"BOARD_PROFILE='orange-pi-zero-2w'`n" + (Get-Content -Raw tools/board-dev/board-check.sh) |
  Set-Content -NoNewline -Encoding ascii "$env:TEMP\board-check.sh"
./tools/board-dev/with-board-ssh.ps1 ssh-payload -Board opi -Target $OrangeTarget "$env:TEMP\board-check.sh"
```

It prints one `PASS`/`FAIL` line each for platform, identity, service,
readiness, storage, setup status, OLED handoff, audio route, USB state, and the
CPU fence, without
binding USB, playing audio, or actuating the control surface. A development
deploy runs the same check automatically. `--hardware-noise-test` is a
Raspberry-only profiling-build mode and is rejected on Orange.

## 6. Stop on any failure

Stop before use when any mapping, power, recovery, UDC, I2S, GPIO, OLED,
control-surface, thermal, or service check fails. Fix the source, image,
wiring, or device before continuing.
