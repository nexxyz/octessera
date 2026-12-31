# Development workflows

Contributor commands: install, checks, generators, end-to-end scenarios,
saved-key changes, the factory default rollout, and the pre-push hook. The
other workflow pages are listed in the
[technical guide](README.md#development-build-and-deployment). If you are here
to play the thing rather than change it, the
[user guide](../userdocs/README.md) is the better door.

## Prerequisites

- Rust through [rustup](https://rustup.rs/). `rust-toolchain.toml` pins the
  toolchain, components, and the `aarch64-unknown-linux-gnu` target; rustup
  installs them on first use.
- Node 20 (what CI uses) with corepack. `corepack pnpm install` fetches the
  pnpm version pinned in `package.json`.
- On Linux, `pkg-config` and `libasound2-dev` for the ALSA audio crates
  (`sudo apt-get install -y pkg-config libasound2-dev`, as CI does). Building
  the desktop app there also needs the Tauri packages the release workflow
  installs: `libwebkit2gtk-4.1-dev`, `librsvg2-dev`, `libsoup-3.0-dev`,
  `libssl-dev`, `libayatana-appindicator3-dev` and `libxdo-dev`.
- Python 3. The pre-push hook's repository integrity gate and several
  `package.json` scripts run Python tools.
- WSL2 with Docker for the Pi cross-builds and the pre-push hook's Linux Pi
  host tests. Without them the hook step warns and skips.
- Windows PowerShell 5.1 (built into Windows) for the board tools under
  `tools/pi/`, `tools/orange-pi/`, and `tools/board-dev/`. Our scripts and
  their tests target 5.1 only; PowerShell 7 is not needed.

## Install

```bash
corepack pnpm install
```

Use pnpm workspaces; npm and yarn only confuse the lockfile.

## Repository integrity gate

Run it after documentation or generator changes:

```bash
bash tools/quality/repository-integrity.sh
git diff --check
```

It checks generated assets (configs, capabilities, palette, logos), legal
inventories, internal Markdown links and anchors, the code-quality thresholds,
and `bash -n` over the board image shell scripts, so a typo in
`customize-image.sh` fails here and not three hours into an image build. Skip a
class with `--skip-stale-assets`, `--skip-legal`, `--skip-links`,
`--skip-quality`, or `--skip-shell-syntax`. The link check alone is
`python tools/docs/check_links.py`.

## Sources of truth and generators

- [`board-profiles.md`](board-profiles.md): the Raspberry and Orange IDs,
  feature owners, and image boundary.
- `resources/platform-capabilities.json`: dimensions and limits.
- `resources/display-palette.json`: the shared display/UI palette.
- `resources/aux-auto-map.json`: the Aux auto-map layouts of the behaviors and
  the FX slot types.
- `config/defaults/`: shipped default configuration.
- [`runtime-boundaries.md`](runtime-boundaries.md): native/runtime/adapter
  ownership.
- [`menu-and-controls-spec.md`](menu-and-controls-spec.md): parity-sensitive
  controls and menu behavior, including which settings belong to System and
  which to the patch.
- [`hardware/docs/branding-assets.md`](../hardware/docs/branding-assets.md):
  logo sources and generated logo assets.

After editing capabilities or the palette, run the matching generator and
check:

```bash
corepack pnpm run capabilities:generate
corepack pnpm run capabilities:check
corepack pnpm run palette:generate
corepack pnpm run palette:check
```

Rust capability constants are generated at build time. The generated CSS and
Rust palette outputs are checked in. The shipped default config has no
generated copy: `playback-runtime` embeds `config/defaults/base.json` and
applies the `desktop.json` or `pi.json` overlay itself. Its tests keep those
overlays limited to device-local brightness values.

After editing `userdocs/print/quick-reference.html` or the palette, re-render
the printable PDF with headless Chrome:
`./tools/docs/render_userdocs_pdf.ps1` (pass `-Chrome <path>` if Chrome is not
in its default location).

## Focused checks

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
use. Default-feature tests do not compile it, which is easy to forget. Menu and
help-text changes need `cargo test -p playback-runtime`.

## End-to-end scenarios

```bash
corepack pnpm run e2e
```

Run them after changes to playback, menus, Link mapping, MIDI, instruments or
FX; the pre-push hook and the CI desktop job run them too. They play scripted
device sessions through the real desktop runtime, host adapter, sample
preparation and engine, without a window or a sound card. The `headless`
feature of `octessera-desktop` pulls audio from the engine itself and advances
the runtime clock by exactly the audio it rendered, so a 40 s scenario runs in
a few seconds with sample-exact timing.

- Scenarios use `playback_runtime::scenario::ScenarioBuilder` (feature
  `test-support`): menu paths become the encoder turns and presses a player
  would make, with checkpoints on the OLED title, then timed inputs cued on
  transport pulses.
- The feature scenarios start from a fixed patch,
  `tests/e2e/fixtures/scenario_patch.json` (the straight 120 BPM factory patch
  from before 0.9, saved in the current shape), so a new shipped patch does not move their ground.
  `default_patch.rs` plays the shipped default as a new install boots it.
- The tests live in `apps/desktop/src-tauri/tests/e2e/`. A failing scenario
  keeps its audio as a WAV under the system temp folder (`octessera-e2e/`) so
  you can listen to it.

## Saved-key changes

The save loaders reject any key or value the current model does not know, and
any required key a store lacks.

- **New saved key:** add it with its default to
  `native_runner/added_config_keys.rs`. Loading then fills it in for every
  System or Patch saved before it existed. Boot composes the saved documents,
  and preset load, backup restore and export all prepare a patch through
  `prepare_patch_payload`; both apply the added and retired lists.
- **Key that only needs to go:** add it to
  `native_runner/retired_config_keys.rs`.
- Conversions and release fixtures reach back to the oldest version an upgrade
  check starts from (see
  [Upgrade checks after publishing](workflows/release-assembly.md#upgrade-checks-after-publishing)),
  today 0.9.8. A version that leaves the checks takes its entries, upgrade steps
  and fixtures along.
- A store saved by an older version is refused, not converted and not written
  over: the desktop app says its storage can't be opened, and a board shows the
  restore screen, which keeps the old files beside the factory ones it writes.
  0.9.8 converts in memory only, so a file last saved by 0.9.6 or older stays
  old on a 0.9.8 device and is refused after the update; start an upgrade check
  from a store the starting version wrote itself.
- **Removing a key a save still needs, renaming, or re-ranging:** this can stop
  a board from booting its own store. A shape a released store carries gets an
  upgrade step, like [the menu key step](#the-menu-key-step) below, so the
  release fixtures keep loading. A shape only unreleased builds ever saved gets no upgrade step:
  normalize the existing stores instead (see
  [Normalizing the stores](#normalizing-the-stores)).

### Typed slots

A slot that holds one type at a time keeps each type's settings in a block of
its own, named after the type: `instruments.N.fm`, `mixer.buses.N.slot1.delay`,
`mixer.master.slots.N.eq`, `playFx.selected.freeze` and a layer's
`build.life`. Bindings use the same path (`layers.N.build.life.density`), so no
key ever names two types' settings. A patch saves the active type's block in
full and every other block only where it differs from that type's code
defaults; loading fills the rest from the defaults
(`native_runner/typed_slot_documents.rs`; a behavior fills its own).

- A new setting in an FX slot's or the Play FX editor's type block needs no
  `added_config_keys.rs` entry: loading fills every block, the playing type's
  too, from that type's defaults, and a Play FX stamp loads a param it lacks at
  its default. An instrument's playing type block still needs an
  entry; its inactive blocks fill from the defaults.
- A new type needs a block name that no sibling member of the slot already
  uses (`type`, `behaviorId`, `savedState`, `stepRate`, `seeded`, `fxType`,
  `targetKey`); `typed_slot_memory.rs` checks it.

### Release fixtures

- `crates/playback-runtime/tests/fixtures/saved_stores/` keeps a store from
  each version since the oldest an upgrade check starts from. For every new release, add its
  `system.json` and `default.patch.json`, split from that release's Pi
  defaults with its own `split_default_config`.
  `cargo test -p playback-runtime --test saved_store_fixtures` loads them all,
  along with the shipped defaults and the e2e scenario patch. The `v0.9.8`
  fixture also keeps six named presets (`patches/MT_*.json`), saved by the
  0.9.8 code, which the test loads too; the patch-load scenarios load all but
  `MT_Moved`. `MT_Moved` and the `v0.10.0` fixture's `MT_Restart` are saved by
  driving the tagged code's menu and hold what later versions renamed or
  dropped. Every conversion needs a released store that fails without it, so
  save such a preset with the old code before you add one.
- `crates/playback-runtime/tests/fixtures/user_data/v0.9.8/octessera-user-data.oct`
  is a Backup / Restore export written by the 0.9.8 code (one preset, one tiny
  sample, Brightness 8; exported from a `git archive` of the v0.9.8 tag).
  `cargo test -p octessera-pi --bin octessera-pi released_backup` restores it
  with the current code.
- `tools/device-update/fixtures/0.9.1/octessera-update` is the released 0.9.1
  updater. `test_octessera_update.py` runs it against device ZIPs the current
  packager builds, so a packager change is checked against the released
  updater.

### The menu key step

`native_runner/menu_key_upgrade.rs` rewrites a patch saved by 0.9.8 to 0.10.0 on
every load, ahead of the added keys. The section restarts
(`link.pitch.xRestartEachSection`, `yRestartEachSection`) become
`link.scanMapping`, at the value of the saved Scan Axis' switch; a layer's
`reset_behavior` click becomes `restart_layer`; and the clicks that clear one
behavior's grid become `clearGrid`. It points every saved target (Aux turns,
Fader tiles and sliders, LFOs, MIDI CC In, XY, Link slots) at the moved keys and
clears a target on a menu row that went.

It acts only on old shapes, so a second pass changes nothing. Where a document
already holds the new key, its value wins.

### Normalizing the stores

Before removing, renaming or re-ranging a saved key, compose both boards'
stores and this host's desktop store with the new code. Copy the board stores
to `target/board-stores/` (they hold your music, so keep them out of the tree):

```powershell
$PiTarget = "pi@<PI_HOST>"; $OrangeTarget = "octessera@<ORANGE_HOST>"
New-Item -ItemType Directory -Force target/board-stores | Out-Null
./tools/board-dev/with-board-ssh.ps1 ssh -Board rpi -Target $PiTarget "tar czf /tmp/stores.tgz --exclude='*.wav' -C /home/pi/presets ."
./tools/board-dev/with-board-ssh.ps1 scp -Board rpi -Target $PiTarget "${PiTarget}:/tmp/stores.tgz" target/board-stores/rpi.tgz
./tools/board-dev/with-board-ssh.ps1 ssh -Board opi -Target $OrangeTarget "sudo -n tar czf /tmp/stores.tgz -C /var/lib/octessera/presets . && sudo -n chown octessera /tmp/stores.tgz"
./tools/board-dev/with-board-ssh.ps1 scp -Board opi -Target $OrangeTarget "${OrangeTarget}:/tmp/stores.tgz" target/board-stores/opi.tgz
```

Unpack each archive into `target/board-stores/rpi/` and
`target/board-stores/opi/`. The desktop store lives in
`%APPDATA%/xyz.nex.octessera/` (or `OCTESSERA_DESKTOP_STORE_DIR`); copy its
`system.json`, `default.patch.json` and `presets/` into a third folder next to
the boards. Then compose every patch and rotated `backups/bak-*.json` against
its folder's `system.json`:

```bash
OCTESSERA_STORE_COPY="$PWD/target/board-stores" cargo test -p playback-runtime --test board_store_compose -- --ignored --nocapture
```

The test skips the `backups/pre-restore-<session>/` folders, which keep raw
copies of patches a restore could not archive.

For every document that fails:

1. Rewrite only the offending keys or values to the current schema with a
   throwaway script under `target/`. Keep a backup of the originals.
2. Compose again until all pass.
3. Write the stores back: stop the service (or close the desktop app), keep a
   copy of the old store on the board, replace the files, and start it again.

Leave patches, layers, samples, and bindings alone.

## Factory default rollout

When the shipped default patch changes, install it on all three stores at once:
both boards and this host's desktop store, which only stands in for the boards.
Never install a default patch on a single device. Close the desktop app first:

```powershell
$PiTarget = "pi@<PI_HOST>"; $OrangeTarget = "octessera@<ORANGE_HOST>"
./tools/board-dev/install-factory-default.ps1 -RaspberryTarget $PiTarget -OrangeTarget $OrangeTarget
```

The script:

1. splits the Pi default config (both boards) and the desktop default config
   with `split_default_config pi|desktop`;
2. fetches each store with its service stopped and composes every patch and
   backup (not the `backups/pre-restore-*` raw copies) with the new
   `default.patch.json` through `board_store_compose`; if any of the three
   fails, nothing changes;
3. keeps backups: `<store>.pre-factory-default-<stamp>` on each board and next
   to the desktop store, plus the fetched copies under `target/factory-default/`;
4. installs `default.patch.json` with each file's owner and mode, checks that
   all three installed files hash the same as the split before restarting the
   boards, and prints that hash.

Each device keeps its own `system.json`; `-IncludeSystem` installs the factory
one too. `-WhatIf` stops after the compose.

## Pre-push hook

If git does not already run hooks from `.githooks/`, point it there:

```bash
git config core.hooksPath .githooks
```

`.githooks/pre-push` delegates to `tools/quality/pre-push.sh`; the check list is
`tools/quality/pre-push-checks.sh`. It runs lint, typecheck, format checks, the
JS tests under coverage, `cargo fmt`, the script tests, the repository
integrity gate, the remaining workspace and
routing-tree-executor
Rust tests, the [factory patch UI scenario](factory-patch-ui-scenario.md) and
the screen sweep, Rust coverage (the `platform-core`, `playback-runtime`, and
`realtime-engine` tests), the Tauri build smoke, the desktop tests and
end-to-end scenarios, the Pi crate's tests in both the production and the
`profiling` shape, and both Clippy passes.

It also runs the Linux-only Pi tests in a `rust:1.99.0-bookworm` container
through WSL Docker, with the cargo target and registry cached in named volumes:
the plain host build, as CI's workspace tests run it, and both boards'
`hardware-*` features with their production cognitive Clippy, as CI's Pi Zero
host tests job runs them, plus an all-targets Clippy per board like CI's Orange
lint. Without WSL or Docker the step warns and skips; CI
still runs it.

Script tests (`test-*`/`test_*` shell, Python and PowerShell scripts under
`tools/` and `hardware/`) are listed once, in `tools/quality/script-tests.txt`,
with their CI job and where they run: `both` (the CI job and the hook), `linux`
or `windows` (that CI job only, because they need Linux tools or sudo, or crawl
in Git Bash). The PowerShell tests run in CI's Windows job and the hook. Each
CI job runs `tools/quality/script-tests.sh ci <job>`; the hook runs
`script-tests.sh hook`. A new test goes in that one file. Tests another script
or workflow runs (such as the image source tests in
`tools/armbian-image/validate-image-tests.sh`, which `validate.sh` runs) are
listed as `- - <test> <runner>`, and the CadQuery enclosure tests run by hand
(see `hardware/enclosure/CAD_WORKFLOW.md`) as `- - <test> manual`.
`script-tests.sh check` fails in the hook and in CI when a test script (`.sh`,
`.py`, `.ps1`, `.mjs`) is not named there (or, for a `test_*.py`, under a
listed `discover -s` directory) or is named twice; when a `where` is not
`both`, `linux` or `windows`; when a job is not a `ci.yml` job that runs
`script-tests.sh ci <job>`, or such a job has no entry; and when a runner does
not name its test outside a comment, or is not itself listed, run by a listed
runner, or a workflow.

The hook takes a while. Give `git push` a long timeout rather than skipping it.

- The hook refuses to run on a dirty working tree. Set
  `OCTESSERA_PRE_PUSH_COMMITTED_TREE=1` for the push to validate the committed
  `HEAD` in a temporary worktree instead.
- `tools/quality/pre-push.sh --fast` runs only lint, typecheck, and the format
  checks.
