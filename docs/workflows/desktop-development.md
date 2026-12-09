# Desktop development

How to run, check, and build the desktop app. It is a hardware-free simulator
and a Tauri host adapter: it renders native snapshots and captures input, and
runs no GPIO, OLED, DAC, power, or USB hardware behavior.

## Start the simulator

```bash
corepack pnpm --filter @octessera/desktop tauri:dev
```

## Hardware-free verification matrix

None of these runs on board hardware.

| Check | Command | Confirms | Does not confirm |
| --- | --- | --- | --- |
| Documentation links | `python tools/docs/check_links.py` | Local Markdown targets resolve | Release downloads or hardware paths |
| Desktop contract | `corepack pnpm --filter @octessera/desktop typecheck` | Desktop TypeScript contracts compile | Physical input, display, or audio output |
| Desktop lint | `corepack pnpm --filter @octessera/desktop lint` | Desktop ESLint checks pass | Runtime behavior or hardware integration |
| Desktop format | `corepack pnpm --filter @octessera/desktop format:check` | Desktop Prettier checks pass | Runtime behavior or hardware integration |
| Desktop tests | `corepack pnpm --filter @octessera/desktop test` | Simulator/runtime-facing test cases pass | Board timing, GPIO, DAC, or USB behavior |
| Native host tests | `cargo test -p platform-core -p playback-runtime -p realtime-engine` | Native behavior and rendering logic pass on the host | A particular board, enclosure, power supply, or assembled control surface |
| Pi default host tests | `cargo test -p octessera-pi` | Default Pi host-stub tests pass without board hardware | Boot images, peripheral wiring, or hardware behavior |
| Raspberry-feature host tests | `cargo test -p octessera-pi --no-default-features --features hardware-raspberry-pi-zero-2w` | Canonical Raspberry code and board-neutral host tests pass | Raspberry boot, GPIO, OLED, audio-device, or hardware behavior |
| Orange-feature host tests | `cargo test -p octessera-pi --no-default-features --features hardware-orange-pi-zero-2w` | Canonical Orange code and board-neutral host tests pass | Orange boot, GPIO, OLED, audio-device, or hardware behavior |
| Pi host-stub build | `cargo build -p octessera-pi` | The Pi application builds without hardware | Boot images, peripheral wiring, or hardware behavior |

The desktop rows run real ESLint and Prettier; the root recursive commands
also visit packages whose scripts are no-ops.

## Desktop builds

Rebuild the portable executable after any change to shipped code, even one
that looks Pi-only or changes nothing the desktop shows: it ships beside the
board builds. Skip the rebuild only for docs- or tooling-only changes.

| Build | Command | Output |
| --- | --- | --- |
| CI smoke, no bundling | `corepack pnpm --filter @octessera/desktop tauri:build:ci` | |
| Portable executable | `corepack pnpm --filter @octessera/desktop tauri:build:exe` | `apps/desktop/dist-desktop/octessera.exe` |
| Portable executable, cached (Windows, while iterating) | `./tools/desktop/desktop-exe-fast.ps1` | same |
| Release executable and NSIS installer | `corepack pnpm --filter @octessera/desktop tauri:build` | `target/release/` |

The portable executable gets the sample library in `samples/` and the legal
notices in `legal/` next to it, laid out like the release portable ZIP. The
Tauri bundle takes the legal resource tree from its `bundle.resources` entry;
release checks inspect that entry and the portable notice ZIP without
extracting an installer.

## Heavy runtime UI tests

Both drive `NativeRunner` through protocol messages and simulated device input,
never private menu state, and the pre-push hook runs both.

The [factory patch UI scenario](../factory-patch-ui-scenario.md) builds the
factory patch through the menu. Run it when changing menu traversal, runtime
modulation, sampler assignment, Play, or factory-patch setup:

```bash
cargo test -p playback-runtime factory_patch_ui_scenario -- --ignored
```

The screen sweep walks every reachable menu screen in both glyph sets. It fails
on fixed text that clips, a selected name that does not scroll, a row without
its own help entry, or a value that shows a raw id. Run it after menu, label,
value format or help text changes (it takes about five seconds):

```bash
cargo test -p playback-runtime every_walked_screen_fits_and_has_help -- --ignored
```
