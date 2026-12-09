# Manual Hardware Test Suite

Hardware checks for a Raspberry board, plus the on-device Hardware Test both
boards share. Sections 1 to 7 are a Raspberry-only, no-OLED bench bring-up: the
operator watches the hardware while the test runner controls the Pi over SSH.
Tests 2 to 5 describe behavior the runner drives from code it writes for the
session; no runner for them is checked in. Tests 2 and 3 run for up to 90
seconds, or until the operator presses Enter.

## Starting state

- The Raspberry Pi is reachable as `pi@<PI_HOST>`.
- `octessera.service` is disabled and inactive unless a test step starts it.
- The OLED is removed.
- NeoTrellis, NeoKey, DAC/audio, encoders, and power are connected.

Before each session:

```powershell
$PiTarget = "pi@<PI_HOST>"
./tools/pi/pi-preflight.ps1 -Target $PiTarget
```

Inspect the installed power policy. An interactive dry-run with extra
arguments does not check the service context:

```bash
sudo grep -qx 'NoNewPrivileges=no' /etc/systemd/system/octessera.service
sudo stat -c '%u:%g:%a' /etc/sudoers.d/octessera-shutdown
sudo grep -qx 'pi ALL=(root) NOPASSWD: /usr/bin/systemctl poweroff, /bin/systemctl poweroff, /usr/sbin/poweroff, /sbin/poweroff, /usr/bin/systemctl reboot, /bin/systemctl reboot, /usr/sbin/reboot, /sbin/reboot' /etc/sudoers.d/octessera-shutdown
sudo visudo -cf /etc/sudoers.d/octessera-shutdown
```

Expected:

- `/etc/sudoers.d/octessera-shutdown` is root-owned, mode `0440`, and parses
  cleanly. No broad `NOPASSWD: ALL` rule is needed for power controls.
- The runtime unit uses `NoNewPrivileges=no` for its fixed sudo helpers (power,
  update, USB role, SD2), next to `ProtectSystem=strict` with
  `ReadWritePaths=/home/pi /run -/var/lib/octessera -/opt/octessera`.
  `grep NoNewPrivs /proc/$(pidof octessera-pi)/status` shows `0`.
- On a fully assembled Pi, enable the service and replay the physical
  `System > Reboot` and `System > Shutdown` actions. Check the effective
  service policy, `sudo -n -l`, restart counter, boot IDs, and previous-boot
  journals. Require clean power submission with no same-boot service restart;
  do not substitute shell dry-runs.

Then make sure the app is stopped:

```bash
sudo systemctl disable octessera.service
sudo systemctl stop octessera.service
```

## 1. Bus and power baseline

With the app stopped:

```bash
pinctrl get 2
pinctrl get 3
sudo i2cdetect -y -r 1 0x2e 0x3f
vcgencmd get_throttled
aplay -l
```

Expected:

- `GPIO2` / SDA and `GPIO3` / SCL are high when idle.
- NeoTrellis appears at `0x2E`, `0x2F`, `0x30`, `0x31`; NeoKey at `0x3F`.
- `throttled=0x0`.
- ALSA lists `snd_rpi_hifiberry_dac` / `pcm5102a`.

Stop if the clean scan does not match, and fix the wiring before running
active tests.

## 2. NeoTrellis LED sweep

Checks all 64 grid LEDs and the physical coordinate orientation. The runner:

1. clears all grid LEDs;
2. lights each 4x4 board in its own color: `0x2E` magenta, `0x2F` green,
   `0x30` cyan, `0x31` white;
3. sweeps one yellow pixel left-to-right, bottom-to-top in runtime grid
   coordinates;
4. lights the logical corners: `(0,0)` magenta, `(7,0)` green, `(0,7)` cyan,
   `(7,7)` white.

Check that all LEDs light with the right colors, with no rotated, mirrored, or
board-swapped regions. `(0,0)` must be at the lower-left of the play surface;
upper-left means the HAL Y mapping is inverted.

## 3. NeoTrellis button events

Checks that all 64 grid buttons generate press and release events. The runner
clears the grid, logs `grid_press x y` and lights the tile yellow on a press,
logs `grid_release x y` and dims it cyan on release, counts the tiles seen, and
prints the missing coordinates after each pass.

The operator presses each tile once, left-to-right, bottom-to-top, repeats the
four corners, and holds two adjacent tiles briefly.

Expected: every press and release logs exactly once, coordinates follow
lower-left runtime semantics, and no tile stays lit as pressed after release.

## 4. NeoKey LED and button test

Checks the four keys and LEDs without OLED feedback. The runner:

1. lights the keys one at a time: key 0 magenta, key 1 green, key 2 cyan,
   key 3 white;
2. sets all keys dim gray;
3. confirms hands-off readiness, then runs a no-touch idle noise check across
   NeoTrellis, NeoKey, and encoders;
4. on a press, logs it and sets the key bright white; on release, back to dim
   gray.

| NeoKey index | Runtime input |
|---:|---|
| 0 | Back / `button_a` |
| 1 | Space / `button_s` |
| 2 | Shift / `button_shift` |
| 3 | Fn / `button_fn` |

Check the physical left-to-right order, LED color order, and missed
presses/releases. Any idle ghost press, encoder event, or grid event during the
noise check is a failure. Raw NeoKey one-sample glitches whose immediate reread
burst is clean are only warnings, because runtime input confirmation rejects
them.

## 5. Encoder turn and click test

Checks all encoder A/B pins and push switches. The runner logs every turn as
`encoder_turn id delta` and every click as `encoder_press id`, and may flash
NeoKey key 0 for the main encoder and keys 1-3 for the aux encoders.

| Physical control | Runtime ID |
|---|---|
| Main encoder | `main` |
| Aux 1 | `aux1` |
| Aux 2 | `aux2` |
| Aux 3 | `aux3` |

Per encoder, turn one detent clockwise, one counter-clockwise, then quickly for
several detents, and press and release the switch. Check direction polarity,
bounce or duplicate clicks, missing detents, and wrong IDs.

## 6. Audio output test

### HDMI connector (read-only)

Check the fixed connector paths `/sys/class/drm/card0-HDMI-A-1/{status,edid}`
directly; do not enumerate DRM connectors or substitute `card1`:

```bash
set -eu
connector=/sys/class/drm/card0-HDMI-A-1
test -f "$connector/status"
test -f "$connector/edid"
status=$(tr -d '\r\n' < "$connector/status")
edid_bytes=$(wc -c < "$connector/edid")
printf 'HDMI connector: %s\nstatus: %s\nEDID bytes: %s\n' "$connector" "$status" "$edid_bytes"
if [ "$status" = connected ] && [ "$edid_bytes" -gt 0 ]; then
    echo "connector and EDID present"
elif [ "$status" = disconnected ]; then
    echo "connector present without an active display"
elif [ "$status" = connected ] && [ "$edid_bytes" -eq 0 ]; then
    echo "connector present without EDID"
else
    echo "unexpected HDMI connector state" >&2
    exit 1
fi
```

### DAC tone

The runner asks the operator to connect speakers or headphones and set a safe
volume, then plays the direct ALSA tone:

```bash
timeout 15 speaker-test -D hw:0,0 -c 2 -t sine -f 440 -l 1
```

Expected: an audible 440 Hz tone, with no underrun or device-open error.

### Runtime audio

1. Start the app only after the I2C devices are healthy.
2. Trigger a simple internal synth note from code or a known grid action.
3. Confirm output through the selected route. When Jack is selected, use the
   DAC path; an implicit HDMI or headphone route does not count.

## 7. Integrated runtime smoke test

After the individual hardware tests:

1. Start `octessera.service` manually and watch the logs:

   ```bash
   journalctl -u octessera.service -f
   ```

2. Confirm there is no `critical hardware init failed` message.
3. Press grid tiles and NeoKeys, turn and click the encoders, and confirm audio
   still works.
4. Stop the service and verify the I2C bus is released:

   ```bash
   sudo systemctl stop octessera.service
   pinctrl get 2
   pinctrl get 3
   sudo i2cdetect -y -r 1 0x2e 0x3f
   ```

Expected: the service stays active with no restart loop, the I2C devices stay
detectable after the stop, and input/output behavior matches the hardware
semantics.

## On-Device Hardware Test

On both boards and in the simulator, `System > Maintenance > Hardware Test` runs
a guided check on the instrument itself: grid LED colors and corner
orientation, every tile, the four keys, all encoder turns and Aux clicks, and
an A440 tone on the first internal synth slot. *Main* moves on, and the last
screen summarizes what was seen. The steps are specified in
[menu-and-controls-spec.md](../../docs/menu-and-controls-spec.md).

## No-Touch Noise Test Command

The menu Hardware Test has no idle-noise check, so the Raspberry has a separate
command for it. It watches the grid, keys and encoders while nobody touches
them and reports any input that shows up anyway. (The passive board check is a
different tool; it runs from the workstation, see
[the deployment workflow](../../docs/workflows/deployment.md#how-a-development-deploy-works-both-boards).)

The noise test exists only in the profiling build; the installed binary refuses
it. Build one on the workstation with
`./tools/pi/build-rpi-opi-cross.ps1 -Profiling`, copy
`target/pi-cross-diagnostics/profiling/octessera-pi` to the board (here as
`/tmp/octessera-pi`), then on the board:

```bash
sudo systemctl disable octessera.service
sudo systemctl stop octessera.service
/tmp/octessera-pi --hardware-noise-test
```

For an unattended launch, set `OCTESSERA_PI_HARDWARE_NOISE_TEST=1`. The command
prints a final `SUMMARY`. To isolate one hardware family while another is
disconnected or suspect:

```bash
/tmp/octessera-pi --hardware-noise-test --skip-trellis
/tmp/octessera-pi --hardware-noise-test --skip-neokey
/tmp/octessera-pi --hardware-noise-test --skip-encoders
```
