# Release assembly

How a release is built, checked, and published, and what its assets and device
updates contain.

Published versions, tags, and assets are immutable. New bytes require a new
exact semantic version; never move a tag or replace bytes for an existing
version.

## Build the release

The entrypoint is `.github/workflows/release-artifacts.yml`. Create a draft
GitHub release for an exact `vX.Y.Z` tag first, with no assets attached, then
dispatch the workflow with that tag:

```bash
gh workflow run release-artifacts.yml -f tag=v<x.y.z>
```

It checks that the tag commit and every application version agree, builds the
desktop artifacts, and calls `release-board-artifacts.yml` with the `tag`,
`version`, and `source_sha` for both board runtimes, images, and device ZIPs.
It then assembles and verifies the custom files listed below, uploads them, and
leaves the release as a draft. Checking the downloaded bytes, the
exact-artifact hardware test from the
[manual hardware test suite](../../hardware/docs/manual-hardware-test-suite.md),
and pressing Publish are still yours to do.

## Upgrade checks after publishing

Right after Publish, update both boards over the air from three starting
versions:

- the last release of the previous minor line (for 0.10.x: 0.9.8),
- the first release of the current minor line (0.10.0),
- the release just before the new one.

These also bound which saved stores still load: a version that leaves the
checks takes its conversions and fixtures along (see
[Saved-key changes](../development-workflows.md#saved-key-changes)).

Keep each check short: **Check** offers the new version, **Apply** installs it,
it starts without a store error or a lenient-load popup, Sys. Info shows the
new version, the default patch plays, the presets load, and the journal is
clean. To put a board on an older version without reflashing, stage that
release's device ZIP under `/opt/octessera/releases/<version>`. When the older
version uses an older store shape (0.9.8 against 0.10.x), stop
`octessera.service`, put a store in that version's shape in place, and only
then run `octessera-update switch <version>`: switched first, the older version
can't load the newer store, never reports ready and is switched back after 60
seconds. Versions that share a store shape can switch and swap the store in
either order. A failed path ships its fix as the next version.

## Custom release assets

The current contract contains exactly thirteen custom root files:

- `octessera-<version>-windows-installer.exe`
- `octessera-<version>-windows-portable.zip` with the legal notice bundle
- `octessera-<version>-ubuntu-amd64.deb`
- `octessera-<version>-ubuntu-x86_64.AppImage`
- `octessera-<version>-raspberry-pi-zero-2w.img.zip` with the Imager manifest
- `octessera-<version>-raspberry-pi-zero-2w.rpi-imager-manifest`
- `octessera-<version>-raspberry-pi-zero-2w-device-aarch64.zip`
- `SHA256SUMS-raspberry-pi-zero-2w-device.txt`
- `octessera-<version>-orange-pi-zero-2w.img.xz`
- `octessera-<version>-orange-pi-zero-2w-device-aarch64.zip`
- `SHA256SUMS-orange-pi-zero-2w-device.txt`
- `octessera-<version>-notices.zip`, the third-party license notices
- `SHA256SUMS.txt`, lowercase and sorted

Each board's device ZIP is that board's runtime bundle (`octessera-pi`,
`octessera-runtime.json`, `SHA256SUMS`) plus `LICENSE`, `NOTICE` and
`root-retired` (a copy of `tools/device-update/root-retired`), built by
`tools/device-update/package_device_bundle.py`. The on-device updater downloads
it and checks it against the matching `SHA256SUMS-<profile>-device.txt`.

The ZIP also carries the board's Octessera-owned root files under `root/`:
every file in its image tree (`tools/pi-image/stage4-octessera/files/root/` or
`userpatches/overlay/`) whose path contains `octessera`, plus the files the
image build stages into that tree (`STAGED_FILES`: the updater itself, the
SD-card tool, the `userpatches/overlay` files the Raspberry install manifest
names, and the Orange welcome and `device_config.py`).
`IMAGE_ONLY` in the packager leaves out what only an image may change:
`etc/octessera/`, `etc/sudoers.d/`,
`etc/initramfs-tools/`, `usr/local/share/octessera/`, and the Orange image
build helpers. Files under `usr/local/sbin/`, `usr/local/bin/` and
`usr/lib/systemd/system-shutdown/` are `0755` (except `*.py`), the rest
`0644`, as the images install them.

`root-retired` lists root files and symlinks (not directories) that an earlier
image or release put on a board and no release ships any more. When a change
drops a file from either image tree or from `STAGED_FILES`, add its path to
`tools/device-update/root-retired`, and for a unit also the links its
`[Install]` section made (for example
`etc/systemd/system/sleep.target.requires/<unit>`). Keep a path listed while a
board flashed with it may still update. The packager refuses a listed path that
is back in an image tree or is not a plain relative path; the updater skips
such a path, and any listed path that is not a file or a link.

The ZIP is checked by the updater already on the board, and an updater older
than `root-retired` rejects the ZIP as having unexpected contents, so such a
board cannot Apply any newer release. Reflash it, or install this tree's
`tools/device-update/octessera-update` as `/usr/local/sbin/octessera-update`
(mode `0755`, through `tools/board-dev/with-board-ssh.ps1`), restore the
release service if a development build runs, and Apply again.

GitHub's automatic source archives are not custom assets and are not in
`SHA256SUMS.txt`.

## Image staging

Before a local Raspberry constructor run, use the canonical checkout and stage
notices into the disposable stage4 tree:

```bash
export OCTESSERA_REPOSITORY_ROOT="$PWD"
sudo python3 tools/legal/stage_notices.py \
  --repository-root "$OCTESSERA_REPOSITORY_ROOT" \
  --destination-root tools/pi-image/stage4-octessera/files/root
```

The generated `usr/share/doc/octessera/` tree is disposable. Orange staging
follows the same manifest-driven `OCTESSERA_REPOSITORY_ROOT` pattern.

Release images must contain no Wi-Fi credentials, SSH keys, GitHub tokens, host
logs, or local user secrets. SSH is disabled by default. An unconfigured
Raspberry image retains its unmasked vendor SSH units for explicit Raspberry Pi
Imager customization. Imager may configure SSH, hostname, and Wi-Fi, but the
username must remain `pi`.

## Device updates

Both boards update with `/usr/local/sbin/octessera-update`. It picks the newest
published release that has this board's device ZIP, verifies the checksum,
unpacks it to `/opt/octessera/releases/<version>`, and starts
`octessera-update-switch@<version>.service`. The switch moves `current` (and
`previous`), installs the release's `root/` files (the ones they replace go to
`releases/<old>/root-replaced/`, new paths to `releases/<old>/root-added`),
moves each existing path `root-retired` lists into `root-replaced/` as well
and deletes it, runs `systemctl daemon-reload`, restarts `octessera.service`,
and swaps everything back if the runtime is not active with its readiness
marker within 60 seconds. Rollback to the previous release puts its saved files
back the same way. Newly added units are installed but not enabled. Changed
timer, path, udev and tmpfiles files take effect at the next reboot, and a
removed unit that is running keeps running until then. A power cut during the
switch can leave the new release running with the old root files; Rollback
puts the board back, and the next Apply installs the new release's files.
Sudoers, initramfs, Armbian, kernel, device-tree, and image changes still need
a reflash. How the updater handles the store across a switch is in
[Device updates](../runtime-boundaries.md#device-updates).

## Source duties

Image release materials must account for source duties covering pinned upstream
inputs and Octessera source, patches, configuration, and build scripts. Keep
[`NOTICE`](../../NOTICE),
[`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md),
[`hardware/ATTRIBUTIONS.md`](../../hardware/ATTRIBUTIONS.md), and
[`samples/upstream/LICENSE`](../../samples/upstream/LICENSE) with the release materials.
