# CPAL 0.15.3 provenance

- Package: `cpal` `0.15.3` from crates.io.
- Crates.io package checksum: `873dab07c8f743075e57f524c583985fbaf745602acbe916a01539364369a779`.
- Package source VCS SHA: `ac6cbb2ba55e61665a35ab88ae136a83380d1354`.
- Upstream release: RustAudio/CPAL tag `v0.15.3`, commit
  `5ad71d7ed96fd11dc37cd97205283595320b64ee`.
- License: Apache-2.0, retained in `LICENSE`.

The vendored tree contains the package above plus the following exact modified
files. Each change is limited to Octessera's fixed hardware/audio contracts:

- `src/error.rs` — adds typed busy, unsupported, and fault variants used to
  report ALSA device and stream failures without collapsing them into generic
  backend errors, and an `OutputUnderrun` stream error for a recovered xrun.
- `src/lib.rs` — adds `alsa_exact_output_device`, which opens exactly the
  ALSA output PCM the caller names, without enumeration or fallback. The board
  PCM names live in Octessera's HAL board profiles, not here.
- `src/host/alsa/enumerate.rs` — preserves null-hint filtering and only yields
  ALSA devices whose handles open successfully, using simpler iterator flow.
- `src/host/alsa/mod.rs` — implements exact PCM opening, ALSA errno
  classification, pause/play semantics, interrupt-safe worker wakeups,
  non-panicking worker teardown, and an `OutputUnderrun` error callback for
  each output xrun a stream on an exact output PCM recovers, instead of
  recovering silently; streams on the default or enumerated devices still
  recover silently.
- `src/host/wasapi/device.rs` — caches the future WASAPI audio client and
  process-wide device enumerator used by the desktop audio adapter.

Files Octessera never compiles are pruned from the package: the `asio`,
`coreaudio`, `emscripten`, `jack`, `oboe`, and `webaudio` backends under
`src/host/`, `examples/`, `.github/`, `CHANGELOG.md`, `README.md`,
`Dockerfile`, and `Cross.toml`. To match, `Cargo.toml` drops the `readme` key,
the `[[example]]` entries, the `asio` and `jack` features and their optional
dependencies, `src/host/mod.rs` and `src/platform/mod.rs` drop the `asio` and
`jack` declarations, and `Cargo.lock` drops the packages only they needed.

The prune stops there on purpose. `src/host/mod.rs`, `src/platform/mod.rs` and
the target sections of `Cargo.toml` still declare the `coreaudio` (macOS, iOS),
`emscripten`, `oboe` (Android) and `webaudio` (wasm) backends with their
dependencies, and `build.rs` still sets the `asio` cfg from `CPAL_ASIO_DIR`,
which nothing reads. None of those builds: Octessera supports only Linux
(ALSA: the two boards and the Ubuntu desktop package) and Windows (WASAPI).
