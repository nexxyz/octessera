# Pi and board deployment

How to run a development build on a Raspberry or Orange board, return it to
the installed release, and roll out a new factory default patch.

## Rules for state-changing board actions

- Every state-changing action needs a fresh go-ahead from whoever owns the
  board, immediately before it: package or boot changes, service changes,
  reboots, deployments, GPIO/I2C/SPI activity, audio playback, and USB gadget
  bind/unbind. SSH reachability, an earlier approval, or a read-only probe does
  not cover the next action.
- Raspberry helpers never deploy to Orange, and the Orange wrappers never touch
  a Raspberry.
- A development deploy adds only the dev binary and its `ExecStart` drop-in.
  It never touches `current`, releases, updater state, boot files, the image,
  or the stores.

## One-time setup after flashing

A freshly flashed board gives its login account no passwordless sudo; the
image removes the vendor grant on purpose. Pi provisioning, the dev deploy and
`-Restore`, the timing smoke and the Aux study need it. On a dev board, after
flashing and the setup portal, run this once in a real terminal (sudo asks for
the device password once):

```powershell
./tools/board-dev/enable-dev-sudo.ps1 -Board rpi -Target $PiTarget
./tools/board-dev/enable-dev-sudo.ps1 -Board opi -Target $OrangeTarget
```

It writes `/etc/sudoers.d/octessera-dev` and does nothing if passwordless sudo
already works. The board check itself needs no sudo.

## Raspberry development deployment

Provision a new development Raspberry Pi, or refresh its tracked OS and boot
configuration, with `provision-pi.ps1`. It is safe to repeat. See
[Pi provisioning](../../tools/pi/provision/README.md) for `-UpdateInitramfs`.

```powershell
$PiTarget = "pi@<PI_HOST>"
./tools/pi/provision-pi.ps1 -Target $PiTarget -BoardProfile raspberry-pi-zero-2w
```

Then cross-build on the PC and deploy:

```powershell
$PiTarget = "pi@<PI_HOST>"
./tools/pi/build-rpi-opi-cross.ps1
./tools/pi/deploy-rpi-fast.ps1 -Target $PiTarget -LocalBinary target/pi-cross/octessera-pi -NoTail
# When finished, return to the installed release:
./tools/pi/deploy-rpi-fast.ps1 -Target $PiTarget -Restore
```

- The deploy uploads the binary, runs it as a development build (see
  [below](#how-a-development-deploy-works-both-boards)), and tails the logs
  unless you pass `-NoTail`. Redeploying replaces the running development
  build.
- It never changes OS or boot configuration and never rebuilds the initramfs.
  Provision first when the OS, boot configuration, splash binary, or splash
  assets changed.
- Both cross-builders default to the `release` profile, the one releases use,
  so timing on the board matches a release. `-Profile pi-dev` compiles faster
  but runs noticeably slower on the Raspberry; use it only for quick checks.
- The cross-builder accepts exactly `raspberry-pi-zero-2w` (default) and
  `orange-pi-zero-2w`. On Windows it uses WSL2 Docker when available; native
  cross-builds need an ARM Linux sysroot and cross `pkg-config` for ALSA.
- For a source sync instead of a binary, `deploy-rpi-fast.ps1 -SyncOnly`
  copies the tree to `/home/pi/octessera-dev` and keeps the remote Cargo cache.
  Adding `-CleanRemote` throws that cache away, which you will regret on a Pi
  Zero.

Building on the Pi itself also works, slowly:

```bash
cargo build -p octessera-pi --features hardware-raspberry-pi-zero-2w
# Low-memory variant:
CARGO_BUILD_JOBS=1 cargo build --profile pi-dev -p octessera-pi --features hardware-raspberry-pi-zero-2w
```

## Orange development deployment

This keeps a development build running on an Orange board after the terminal
closes. It is not a release update.

```powershell
$OrangeTarget = "octessera@<ORANGE_HOST>"
./tools/orange-pi/build-opi-cross.ps1 -Binary octessera-pi -Profile release
./tools/orange-pi/deploy-opi-fast.ps1 -Target $OrangeTarget -LocalBinary target/orange-pi-cross/octessera-pi
# When finished, return to the installed release:
./tools/orange-pi/deploy-opi-fast.ps1 -Target $OrangeTarget -Restore
```

Redeploying replaces the running development build.

## How a development deploy works (both boards)

Both deploy tools share `tools/board-dev/dev-runtime.sh`. It:

1. checks the board model and that `octessera.service` expects this board's
   profile;
2. installs the uploaded binary as `/opt/octessera/dev/octessera-pi` after
   comparing its SHA-256 with the local file;
3. points the service at it with one drop-in,
   `/etc/systemd/system/octessera.service.d/90-octessera-dev.conf`, which only
   replaces `ExecStart`;
4. restarts the service and waits for the new process to stay up.

The deploy then pipes `tools/board-dev/board-check.sh` over SSH; nothing is
installed. It prints one `PASS`/`FAIL` line each for platform, board identity,
service, readiness marker, store paths, setup status, OLED handoff, audio
route, USB gadget state, and the CPU fence (`dbus.service`, `user.slice` and
`init.scope` must report `EffectiveCPUs` 0). If any check fails, the deploy
fails with "Board check failed; run -Restore". `tools/pi/board-timing-smoke.sh`
runs the same check before it starts measuring.

`-Restore` removes the drop-in, restarts the installed release, and deletes
`/opt/octessera/dev`. If the development build does not come up, read the
journal and run `-Restore`.

A running process and a quiet journal do not prove glitch-free audio. Listen
and exercise the controls before calling a build good.

## Hardware runtime debug loop

Use the real hardware for Pi-only behavior, input latency, OLED rendering,
LEDs, encoders, menu timing, sample playback, and audio stutter. Automated
checks cannot tell you whether an encoder feels laggy or the OLED is readable
from arm's length.

1. Provision first for a new Pi, an OS/configuration change, or a boot-splash
   change, then cross-build and deploy as above.
2. Pull service logs and profile summaries when the behavior is unclear;
   switch `OCTESSERA_PI_UI_PROFILE=1` off again after profiling (see
   [Pi UI and audio profiling](pi-development-and-profiling.md#pi-ui-and-audio-profiling)).
3. Fix the source path. Do not add fallbacks for broken Octessera wiring.
4. Prefer keyed fast paths over broad `apply_menu_state()` and keep autosave
   serialization off rapid input paths.

## Related procedures

- Orange input routing on a running board:
  [Orange Pi UART0 input routing](../../hardware/docs/orange-pi-input-routing.md).
- A new shipped default patch goes onto both boards and the desktop store
  together: [Factory default rollout](../development-workflows.md#factory-default-rollout).
- Image builds and their checks: [Image construction](image-construction.md).
