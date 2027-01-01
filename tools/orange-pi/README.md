# Orange Pi tools

Workstation tools for the Orange Pi Zero 2W: SSH access, the SSH/SCP
wrapper, cross-builds, development deployment, performance studies, and the
USB gadget composer. Every example takes the board target explicitly; nothing
here guesses which board you meant.

## SSH access

Flash the [production image](../../userdocs/hardware/flash-and-first-boot.md),
then set up SSH in its setup portal. The tools here log in as `octessera` with
one dedicated key. Create it on Windows if you do not have it yet, with the
passphrase you keep in `OCTESSERA_PI_PASSPHRASE`:

```powershell
ssh-keygen -t ed25519 -f "$env:USERPROFILE\.ssh\octessera_orange_pi_ed25519"
```

In the portal, choose **SSH key** under **Advanced** and paste the contents of
the `.pub` file.

Connect once by hand to record the host key in `known_hosts`. Compare the
fingerprint SSH shows with the one the board's local console prints for
`sudo ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub -E sha256`. A reflashed
board has a new host key, so remove the old entry first with
`ssh-keygen -R <ORANGE_HOST>`. For the local console, set
`System > Display > HDMI Video > Mode` to `Terminal`, plug a keyboard into the
USB-C host port, and log in on the HDMI screen as `octessera` with the device
password.

```powershell
ssh -i "$env:USERPROFILE\.ssh\octessera_orange_pi_ed25519" -o IdentitiesOnly=yes octessera@<ORANGE_HOST> "id -un; hostname"
```

Deploys and timing smokes also need passwordless sudo, which production images
leave off. Run this once in your own terminal and enter the device password you
set in the portal:

```powershell
./tools/board-dev/enable-dev-sudo.ps1 -Board opi -Target "octessera@<ORANGE_HOST>"
```

## Target and transport

Set the target for the board you are operating. Use
`tools/board-dev/with-board-ssh.ps1 -Board opi` for SSH and SCP; it supplies
the dedicated Orange key, `known_hosts`, strict host-key checking, and the
passphrase from `OCTESSERA_PI_PASSPHRASE`.

```powershell
$OrangeTarget = "octessera@<ORANGE_HOST>"
./tools/board-dev/with-board-ssh.ps1 ssh -Board opi -Target $OrangeTarget "id -un; hostname"
```

The [deployment workflow](../../docs/workflows/deployment.md) covers Raspberry
deployment and Orange development deployment.

## Cross-build and stage

The WSL Docker builder writes the AArch64 `octessera-pi` under `target/orange-pi-cross/`:

```powershell
./tools/orange-pi/build-opi-cross.ps1 -Binary octessera-pi -Profile release
./tools/orange-pi/test-build-opi-cross.ps1
```

Use `-DryRun` to print the Docker command. The default profile is `release`,
the one releases use; `-Profile pi-dev` compiles faster for build-only
checks. The binary's identity on the board is its `sha256sum`. The production image and runtime bundle use the
contracts in the [Orange production reference](../../hardware/docs/orange-pi-production-reference.md).

### Persistent Orange development runtime (explicit opt-in)

This is **not** the release updater. Deploy an Orange `octessera-pi` build
and return to the installed release with:

```powershell
$OrangeTarget = "octessera@<ORANGE_HOST>"
./tools/orange-pi/deploy-opi-fast.ps1 -Target $OrangeTarget -LocalBinary target/orange-pi-cross/octessera-pi
# Later, to return to the installed release:
./tools/orange-pi/deploy-opi-fast.ps1 -Target $OrangeTarget -Restore
./tools/orange-pi/test-deploy-opi-fast.ps1
```

Redeploying replaces the running development build. The `octessera` account
needs passwordless sudo (see [SSH access](#ssh-access)). What
the deploy changes on the board is described in the
[deployment workflow](../../docs/workflows/deployment.md#how-a-development-deploy-works-both-boards).
An active service is not proof of clean audio, so keep listening and control
checks in the loop.

## Performance tools

The shared-path timing smoke, the Aux/autosave study and the load ramp all run
through `tools/pi/board-timing-smoke.sh opi`, described in
[`pi-development-and-profiling.md`](../../docs/workflows/pi-development-and-profiling.md#shared-path-timing-smoke).
For the DSP profile, build the profiling binary with
`./tools/orange-pi/build-opi-cross.ps1 -Binary octessera-pi -Profile release -Profiling`
and run it by hand with `--profile-dsp` while the service is stopped.

## Orange Pi USB gadget composer

`userpatches/overlay/usr/local/sbin/octessera-orange-usb-gadget` is the Armbian
ConfigFS composer, installed on the board as
`/usr/local/sbin/octessera-orange-usb-gadget`. It reads
`/var/lib/octessera/presets/system.json`; `audioOutputs.usb` selects UAC2 and
`usb.midiOutEnabled` selects MIDI. The fixed UDC is `musb-hdrc.4.auto`.

```sh
sudo octessera-orange-usb-gadget setup \
  --config /var/lib/octessera/presets/system.json
sudo octessera-orange-usb-gadget teardown
bash ./tools/orange-pi/test-orange-pi-usb-gadget.sh
```

The mode follows those two settings: no gadget, `midi`, `uac2`, or
`combined`. Shipped defaults have both off, so a fresh image starts with no
gadget until you switch USB Audio on or set `MIDI To` to Computer. Setup and teardown share
`/run/lock/octessera-orange-usb-gadget.lock`. `--lock-file`, `--configfs-root`,
and `--udc-root` are available for isolated fake-ConfigFS tests.

In every mode the product, configuration, UAC2 function, MIDI interface
descriptor, and Windows `DEVPKEY_Device_BusReportedDeviceDesc` are
`Octessera (Orange <suffix>)`, with the same `wlan0` MAC suffix as the
`Octessera Setup <suffix>` hotspot (fallback: the last four hex digits of
`/etc/machine-id`, then `0000`). MIDI and combined require a writable ConfigFS
`interface_string`; the composer writes and verifies it before binding the UDC.
The board-local f_midi `id` (ALSA card id) stays `Octessera MIDI`.
`OCTESSERA_USB_NET_ROOT` and `OCTESSERA_USB_MACHINE_ID` override the suffix
sources for fake-ConfigFS tests.
