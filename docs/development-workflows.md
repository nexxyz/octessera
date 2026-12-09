# Development workflows

This page indexes the contributor commands and workflow references. If you are
here to play the thing rather than change it, the
[user guide](../userdocs/README.md) is the better door.

## Workflow map

Use the focused page for the responsibility you are changing:

- [Desktop development](workflows/desktop-development.md): simulator,
  hardware-free matrix, Tauri builds, and the heavy UI scenario.
- [Pi development and profiling](workflows/pi-development-and-profiling.md):
  host builds, Orange cross-build tools, the shared-path timing smoke, Pi
  profiling, and audio probes.
- [Image construction](workflows/image-construction.md):
  pi-gen/Armbian construction, boot layers, and validators.
- [Release assembly](workflows/release-assembly.md): artifact formats, staging,
  update boundaries, and attribution companions.
- [Pi and board deployment](workflows/deployment.md): state-changing board
  actions, Raspberry and Orange development deployment, Orange input routing,
  and runtime debug loops.

The [Orange production reference](../hardware/docs/orange-pi-production-reference.md)
owns detailed production image, service, storage, audio, USB, and updater
contracts. The technical workbench/hardware-gate procedure remains in
[`orange-pi-armbian-bringup.md`](../hardware/docs/orange-pi-armbian-bringup.md).

## Prerequisites

- Rust through [rustup](https://rustup.rs/); `rust-toolchain.toml` pins the toolchain, components, and the
  `aarch64-unknown-linux-gnu` target, so rustup installs them on first use.
- Node 20 (what CI uses) with corepack; `corepack pnpm install` fetches the pnpm version pinned in
  `package.json`.
- On Linux, `pkg-config` and `libasound2-dev` for the ALSA audio crates (`sudo apt-get install -y pkg-config libasound2-dev`, as CI does).
- WSL2 with Docker for the Pi cross-builds and the pre-push hook's Linux Pi host tests; the hook step
  skips with a warning when they are missing.
- PowerShell for the board tools under `tools/pi/`, `tools/orange-pi/`, and `tools/board-dev/`.

## Install and documentation checks

```bash
corepack pnpm install
```

Use pnpm workspaces; npm and yarn will only confuse the lockfile.

The repository integrity gate checks generated assets (configs, capabilities,
palette, logos), legal inventories, internal Markdown links and anchors,
the code-quality thresholds, and `bash -n` over the board image shell scripts
(so a typo in `customize-image.sh` fails here, not three hours into an image
build). Run it after documentation or generator changes:

```bash
bash tools/quality/repository-integrity.sh
git diff --check
```

Skip a class with `--skip-stale-assets`, `--skip-legal`, `--skip-links`,
`--skip-quality`, or `--skip-shell-syntax`. The link check on its own is
`python tools/docs/check_links.py`.

Menu/help changes also use the focused runtime test:

```bash
cargo test -p playback-runtime
```

## Shared source of truth

- [`board-profiles.md`](board-profiles.md) owns the canonical Raspberry and
  Orange IDs, feature owners, and image boundary.
- `resources/platform-capabilities.json` owns dimensions and limits.
- `resources/display-palette.json` owns the shared display/UI palette.
- `config/defaults/` owns shipped default configuration sources.
- [`runtime-boundaries.md`](runtime-boundaries.md) owns native/runtime/adapter
  responsibility boundaries.
- [`menu-and-controls-spec.md`](menu-and-controls-spec.md) owns parity-sensitive
  controls and menu behavior, including which settings belong to the System
  file and which to the musical patch.
- Contributor-only branding guidance lives in
  [`hardware/docs/branding-assets.md`](../hardware/docs/branding-assets.md).

After editing capabilities or palette sources, run the matching generator and
freshness check:

```bash
corepack pnpm run capabilities:generate
corepack pnpm run capabilities:check
corepack pnpm run palette:generate
corepack pnpm run palette:check
```

Rust capability constants are generated at build time. Generated CSS and Rust
palette outputs are checked in. The shipped default config has no
generated copy: `playback-runtime` embeds `config/defaults/base.json` and applies
the `desktop.json` or `pi.json` overlay itself. Those overlays stay limited to
device-local brightness values, which its tests enforce.

After editing `userdocs/print/quick-reference.html` or the palette, re-render
the printable PDF with headless Chrome:
`./tools/docs/render_userdocs_pdf.ps1` (pass `-Chrome <path>` if Chrome is not
in its default location).

## Focused package and crate checks

Use package- and crate-scoped checks while iterating:

```bash
corepack pnpm --filter @octessera/desktop typecheck
corepack pnpm --filter @octessera/desktop lint
corepack pnpm --filter @octessera/desktop format:check
corepack pnpm --filter @octessera/desktop test
cargo fmt --all --check
cargo test -p platform-core -p playback-runtime -p realtime-engine -p octessera-desktop
cargo clippy -p platform-core -p playback-runtime -p realtime-engine -p octessera-desktop --all-targets -- -D warnings
cargo test -p realtime-engine -p rodio-engine-source --features rodio-engine-source/routing-tree-executor
```

The last command covers the routing-tree executor that production Pi builds
use. Default-feature tests do not compile it, which is easy to forget and
annoying to rediscover.

These checks keep native runtime behavior in `platform-core` and
`playback-runtime`, internal Synth, FM, Plucked, Drum, and Sampler paths in
`realtime-engine`, and MIDI instruments on external MIDI paths. Desktop
TypeScript remains a UI and bridge layer.

## End-to-end scenarios

```bash
corepack pnpm run e2e
```

These play scripted device sessions through the real desktop runtime, host
adapter, sample preparation and engine, without a window or a sound card. The
`headless` feature of `octessera-desktop` pulls audio from the engine itself
and advances the runtime clock by exactly the audio it rendered, so a 40 s
scenario checks in a few seconds and its timing is sample-exact.

- Scenarios are written with `playback_runtime::scenario::ScenarioBuilder`
  (feature `test-support`): menu paths become the encoder turns and presses a
  player would make, with checkpoints on the OLED title, then timed inputs cued
  on transport pulses.
- The feature scenarios start from a fixed scenario patch
  (`tests/e2e/fixtures/scenario_patch.json`, the straight 120 BPM factory patch
  from before 0.9), so a new shipped patch does not move their ground;
  `default_patch.rs` plays the shipped default as a new install boots it.
- The tests live in `apps/desktop/src-tauri/tests/e2e/`. A failing scenario
  keeps its audio as a WAV under the system temp folder
  (`octessera-e2e/`) so you can listen to it.

The pre-push hook and the CI desktop job run them; run them yourself after
changes to playback, menus, Link mapping, MIDI, instruments or FX.

## Saved-key changes

The save loaders reject any key or value the current model does not know, and
any required key a store lacks. A new saved key therefore gets an entry with its
default in `native_runner/added_config_keys.rs`, and loading fills it in for every
System or Patch saved before it existed (boot composes the saved documents, and
preset load, backup restore and export all prepare a patch through
`prepare_patch_payload`; both apply the two lists). A key that only needs to
go gets an entry in `native_runner/retired_config_keys.rs`. Both lists start
empty at 0.8.15, and an entry stays for as long as any released store may
carry the old shape. `crates/playback-runtime/tests/fixtures/saved_stores/` keeps
a store from each released version from 0.8.15 on (add `system.json` and
`default.patch.json` for every new release, split from that release's shipped
defaults with its own `split_default_config`), and `cargo test -p
playback-runtime --test saved_store_fixtures` loads them all, along with the
shipped defaults and the e2e scenario patch. The `v0.8.15`, `v0.9.0`, `v0.9.1` and
`v0.9.2` stores are split from each release's Pi defaults.
`crates/playback-runtime/tests/fixtures/user_data/v0.9.1/octessera-user-data.oct`
is a Backup / Restore export written by the 0.9.1 code (one preset, one tiny
sample, Brightness 8; exported from a `git archive` of the v0.9.1 tag), which
`cargo test -p octessera-pi --bin octessera-pi released_backup` restores with
the current code. Likewise `tools/device-update/fixtures/0.9.1/octessera-update`
is the released 0.9.1 updater, which `test_octessera_update.py` runs against
device ZIPs the current packager builds from this tree, so a packager change is
checked against the released updater.

0.9.0 has two upgrade steps that rewrite a patch saved before it on every load,
ahead of the added keys: `native_runner/link_timing_upgrade.rs` makes the Link
On row's Delay and Retrig Delay Stamp 1, and
`native_runner/menu_key_upgrade.rs` moves the renamed and moved menu rows. It
moves each axis's Pitch Steps into Note Mapping (`link.x.pitch.*` becomes
`link.pitch.xSteps` and `xRestartEachSection`, an axis whose `enabled` was off
becomes Steps 0), renames a behavior's `seed` to `pattern` (config, saved state
and history), MIDI Drum `durationMs` to `gateMs` and instrument and bus
`panPos` to `pan`, points every saved target (Aux turns, Fader tiles and
sliders, LFOs, MIDI CC In, XY, Link slots) at the moved keys, clears a target
on the retired Pitch Steps `Enabled`, and gives labeled targets on renamed rows
their new label (only where the saved label is still the old one). Both act only on old shapes, so a second pass changes
nothing; where a document already holds the new key, its value wins. The
`v0.8.15` fixture also keeps four named presets the boards saved under 0.8.15
(`patches/MT_Pitch.json`, `MT_Pattern.json`, `MT_Pan.json`,
`MT_Insert_Drum.json`), which the fixture test loads too.

Removing a key a save still needs, renaming, or re-ranging a saved key can still
stop a board from booting its own store. A shape that a released store carries
gets an upgrade step like the two above, so the release fixtures keep loading.
A shape that only unreleased builds ever saved gets no upgrade step: instead of
teaching the loader that shape, normalize the existing stores (both boards and
this host's desktop store) to the new schema.
Copy the board stores to `target/board-stores/` (they hold your music, so keep
them out of the tree):

```powershell
$PiTarget = "pi@<PI_HOST>"; $OrangeTarget = "octessera@<ORANGE_HOST>"
New-Item -ItemType Directory -Force target/board-stores | Out-Null
./tools/board-dev/with-board-ssh.ps1 ssh -Board rpi -Target $PiTarget "tar czf /tmp/stores.tgz --exclude='*.wav' -C /home/pi/presets ."
./tools/board-dev/with-board-ssh.ps1 scp -Board rpi -Target $PiTarget "${PiTarget}:/tmp/stores.tgz" target/board-stores/rpi.tgz
./tools/board-dev/with-board-ssh.ps1 ssh -Board opi -Target $OrangeTarget "sudo -n tar czf /tmp/stores.tgz -C /var/lib/octessera/presets . && sudo -n chown octessera /tmp/stores.tgz"
./tools/board-dev/with-board-ssh.ps1 scp -Board opi -Target $OrangeTarget "${OrangeTarget}:/tmp/stores.tgz" target/board-stores/opi.tgz
```

Unpack each archive into `target/board-stores/rpi/` and `target/board-stores/opi/`,
then compose every patch and rotated `backups/bak-*.json` against its board's
`system.json`. The test skips the folders under `backups/` (`pre-restore-<session>/`),
which keep raw copies of patches a restore could not archive:

```bash
OCTESSERA_STORE_COPY="$PWD/target/board-stores" cargo test -p playback-runtime --test board_store_compose -- --ignored --nocapture
```

The desktop store lives in `%APPDATA%/xyz.nex.octessera/` (or
`OCTESSERA_DESKTOP_STORE_DIR`); copy its `system.json`, `default.patch.json`,
and `presets/` into a third folder next to the boards to compose it too. With
`OCTESSERA_DESKTOP_STORE_DIR` set, user samples live in its `samples/` folder
too. A running simulator holds an exclusive lock on the store's
`octessera.lock`; a second instance on the same store reads the first one's
`octessera.handoff.json` (loopback port plus a random token), asks it to
unminimize and focus its window, and exits quietly. If that hand-off fails (no
file, stale port, a hung first instance) it shows the "already running" startup
error instead. Either way it exits before it reads the store or repairs a
take. Both files stay in the store after the app closes; the next start
overwrites the hand-off file. The lock covers that one store
only: a dev instance with a different `OCTESSERA_DESKTOP_STORE_DIR` runs next to
the installed app unguarded.

For every document that fails, rewrite only the offending keys or values to the
current schema with a throwaway script under `target/`, keep a backup of the
originals, and compose again until all pass. Then write the stores back: stop the
service (or close the desktop app), keep a copy of the old store on the board,
replace the files, and start it again. Leave patches, layers, samples, and
bindings alone.

## Factory default rollout

When the shipped default patch changes, install it on all three stores at once (both
boards and this host's desktop store, which only stands in for the boards). Never
install a default patch on a single device:

```powershell
$PiTarget = "pi@<PI_HOST>"; $OrangeTarget = "octessera@<ORANGE_HOST>"
./tools/board-dev/install-factory-default.ps1 -RaspberryTarget $PiTarget -OrangeTarget $OrangeTarget
```

Close the desktop app first. The script splits the Pi default config (both boards) and
the desktop default config (desktop) with `split_default_config pi|desktop`,
fetches each store with its service stopped, and composes every patch and backup (but not the
`backups/pre-restore-*` raw copies) with the new `default.patch.json` through `board_store_compose`. If any of the three fails, nothing
changes. Otherwise it keeps backups (`<store>.pre-factory-default-<stamp>` on each board
and next to the desktop store, plus the fetched copies under `target/factory-default/`),
installs `default.patch.json` with each file's owner and mode, checks that all three
installed files hash the same as the split before restarting the boards, and prints that
hash. Each device keeps its own `system.json`; `-IncludeSystem` installs the factory one
too. `-WhatIf` stops after the compose.

## Pre-push hook

`.githooks/pre-push` delegates to `tools/quality/pre-push.sh`; the check list
lives in `tools/quality/pre-push-checks.sh`. The full profile runs lint,
typecheck, format checks, the JS tests under coverage, `cargo fmt`, the
repository integrity fixtures and gate (generated-output
freshness, legal inventories, links, and the quality audit with its file-length limit), the `tools/legal`
packaging tests, the remaining workspace and routing-tree-executor Rust tests,
the [factory patch UI scenario](factory-patch-ui-scenario.md), Rust coverage
(which runs the `platform-core`, `playback-runtime`, and `realtime-engine`
tests), the Tauri build smoke, desktop tests, the desktop end-to-end
scenarios, the Pi crate's tests in both the production and the `profiling`
shape, both Clippy passes, and the Linux-only Pi tests (the plain host build,
as CI's workspace tests run it, and both boards' `hardware-*` features with
their production cognitive Clippy, as CI's Pi Zero host tests job runs them) in a `rust:1.99.0-bookworm` container through WSL Docker,
with cargo target and registry cached in named volumes. If WSL or Docker is
unavailable the step warns and is skipped; CI still runs it. It takes a
while. Give `git push` a long timeout rather than skipping the hook.

If git does not already run hooks from `.githooks/`, point it there:

```bash
git config core.hooksPath .githooks
```

The hook refuses to run on a dirty working tree. Set
`OCTESSERA_PRE_PUSH_COMMITTED_TREE=1` for the push to validate the committed
`HEAD` in a temporary worktree instead. Run `tools/quality/pre-push.sh --fast`
by hand when you only want lint, typecheck, and formatting.
