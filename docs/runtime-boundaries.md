# Runtime Boundaries

This contract says which layer owns what: UI, host adapters, native runtime,
core behavior logic, and audio rendering. When you wonder where something
belongs, this page should answer it; if it doesn't, fix the page, not the
layering.

User-visible behavior is specified in
[`menu-and-controls-spec.md`](menu-and-controls-spec.md). Board-specific facts
(accounts, paths, routes, buses) are in [`board-profiles.md`](board-profiles.md)
and the [Orange production reference](../hardware/docs/orange-pi-production-reference.md).

## The ten rules

![The layer model](../userdocs/print/layer-model.svg)

These come first, for every change and every review. If code, a test, the help or
a doc breaks one of them, that is a bug.

1. **Each section does its own job and has its own words.** Build knows tiles, their states and events, and their intensity. Shape's instruments know notes and pads. Link translates between the two. Each hands its result on and knows nothing about what comes after it.
2. **A layer is Build and Link together:** one behavior on 8x8 tiles, and the way it is played.
3. **A behavior does its own thing.** It knows tiles, never notes, scales or instruments.
4. **Step Rate alone moves the behavior,** and everything it counts.
5. **A behavior speaks in events:** Tile On, Stays On, Tile Off. It decides when to emit which.
6. **A layer plays in one of two ways.** Not scanning, the behavior's own events play. Scanning, a scan line reads the tiles as they are at that moment and finds the events itself, by comparing with what it read before.
7. **Scan Unit alone moves the scan line.** Behavior and scan line never move each other. If both move at the same moment, the behavior goes first.
8. **Link decides how a layer is heard.** The event chooses the action and the instrument, the tile chooses the note and the pad, and X, Y, intensity and the wheels of the layer's MIDI keyboard can each move parameters; by default, intensity sets the velocity. Link also decides if, when and how often it plays. How it sounds is not its business.
9. **Shape turns notes and pads into sound:** instruments, effects, mix and routing. Synth, FM and Pluck play the note. Sampler and Drum play the pad, with the sample or drum sound Shape put on it. The pads are an 8x8 of their own, not the tiles. No behaviors, no layers.
10. **Play is the remote control.** It changes the settings of the others just as their menus do, and adds only what exists live. Its Scan Dir is such a live action: it turns the scan line around where it stands, while the menu row puts the line where it would be had it always run that way.

*Example: Life steps once a bar, and the scan line reads one grid column every 1/8. The line reads the whole grid in one bar, then Life takes its step. You hear each generation for exactly one bar.*

**Sound is an input to Build,** like a finger or a key. A behavior may ask to hear it, in one of three forms: volumes, frequency bands or a wave (`BehaviorWorld::hears`). At each of its steps it gets eight values from 0 to 127 and never learns whose sound they are. Whose it is, is the layer's Listen To, which the runtime owns. The step takes the newest reading there is and never waits for one.

## Board runtime loop

- Both boards run one runtime loop (`apps/pi-zero/src/runtime_loop.rs`) on an
  `octessera-runtime` thread with one `PiHostAdapter`. Between scheduled ticks
  the loop blocks on the grid/NeoKey/keyboard input channel, and a MIDI message
  or encoder event also ends that wait, so live input dispatches on arrival
  instead of at the next tick. Under an external clock the loop still checks
  incoming MIDI at least every 1 ms, for a backlog past one drain's budget.
- At startup both board binaries `mlockall` with `MCL_ONFAULT` and lock their
  own and their libraries' read-only mappings up front, so memory pressure or
  first use cannot page audio-path code in from the SD card. The services grant
  `LimitMEMLOCK=infinity`.
- Both boards open, run and watch the required Jack stream through one path
  (`audio/audio_output/jack_stream.rs`, driven from each board loop's
  audio upkeep); only the ALSA device and stream-config selection and the
  buffer geometry are per board. Each board starts on the runtime thread, which
  owns the Jack stream. A Jack stream error is terminal on both boards:
  `JackStream` lets go of the playing engine, tells the runner the internal audio
  went silent (so a sample preview's mark ends with its sound), and the board
  loop ends with the Jack audio fault (the Raspberry fault screen; the Orange
  service restarts). A lost stream is never reopened. On any audio fault (a
  lost stream, terminal worker health, or an Orange readiness failure) the loop
  first writes the pending autosave, as on a stop signal. Per-board hooks
  otherwise cover only the fault presentation and what a power request does.

### Runtime scheduler

`apps/pi-zero/src/hardware_runtime_scheduler.rs` owns Raspberry and Orange
timing policy: a wake exactly when the next internal pulse is due, 8 ms
realtime work as the ceiling for UI/XY/snapshot work, 50 ms stopped maintenance, 33 ms playing
snapshot cadence/publication gating, native one-shot and continuous display
deadlines, bounded wake/input pickup, accepted-revision dedupe/retry,
configured sync-source requests, and playing input-snapshot suppression. It
owns no board, hardware, audio, adapter, or thread.

## Board thread map

`apps/pi-zero/src/audio_priority.rs` owns thread placement on both boards.
`main` pins itself to CPU0 (affinity only, `audio_priority::pin_main_thread_to_cpu0`) before it
spawns anything, so every thread below inherits CPU0 at normal priority unless the last column
says otherwise. While its loop runs, the runtime thread is `SCHED_FIFO` 1; it returns to
`SCHED_OTHER` when the loop returns. It sets reset-on-fork with the promotion and keeps it (the
Orange service may not clear it), so every thread or process it spawns from then on starts at
`SCHED_OTHER` nice 0 instead of inheriting its priority. CPU placement and priorities apply on
the boards only; host builds skip them. Startup names the `DAC` or `UAC2` sink
and rejects the Jack stream if the callback's promotion is not verified.
Unnamed threads have no `Builder::name`.

| Thread | Spawned by | Channels | Stops | Priority / CPU |
| --- | --- | --- | --- | --- |
| `octessera-runtime` | `apps/pi-zero/src/runtime_thread.rs`, from both board startups (each runs its whole startup there) | input `HostMessage` channel, platform result lane, audio control requests | runtime loop returns; `main` joins it | `SCHED_FIFO` 1 with reset-on-fork while its loop runs (`audio_priority::promote_runtime_thread` / `demote_runtime_thread`), CPU0; 8 MiB stack |
| Jack callback (cpal) | cpal stream, `audio/audio_output/cpal_audio_output.rs` | engine event queue into `EngineSource` | stream dropped | `SCHED_FIFO` 70, CPU1, set on its first callback |
| USB/HDMI mirror callback (cpal) | cpal mirror stream, `cpal_audio_output/cpal_audio_mirror.rs` | PCM mirror ring | stream dropped | `SCHED_FIFO` 60, CPU0 |
| `oct-dsp-tree-0`, `oct-dsp-tree-1` | `realtime-engine` `source_worker/lifecycle/worker.rs` (routing tree, Capacity mode) | work and completion mailboxes | work channel closes at engine shutdown | `SCHED_FIFO` 70, CPU2 / CPU3 (`pi_worker_start_hook`) |
| `oct-src-reaper` | `rodio-engine-source` `source_worker_reaper.rs` | bounded retired-audio and shutdown-envelope channels | after the shutdown envelope | inherited |
| optional audio recovery (unnamed, USB and HDMI) | `audio/audio_output/audio_optional_recovery.rs` | `SelectedOutputs` change wait, PCM mirror producer | stop flag and join in `Drop` | inherited |
| `octessera-audio-prep` | `host_audio_prep.rs` running `playback_runtime::audio_prep` | `AudioPrepRequest` in, `HostMessage` results out | request channel closes | CPU2/3, normal priority |
| `octessera-wav-recorder`, `octessera-avi-recorder` | `media-recording` `service.rs` | recording tap chunks, OLED ingress | stop flag on stop or `Drop`; finishes the take | CPU2/3 (`with_worker_start`) |
| `octessera-avi-repair` | `audio_recording.rs` `spawn_partial_take_repair` | none | after the last partial take | CPU2/3 |
| `octessera-signal` | `playback-runtime` `native_runner/sound_analysis/worker.rs`, for the display (`signal_view/analysis.rs`) | mutex slot and condvar | stopped flag in `Drop`, seen within a second | `SCHED_IDLE`, CPU0 |
| `octessera-ears` | the same worker, for the layers that listen (`sound_listening/analysis.rs`); starts with the runner, before anything plays | mutex slot and condvar | stopped flag in `Drop`, seen within a second | `SCHED_IDLE`, CPU0 |
| `octessera-midi-out` | `playback-runtime` `timed_midi_sender.rs`, created by `midi_host.rs` | mutex inbox and condvar | `Drop` marks it stopped | `SCHED_FIFO` 50, CPU0 |
| `octessera-midi-connect` | `midi_host.rs` | connect commands in, connection events out | command channel closes | inherited |
| midir input (midir) | midir, per connected input | input handler into the runtime | port closed | `SCHED_FIFO` 50, CPU0, on its first message |
| render worker (unnamed) | `render_loop.rs` `RenderWorker::spawn` | mutex render state and condvar, acknowledgement channels | `RenderCommand::Shutdown` | inherited |
| Seesaw worker (unnamed) | `seesaw_io.rs` | `HostMessage` input out, `SeesawCommand` in | Orange: shutdown request once the LEDs are dark; Raspberry: process lifetime | inherited |
| Seesaw health monitor (unnamed) | `seesaw_io/stall_monitor.rs` | scan generation counter | when the Seesaw worker ends; after 5 s without a successful scan it asks the runtime loop for the exit save and exit status 1 (forced after 12 s), so the restart shows the hardware fault screen | inherited |
| `octessera-usb-keyboard` | `keyboard_capture/mod.rs` | `HostMessage` input out | stop flag and join on shutdown or `Drop` | inherited |
| `octessera-orange-<encoder>` (Orange) | `octessera-hal` `orange_encoder_gpio.rs` | `HardwareEvent` out | stop flag in `Drop` | inherited |
| rppal encoder interrupts (unnamed, Raspberry; one each for A, B and the switch of every encoder) | rppal `set_async_interrupt`, from `octessera-hal` `encoder_gpio.rs` | `HardwareEvent` out | pin dropped with its `EncoderGpio` | inherited |
| rppal Seesaw INT interrupt (unnamed, Raspberry) | rppal `set_async_interrupt`, from `octessera-hal` `seesaw_interrupt.rs` | edge signal to the Seesaw worker | pin dropped with its `SeesawInterrupt` | inherited |
| platform worker (unnamed) | `platform_service/platform_service_worker.rs` | `PlatformWorkItem` in, platform result lane out | job channel closes | nice 10, CPU0 |
| `octessera-device-update` | `platform_service/platform_update_lane.rs`, started by the first update job | update job channel in (one job at a time; a request while one runs is refused), platform result lane out | update job channel closes with the platform worker | nice 10, CPU0 |
| `octessera-setup-portal` | `setup_portal_worker.rs` | platform result lane | stop flag | inherited |
| `octessera-user-data-transfer` | `user_data_transfer/session.rs` | TCP listener, shared transfer state | stop flag; `stop` joins | inherited |
| `octessera-user-data-restore` | `user_data_transfer/restore_worker.rs` | shared transfer state | after its one restore | inherited |
| `octessera-bluetooth` | `bluetooth/mod.rs` | `WorkerEvent` in, `HostMessage` status out | event channel disconnects; holds its own sender, so in practice the process lifetime | inherited |
| `octessera-bt-agent`, `octessera-bt-signals` | `bluetooth/bluez.rs` | D-Bus signal streams; signals forward `WorkerEvent::Changed` | signals: worker channel closes; agent: D-Bus connection ends | inherited |
| pair / connect (unnamed, per request) | `bluetooth/bluez.rs` | `WorkerEvent` result out | after its one D-Bus call | inherited |
| `octessera-bt-audio` | `bluetooth/monitor.rs` | recording chunks in | stop flag in `Drop` | `SCHED_OTHER`, nice 10, CPU2/3 |

## Layer Responsibilities

### Build, Link, Shape and Play

Each section hands the next one a finished answer and knows nothing further down the chain:

- Build knows tiles and their intensity, no notes and no instruments.
- Link turns them into events for its target instrument, and a tile into a pad, 1:1, in one place
  (`native_runner/pad.rs`). A layer's Step Rate and Scan Unit are separate clocks
  (`native_runner/algorithm/layer_clocks.rs`): the first moves only the behavior, the second only the scan line.
  Each clock owns where its steps count from and whether it stands still; an edit recounts it from there, so
  it goes on in time. A behavior with pages says so through
  `BehaviorWorld::pages`; the runner turns them and handles Prepare (`native_runner/page_rows.rs`)
  without knowing which behavior it is. What waits for Launch At, a press on the Launch and Rate pages or
  a picked page (`native_runner/launch.rs`), lands before a step at its moment plays; when
  nothing waits, a pulse only asks each layer whether something does.
- Shape turns events and pads into sound. A Sampler, Drum or MIDI Drum assigns its pads
  (`pad_assignment.rs`, `drum_pads.rs`, `midi_drum.rs`) and plays them (`pad_hits.rs`) without
  knowing what tile, layer or behavior is behind one. A patch saves a pad by its tile's `x` and `y`,
  and the grid lights it there while you assign.
- What Link hands to Shape is small (`native_runner/held_keys/key_events.rs`), and `tick_keys.rs`
  plays it with nothing in hand but the instruments and the tempo:
  - A press is a slot, its note and its pad, a velocity, Play Transpose, how far off its note an Arp
    turn plays it and that turn's length, whether it stays down until its release whatever its slot's
    Note Mode, a tag for who plays it, which Shape keeps with the key and only
    shows a drain again, and for an Arp's note whose turn it is (both `player.rs`).
  - A release is a slot and note, with the pad of the key it ends, or whose Arp turns it ends.
  - A drain is the slots to let go, whose keys to spare there, and the releases of the keys that stay
    down, which Link names (`keys_held_live` in `live_keys.rs`).
  - Cutoff, Res or Bend is a value on a slot. Which controller and channel that is, and how a slot
    gives a value back, is Shape's (`slot_control.rs`).

  Link sends both note and pad whatever the instrument is, and never asks what the instrument makes of
  them. What only Link needs of a press, its tile and event, its finger and its place among Retrig hits,
  stays in Link's own `link_events.rs`, which the Delay queue and the Arp pools hold.
- What a press sounds as is worked out in one place, `key_sound.rs`, when the press lands: Synth, FM,
  Plucked and MIDI Inst. play the note, Sampler, Drum and MIDI Drum the pad. The Delay queue and the Arp
  pools hold only keys, so an edit reaches everything still to come. How long a press lasts, whether its Off cuts it (`note_gate.rs`) and whether a
  muted MIDI slot plays it at all (`mix_mutes.rs`) is Shape's, decided as it lands.
- Where a keyboard's wheels stand is kept per layer (`wheels.rs`), and Link's lanes read it as they read
  a tile's place: one list of sources, `ModulationAxis`, names X, Y, Intensity and the three wheels for
  the lanes, the mapping slots, the menu, the saved keys and the help.
- Shape bends a slot by its own bend (the Bend row and the strip) or the tile bend a lane holds, plus
  the wheels' (`slot_bend.rs`). Which slots a wheel or the Transpose page's strip reaches is worked
  out from the layers (`wheels.rs`, `played_bends.rs`), and each slot is handed both whenever a wheel,
  the strip or a layer changes them.
- Play is a remote control over the other sections: it controls playback, shows their settings, and
  changes them through their own edit path or the modulation path of LFOs, X/Y and CC, so a setting has
  one owner and both places show the same. Only what is live belongs to Play, such as mutes, the
  Transpose offset and a layer's pauses and waiting presses, with the few
  settings of its pages, such as Launch At. There are no other exceptions.

### Code layers

- UI layer (`apps/desktop/src/`)
  - renders runtime snapshot data
  - captures user interaction and emits `DeviceInput`
  - contains no transport/menu/audio/interpretation logic

- Runtime orchestration layer (`crates/playback-runtime`, `apps/desktop/src-tauri/src/runtime_worker.rs`)
  - owns lifecycle (`start`/`stop`)
  - schedules transport pulses and realtime status through Rust runtime code
  - owns native menu state, config payloads, snapshots, platform effects, and `NativeRunner`
  - menu platform actions are the typed `PlatformAction` enum (`native_menu/platform_action.rs`); its wire string form (`platform_action/wire.rs`) exists only for saved Aux, Shift-Aux and Faders-tile click bindings (`{"kind":"platform_effect","action":…}`) and help keys, and an unknown saved action fails schema validation
  - asks a behavior, not its name, what to toast and which setting to keep after an action it ran (`NativeBehaviorState::action_answer`), restores every saved behavior world the same way, and reads the behavior and FX slot Aux layouts from `resources/aux-auto-map.json`, parsed once at startup
  - builds the startup menu once: hosts construct `NativeRunner::new_with_unbuilt_menu`, apply the synchronous System and saved-patch store results, then call `finish_startup_load`; loads applied before that skip their own menu builds
  - owns schema-v2 global modulation state, legacy migration, keyed Link LFO menu/binding paths, canonical global Play XY serialization, and transient global-LFO endpoint composition; it emits resolved audio commands while the realtime engine owns rendering
  - owns the schema-v2 canonical device audio contract: atomic `AudioOutputSet` values for Jack, USB, and HDMI output preferences, the Raspberry-only `UsbDataRole` Gadget/Host contract, Host validation that disables USB Audio and MIDI to the computer, whole-set validation, strict canonical `audioOutputs` and USB field validation, and next-boot apply confirmation; adapters open the selected exact physical routes under this native contract
  - owns the typed schema-v2 DSP runtime configuration and native `System > Audio > Engine` menu; it emits direct coalescible DSP audio commands without rebuilding prepared audio or changing structural render-plan revisions
  - stamps audio configs, owners, and safe controls with narrow generations and momentary instance epochs; see [Generations and epochs](#generations-and-epochs)
  - `PlaybackRuntime::dispatch` is the canonical host-message/result observation path; desktop and Pi loops schedule work and render its presented output
  - consumes typed runtime-config changes published by `NativeRunner` during canonical dispatch; hosts must not derive playback scheduling config from snapshots
  - maps typed adapter failure facts to recovery policy and owns the best-effort stop-and-silence operation
  - requires every host adapter to implement internal-audio silence and external-MIDI panic explicitly; safety cannot fall through to a successful no-op
  - classifies worker emission and persistence faults as retain/retry outcomes instead of safety-stop failures
  - applies native core behavior transitions through `platform-core`
  - owns the foldered Note Mapping presentation and selection actions while keeping `pitch.scale` as the persisted wire field; binding and modulation pickers consume the core registry's flat IDs
  - publishes snapshots, including authoritative transient indicator fields and unscaled semantic NeoKey colors, plus platform effects, audio commands, MIDI events, runtime status, and native-owned modal frames
  - owns OLED animation detection and timing with the display transients (`native_runner/display_animations.rs`): each capture is compared with the one before, and the resolved step travels in the presentation input (`oledAnimation` in the snapshot); the shared `oled_frame` renderer composes the in-between frame for desktop and both boards. Animations are presentation only and never gate input, menu or audio work
  - owns revisioned OLED frame production; Raspberry and Orange render from the native presentation scene instead; see [OLED frames](#oled-frames)
  - requires a serialized `display.bodyLayout` (`rows`, `list`, or `card`); `oled_frame` owns the text layout and fonts; see [OLED body layout](#oled-body-layout)
  - owns monotonic wall-clock deadlines for the four 100 ms event-dot fade steps and 90 ms beat/measure flash; hosts request timed expiry snapshots and only scale native NeoKey RGB values
  - owns setup-portal menu confirmation, playback stop/reset and note cleanup, the typed `RuntimePlatformEffect::SetupPortalOpen` and `SetupPortalClose` effects, and all typed setup status/modal presentation
  - owns note lifetimes in one key table per instrument (`native_runner/held_keys.rs`), fixed-size and allocation-free on the hot path. Sources are stateless: the `platform-core` layer engine (Build and Link), Keys, the Looper and the Arp only send note-ons and note-offs for an instrument and the note as played, before Play Transpose; a tile a behavior plays live (Keys, the Looper, Note Preview) reaches the runner as a live tile, and its live keys (`native_runner/live_keys.rs`) press the key on the layer's Tile On instrument, while Tile On plays a note, at once and release it when the behavior says the tile goes up. A finger and a MIDI keyboard's key press tiles the same way: `midi_note_in.rs` asks Link which tile the key plays (a pad instrument's pads in `midi_note_pads.rs`), and `tile_holders.rs` keeps, per layer, which fingers, keys and sustain pedal hold each tile, so the layer's behavior gets one release when the last of them lets go, and only what it says of that ends the key. Routing turns them into key presses and releases by note and pad; when they land, after each tile's Delay Stamp, each press gets the sound its instrument plays then (transposed pitch, MIDI channel, Drum or Sampler pad), and the table plays them in order after the tick's merge, a One-Shot Synth, FM, Plucked or MIDI Inst. note for its instrument's Gate at the tempo of that moment. Each held key keeps its sound; a `oneshot` key, an Arp note or a MIDI Drum hit is never held down and has no clock: the table only remembers its sound, so a note-off (Note Off `cut`) or a drain can still end it. A press of a held key, or of a sound another key holds, strikes it again; a release ends every key of its pitch, from any source, and sends nothing when none is held. Pitch-mapping changes (`native_runner/pitch_mapping_change.rs`) and drains (`native_runner/key_drains.rs`) release the keys of a layer's target instruments, or only the layer's own where a pause, launch or restart spares live keys; the Arp keeps only its runs going while their keys are down (`native_runner/link_arp.rs`, with each pool's keys in `link_arp_pool.rs`, its turn order in `link_arp_order.rs`, its timing in `link_arp_clock.rs` and Mode, Speed and Timing in `link_arp_mode.rs`)
  - owns live Play trigger-gate semantics. Disabling a layer immediately releases every key held on the instruments its note-on rows play, whoever pressed it, drops its Arp's turns still to come, suppresses its future triggers (its presses still play live), and does not resurrect released notes when re-enabled. Instruments the layer does not play are untouched.
  - owns the portable Data Backup/Restore bundle contract: canonical patch migration and validation, the allowlisted preference delta, manifest/hash metadata, and typed transfer status; it does not perform transfer or filesystem I/O
  - delegates its display-ordered grid index API to the pure fixed-grid projection helpers in `platform-core`; it does not own a second projection table or geometry rule
  - owns MIDI input/output through host adapters only; Tauri/midir and Pi MIDI device access stay outside canonical runtime crates
  - owns the MIDI port rules both hosts share (`midi_port_identity.rs`, `midi_port_status.rs`): the saved port IDs, how a host finds a saved port again (`MidiPortMatch`; the boards find it through a `MidiPortFinder`, which ignores the ALSA address: they also match by name when the ALSA client and port numbers changed, but only when exactly one listed port with that name is left after leaving out the ports seen listed beside the saved port, so an unplugged pick's identical twin is not taken for it while it stays plugged in, and a request naming an older address of the port connected now keeps that port even with its twin listed; they then report and remember the ID they connected; the desktop matches exact IDs, since its ports carry no such address and its port watch follows the exact ID), the status a pick, reconnect or Panic reports, and the All Notes Off a host sends the runtime when it closes a MIDI In connection. The runtime keeps no port rule of its own: its lists mark the exact ID the host's last status reports, and its MIDI In warning follows whether that status says the MIDI In is connected, unplugged or failed
  - passes a runner note-off to internal audio and MIDI only while that channel and note still sound on its lane (held, or within its Gate or other length), the real-time end the runner does not track; a stop-and-silence recovery forgets every sounding note
  - owns musical time in the host `Instant` domain and the sequenced output delay; see [Musical time](#musical-time)
  - `TimedMidiSender` sends each MIDI output from its own thread, holding timestamped messages until due; see [MIDI output thread](#midi-output-thread)

- Core logic layer (`crates/platform-core`)
  - deterministic behavior execution, grid state, interpretation, mapping, transforms, and native layer engine logic
  - keeps a layer's two sides apart: Build (`engine/world.rs`) owns the behavior, its state, random stream and step phase, and alone changes them; Link (`layer_link.rs` and `layer_link/`) owns the interpretation profile, the mapping, the scan line and the count of notes and presses still to play. Link gets only what Build gives out, as the types in `layer_tiles.rs`: tiles with their intensities, before and after a change, the tiles played at once, the tile a press strikes, which Note Preview may play, and the behavior's own events of a step (`behaviors/step_events.rs`) with the tiles that step started from. Link alone knows what it already played: it keeps what inputs changed until the next step, and there joins it with that step's events, one per tile (`layer_link/unplayed_presses.rs`). One Link edit still reaches Build: switching Scan on or off makes Build forget the tiles from before the inputs, because a behavior that pairs its own Ons and Offs (`PlayedTiles`) leaves the change of such a tile to Link's join, and Link drops what it kept for that on the switch. The tiles' colors come along and Link passes them on unread. `NativeLayerEngine` (`engine.rs`) is the pair callers use
  - owns the typed 25-entry note-set registry, category tree metadata, canonical flat IDs, roots, intervals, and root-relative pitch-class expansion; unknown note-set IDs are not expanded
  - answers what sets one behavior apart in its own file (`behaviors/behavior_world.rs` holds the questions and their usual answers: whether it draws random numbers, whether its layer starts with a scan line, whether Note Preview may play its presses, what it says of a tile that stays lit, which step of its own cycle it is on, what it keeps over a restart), so no shared core or runtime code asks which behavior it holds, other than `none`
  - generated platform capability constants from `resources/platform-capabilities.json`
  - checked-in generated display palette constants from `resources/display-palette.json`, copied into `OUT_DIR` by the `platform-core` build script, so runtime, Pi, and desktop adapters share color values without moving UI policy into the core
  - owns the fixed 8×8 logical row-major index and logical/display tile and index projection helpers; the lower-left world-space rule is pure native logic, not a runtime projection table
  - no UI framework code
  - no platform-specific I/O
  - no desktop, Pi, Tauri, storage, MIDI-device, filesystem, or hardware adapter code

- Output adapters (`apps/desktop/src-tauri/src/`)
  - desktop audio sink maps native events/audio commands to the realtime engine and rodio source
  - desktop and board adapters hand runtime audio commands to the shared `playback_runtime::apply_runtime_audio_command` and implement only its transport; see [Audio commands](#audio-commands)
  - desktop `AudioRuntime` retains the rodio `Sink` and contains engine panics in `ContainedAudioSource`; see [Desktop audio source](#desktop-audio-source)
  - the test-only `headless` feature (`apps/desktop/src-tauri/src/headless.rs`) wires the same runtime, host adapter, sample preparation and recording tap without Tauri or a sound card, pulls the engine's audio itself and advances the runtime by exactly the audio it rendered; it adds no runtime behavior and is not built into the app
  - MIDI input/output uses Tauri-side midir adapters
  - storage and sample-browser filesystem access remain host adapter responsibilities; both hosts do their store file work through `crates/store-files` (atomic replace, rotated `backups/bak-<millis>.json` keeping the newest 20, JSON file read, the `default.patch.json` and `recovery-save.json` paths, and the preset name rule, listing, save, rename and delete of `patches/<name>.json`, where a name that differs only in letter case reaches the same preset only on a file system that ignores case); the one layout difference is that the desktop keeps `patches/` under `presets/`, the boards at the store root
  - desktop and Pi retain sample path resolution/containment, decode caching and the engine send; both run the shared `playback_runtime::audio_prep` worker for preparation, coalescing, preview and bank orchestration, and typed prep results
  - Pi setup adapters own the board-side setup marker and current-status file seam; see [Setup Portal Boundary](#setup-portal-boundary)
  - Pi adapters bind the `System > Maintenance > Backup / Restore` service, desktop returns typed unsupported; see [Backup and restore sessions](#backup-and-restore-sessions)
  - device-update effects run through `/usr/local/sbin/octessera-update` on both boards; `NativeRunner` owns menu/action semantics; see [Device updates](#device-updates)
  - returns typed failure facts and carries runtime request/revision identity through asynchronous platform/audio-prep jobs; it does not choose recovery policy
  - Pi `AudioManager` owns the bounded `audio_load_status_channel` sender source; see [Audio load status](#audio-load-status)

- Realtime audio engine (`crates/realtime-engine`, `crates/rodio-engine-source`)
  - owns all internal musical audio rendering, instrument route/pan, FX bus sends, FX bus processing, sidechain ducking, and final stereo mix
  - two executors: the inline path (desktop and Latency mode) and the routing tree (Capacity mode on the boards); see [Executors](#executors)
  - the routing tree keeps one `OwnerEnvelope` per worker; `SourceWorkerLifecycle` owns fault mailboxes, joins, and final owner destruction; see [Routing-tree ownership](#routing-tree-ownership)
  - generates synth slot/sample/pan constants from `resources/platform-capabilities.json`, and its build script generates the 4096-step sine table behind `src/sine.rs`. Oscillators, LFOs, panning, and crossfades use that table; filter and EQ coefficient design keeps `f32::sin`/`cos` for precision near DC
  - the block renderer picks each voice's source (Synth, FM, Plucked, Drum) once per block and runs a loop specialized for that source (`synth/engine/render_voice`); the single-frame path (`render_synth`, test-only, kept as the reference) shares the same per-source sample functions, so frame and block rendering stay bit-identical with Vibrato and Glide off
  - `crates/realtime-engine` owns the `EngineEvent` set that hosts send to the engine; `crates/playback-runtime` maps validated runtime audio commands onto it
  - `crates/rodio-engine-source` owns the engine event queues, shared non-realtime file opening and WAV decoding into `SampleBuffer` (always mono: multi-channel files fold to the left/right average at load), plus refill, previous-master cache repeat/silence, and overload status publication
  - stores the typed DSP bus-idle configuration received through direct control events, and reports persistent-worker utilization only from valid paired completions; the CPU Warn threshold is read by the OLED CPU meter alone, and neither setting alters prepared audio topology
  - `EngineSource` receives prepared sample buffers and control events; shared file opening/decoding remains strictly outside the audio callback
  - the process-wide `SignalTap` (`realtime_engine::synth::master_signal_tap`) is the one display tap, with one selected source; see [Signal tap](#signal-tap)
  - musical events may carry an `at` instant that `EngineSource` maps to an output frame; see [Timed events](#timed-events)
  - owns the tempo clock (`synth/tempo_clock.rs`): the runner's 24-PPQN pulses in output frames, anchored by `playback-runtime` on Start, Continue and relocates (`Snap`), every bar while playing (`Follow`) and every retime (`Tempo`); a retime on the frame of a waiting Snap or Follow keeps that anchor's pulse and takes the new tempo. A Note-mode bus FX or instrument Vibrato row or Play FX row is sent as clock pulses, and the engine turns it into a time or rate from the clock once per block; `playback-runtime` converts a note to Hz or ms only when a Mode row switches back to Hz or ms
  - receives an explicit `AllNotesOff` internal command (Stop, Panic) that fades every Synth, FM, Plucked, Drum and Sampler voice and every sample preview out over one steal fade and dips the master with it, silent to the end of that block; there the bus and master FX history and released Play FX tails are cleared, while a held Play FX keeps running with its own buffers cleared (`synth/engine/master_cut.rs`). A note struck during the cut starts with the next block, so it keeps its attack. The cut retires nothing, so it runs even while retirement storage is full. Both hosts also send it when a musical or structural event finds its queue full (desktop `audio_prep_service.rs`, Pi `audio_engine_owner.rs`), so a queue overflow cuts the sound and clears the FX tails exactly as Stop does; internal safety does not use MIDI CC 120/123
  - separates the emergency fence, the ordered musical queue, the structural-owner queue, the latest preview, and latest-value control cells; see [Control lanes](#control-lanes)
  - owns live-parameter smoothing, which `playback-runtime` never does itself; see [Parameter smoothing](#parameter-smoothing)
  - accepts control latency and skipped intermediate scalar values to protect musical timing. Notes, Drum hits, and CC remain ordered and are never coalesced. A full or disconnected control lane reports typed overload; terminal retirement pressure fails closed for new NoteOn while preserving NoteOff, CC, and panic service
  - is the only path for Synth, FM, Plucked, Drum, and Sampler internal audio before device output
  - shared JSON audio configuration normalization and FX shape/type validation live in `realtime-engine`
  - desktop and Pi return the same typed audio-command/config failures (one shared validation, and a full or disconnected preparation lane reports Audio `OperationFailed` or `AudioThreadFailed` on both), clamp note, CC, and note-length values into engine range with the shared `playback_runtime::musical_engine_event` instead of rejecting them, preserve revision identity for full-config preparation, and route `SamplePreview` through the selected realtime instrument path

### Generations and epochs

The runtime stamps complete audio configs, instrument owners, FX-slot owners, and safe scalar controls with narrow generations; a complete config establishes generation `G`, newer than every owner's before it, immediate child controls use `G`, and the first child replacement advances that owner to `G+1`. Momentary start/update/stop uses a separate instance epoch. These stamps prevent stale controls from crossing asynchronous preparation or owner replacement without introducing a general transaction layer.

### OLED frames

PlaybackRuntime owns revisioned OLED production after runtime-error enrichment: the typed presentation input each runner snapshot message carries beside its JSON (the hosts' copy leaves it out), two-buffer render/compare cache, monotonic positive frame revision, pending publication, and normalized host metrics. Every emitted snapshot has a positive `oledFrameRevision`; a changed `oled_frame` precedes the referencing snapshot, and unchanged frames publish no pixel payload. A snapshot without that input is suppressed before the first frame; after it, its state applies and the last OLED frame and revision stay. Desktop consumes these frames. Raspberry and Orange do not: their render worker renders OLED, LEDs, and HDMI from the native presentation scene plus `native_presentation_state()` (metrics and runtime error), including the initial acknowledged frame, the power terminal frame, and the Raspberry audio-fault frame. Physical OLED revision advances only after a successful write. Boot, fault, and shutdown lifecycle frames remain adapter-owned.

### OLED body layout

Native snapshots require serialized `display.bodyLayout` (`rows`, `list`, or `card`). `list` is the layout of a page that opens a list to pick from: it draws like `rows` but always counts as having menu rows, even when none are serialized. `rows` retains existing menu/modal identity, 28-character/8-row normalization, bars, scrollbars, and selected-row scrolling; `card` is used for setup-portal and Backup / Restore status, preserves complete semantic lines, uses the shared 20-column no-scrollbar card rectangle, and reserves the final visual row for its semantic action. `crates/playback-runtime/src/oled_frame/text_layout.rs` owns the character-column metrics, normalization, wrapping, and card layout, and `oled_frame` owns the compiled m5x7 and Tom Thumb fonts and their pixel measurement (breadcrumb fit, hint shortening, label overflow); Pi calls those exported pure functions rather than maintaining a second wrapping algorithm. Concise MIDI rehydration explicitly restores `rows` so a prior status card cannot leak into the MIDI presentation.

### Musical time

The runtime owns musical time in the host `Instant` domain: starting internal playback anchors the runtime clock at `HostAdapter::now`, every pulse gets its exact instant at 24 PPQN, and each pulse reaches the runner as its own step (a catch-up of more than four pulses is one step stamped at its first pulse; the runner plays it one pulse at a time and places each pulse's output one pulse apart after that stamp; in a read that catches up more than a beat, every pulse before the last plays its releases but strikes nothing, so a long stall resumes in time instead of with a burst; audio commands, such as the audio-engine parameters LFOs move, are untimed and reach the engine at the read, so they follow its last pulse). Sequenced output (pattern notes, tile hits, CC, MIDI clock, and Start/Continue with the downbeat clock) is stamped pulse instant + the sequenced output delay. Each board picks it at startup for its boot Perf. Mode (`audio_profile::sequenced_output_delay`): the smallest delay that logged no late timed events in board sweeps plus about 1 ms, so 8.8 ms (Latency) and 17 ms (Capacity) on the Raspberry and 4.5 ms and 11 ms on the Orange; the desktop uses 30 ms, whose 1 ms worker wait lasts a Windows timer tick. Under an external clock, clock-driven output is stamped from each realtime byte's arrival instant (taken in the MIDI input callback) plus the same delay; a clock the runner reads more than a beat after its arrival plays its releases but strikes nothing, as a long internal catch-up does, though the last beat of such a backlog still sounds late and a queued Start downbeat or resync boundary clock still plays. Live input, previews, Stop, panic, and all-notes-off stay untimed; the MIDI sender still holds an untimed channel message behind a stamped one of its stream (the same note, controller or key pressure, or the channel's bend, pressure or program) that is not due yet, so a live bend never overtakes a sequenced one, and a Stop's flush or a port switch sends such a held message rather than dropping it (a held note-on that a waiting note-off of its note follows goes out just before that note-off). For notes this overlaps `SoundingNotes::admit`, which already restamps a press or release that would overtake the other, or a press an earlier press, on its key; the sender's hold is what orders controllers, key pressure, bend, channel pressure and program, and for notes it only backs up messages sent around `admit` (a Send MIDI copy's take-over note-off, a one-shot's cut end). Stop and pause hand the runtime's scheduled One-Shot note-offs to the MIDI sender with their stamps and then flush it: pending note-offs go out at once, a waiting note-on that no waiting note-off of its note follows (a key Pause keeps down) stays for its time, and other future output is dropped. The runner's Stop also asks the runtime to silence the internal audio through the host, as Panic does.

### MIDI output thread

`TimedMidiSender` sends each MIDI output from its own thread, holding timestamped messages until due; on the boards it runs SCHED_FIFO 50 on CPU0, below the CPU0 mirror callback and away from the audio callback (CPU1) and the DSP workers (CPU2/3). midir's MIDI input thread takes the same placement on its first message, so a clock byte's arrival instant is not taken late behind ordinary CPU0 threads. Because it outranks the runtime thread on CPU0, a queued message wakes it only when the message is due before the thread's current sleep ends; a pulse's notes cost the runtime one preemption, not one per message. MIDI port listing, connecting and the once-a-second port watch run on the board's MIDI connection worker; the runtime thread only queues those requests and installs the output the worker connected.

### Audio commands

Desktop and board adapters hand runtime audio commands to the shared `playback_runtime::apply_runtime_audio_command` and implement only its `RuntimeAudioCommandHost` transport: engine sends, preparation-lane enqueues, and the adapter-owned momentary FX map. It runs `validate_audio_command` (slot/bus ranges, Drum voices, finite values, FX types and string params, full-config and instrument-slot parsing), checks momentary epochs, and prepares momentary payloads before audio transport. Adapters prepare structural owners off-callback and preserve playback-runtime generations/epochs unchanged. Safe latest-value controls bypass preparation queues; complete configs, owner replacements, and previews use bounded preparation lanes.

### Desktop audio source

Desktop `AudioRuntime` retains the rodio `Sink` and constructs the inline `EngineSource` with the existing load-status sender, wrapping that final source once with the desktop recording tap and once with `ContainedAudioSource`, which pulls it one engine block at a time inside `catch_unwind`; a panic there leaves this and every later output silent for good without touching the source again and reports `audio_thread_failed` through the desktop audio failure channel; desktop does not select the Orange routing-tree capacity path or create source-worker lifecycle state. The audio thread owns the output device (`audio_output_player.rs`): it lists the outputs, switches to the one picked in `System > Audio > Audio Out` by opening it in silence and dropping the old output before the engine starts on it, and keeps the pick in `audio-output.json`.

### Desktop store lock and second-instance hand-off

A running simulator holds an exclusive lock on its store's `octessera.lock`. The lock covers that one store only: a dev instance with a different `OCTESSERA_DESKTOP_STORE_DIR` runs next to the installed app unguarded. With `OCTESSERA_DESKTOP_STORE_DIR` set, user samples live in that store's `samples/` folder too.

The desktop host owns one small thread, `octessera-instance-handoff` (`apps/desktop/src-tauri/src/instance_handoff.rs`), beside its audio and runtime threads. It accepts loopback TCP connections on an ephemeral port recorded with a random token in `octessera.handoff.json` in the store directory, and on a request carrying the token unminimizes, shows and focuses the main window. A second instance that finds the store lock held makes that request and exits quietly; if the request fails (no file, stale port, a hung first instance) it shows the "already running" startup error instead. Either way it exits before it reads the store or repairs a take. It touches no runtime state. Both files stay in the store after the app closes; the next start overwrites the hand-off file.

### Device updates

Device-update effects are executed by `/usr/local/sbin/octessera-update` on both boards (Raspberry through `sudo -n`, Orange through the `/run/octessera-update/update.sock` socket), which owns selecting this board's device ZIP, checksum verification, the guarded `octessera-update-switch@<version>.service` restart (Apply reuses a release that is still installed instead of downloading it again), stopping the runtime before snapshotting `system.json` and `default.patch.json` into the release it leaves and restoring the older release's snapshot when going back and, when going forward, the newer snapshot only if the store is unchanged since that rollback (hashes in `store-restored.json`), installing the release's Octessera-owned root files with the replaced ones kept in the release it leaves, and swapping back when the runtime does not report ready, with the store and root files put back to their state before the switch; `NativeRunner` owns menu/action semantics and confirmation. Neither board selects the other board's asset.

### Audio load status

Pi `AudioManager` owns the bounded `audio_load_status_channel` sender source; the primary Jack source receives a sender in both modes (the Capacity routing-tree source and the Latency inline source, which reports its block render ratio and clipping but no worker utilization or missed quanta), and the native runtime loops drain the newest status before snapshot/readiness work. Secondary-route sources publish no load metrics.

### Executors

The engine has two executors: the inline path (desktop and Latency mode) renders every voice on the audio thread; the routing tree (`routing-tree-executor`, Capacity mode on the boards) splits instruments across two workers that render their voices, whole bus chains, and instrument- and bus-targeted momentary FX one quantum ahead. Both add each voice straight into its instrument's buffer and mix through one block stage (`synth/engine/mix_stage.rs`): per frame the owned instruments in slot order go direct or into their bus, then the preview; then each owned bus runs its chain over the block and adds its stereo output, with the block's largest Delay spread for every frame (an FX type that listens to a source, as Duck, Gate, Filter Follow and Vocoder do, hears its Source and Source Tap from this stage; a bus or instrument that does not exist is silence; another such type brings its registration (`FxKind` and its `NAMED` list, the menu's slot options and its labels), its parameters with an arm in `FxBusParams::source`, its processing, how it follows the source while its bus is idle in `follow_idle_source` (`synth/fx/algorithms.rs`), and its help and Route wording); one master stage (`finish_master_block`) then runs per frame. The inline path runs that stage once as the owner of everything; each worker runs it over its own instruments and buses, the preview on the first worker. The output is bit-identical while every instrument and bus sits on one worker; when the routing tree splits them across both workers, adding the two workers' sums regroups the final addition and can move a sample by a rounding step (`worker_parity_tests`). CPU1 sums the worker outputs and owns global-target momentary FX, global/master processing, and final stereo work. Each callback finishes the collected block's master stage before it applies the untimed controls and dispatches the next quantum, so every untimed control, Global or worker-owned, starts on the same block.

### Routing-tree ownership

The routing tree keeps one `OwnerEnvelope` per worker (the logical `BusChainCarrier` positions and routing-tree state, including the routing bank of synth and sample voices the worker renders) in lifecycle-owned capacity-one home mailboxes, work/completion transport, worker local state, or a short callback lease; `SourceWorkerRuntime` owns no DSP bundles or bus carriers at callback boundaries, while `SourceWorkerLifecycle` owns fault mailboxes, completion receivers, joins, and final owner destruction. Work carries a stamp of its sequence, frames, and sample clock, and a completion with another stamp goes to fault escrow. The workers end when the runtime is dropped, so drop the runtime before the lifecycle, which joins them; the source reaper does both in that order off the audio thread.

### Signal tap

The process-wide `SignalTap` (`realtime_engine::synth::master_signal_tap`) is the one display tap, with one selected source: after each refill `EngineSource` copies the final master block; the mix stage copies an instrument slot's block or that bus chain's output, inline on the audio thread or, in Capacity mode, on the worker that owns the instrument or bus. Each copy is mono (the master as the mean of left and right), at the full output rate, into a preallocated lock-free ring, and costs a few relaxed atomic loads per block while nothing is selected. `playback-runtime` selects the source and reads the ring when it captures the home band or a Shape signal view; analysis and drawing stay on the runtime and render threads.

### Timed events

Musical events may carry an `at` instant: `EngineSource` maps it to an output frame through a min-filtered refill anchor, starts the event at its frame offset inside the rendered block (`SynthEngine::with_event_frame_offset`), parks later events in a fixed 64-entry park, and plays late ones at once while counting them in a shared atomic counter (`EngineSource::set_late_timed_events_counter`), which the board runtime loop logs at most once a second in both Perf. Modes; untimed events start at the block start. Synth and sample voices start and release on their frame in both executors; a timed CC changes the slot's filter modulation from the start of the block holding its frame, so it can lead by up to one block, because voices read the CC modulation once per block.

### Control lanes

The engine separates one atomic emergency fence, an exact ordered musical queue whose last 128 slots only note-offs and tile releases may take, a bounded structural-owner queue, one latest preview, and fixed latest-value cells for master, DSP, mixer, Synth, FM, Plucked, Drum-kit, Sampler, persistent-FX, and epoch-keyed momentary controls. The callback applies at most 32 latest cells and 256 total control work units, performs at most one retirement-producing owner mutation, and never allocates, blocks, spins, or destroys retired/source-owned heap state.

### Parameter smoothing

The engine owns live-parameter smoothing: instrument and bus volume and pan ramp per frame over 5 ms, instrument tone parameters glide per slot over 10 ms (advanced once per render block before the voices read them), and bus and master FX levels glide per frame over 10 ms; prepared configs and slot rebuilds land without gliding. A settled parameter costs one flag check per block or per frame. `playback-runtime` sends modulated values unrounded and never smooths audio parameters itself, with three gesture paths of its own: XY Glide, the Bend Glide of the Play > Transpose bend strip (paced by `Instant`, springing back over 15/8 of the glide) and a MIDI Inst. slot's Bend row ramp. The engine still glides each slot's bend per block over 10 ms. Vibrato, Glide and Unison are engine-only: each voice computes them once per block.

## Signal Analysis Worker

- The home band and Shape signal views run their tap read, scope trace, FFT, and history on one analysis worker thread owned by `playback-runtime` (`native_runner/signal_view/`, with the FFT, bands, trace and worker of `native_runner/sound_analysis/`), never on the runtime or audio thread.
- On the boards the worker runs at `SCHED_IDLE` next to the runtime on CPU 0, so the runtime and the render worker preempt it as soon as they wake (`apps/pi-zero/src/audio_priority/dsp_worker_scheduling.rs`).
- Layers whose behavior listens to the sound use the same FFT, bands and trace on a worker of their own (`native_runner/sound_listening/`). A signal is analyzed in blocks of 2048 samples (43 ms), each once, however many layers share it. A clock pulse that finds a new whole block hands the newest one to the worker, and any pulse takes the reading that is ready; the other pulses start no work. So a step hears sound up to about 43 ms and a clock pulse old, and it is an approximation: below about 59 BPM, or while the worker is late, some blocks are skipped and a short hit in one goes unheard. Volumes need no worker: the mix stage notes each instrument's and bus's peak after its volume, and the runtime reads them on the pulse.
- The signal tap (`realtime-engine` `synth/signal_tap.rs`) has a lock-free ring per source; the ears worker writes to every page of them when it starts, so the audio thread never meets one for the first time. The audio thread writes only the sources the display or a layer selected, and peaks only while a layer listens to volumes. While nobody listens, that is a few flag checks per block.
- Volumes and bands reach a behavior as the loudest since its last step; if no reading came since, the newest one counts. A paused behavior goes on with the newest, and the first step after a faster Step Rate can still hear what sounded since the slow one before. A wave is always its newest picture. A signal that brings no more samples for six clock pulses is silence. Pause and Stop end the listening, and Play starts from silence.
- The 2048-point FFT is a real-input transform: a 1024-point complex FFT over the sample pairs, split into the real bins, with per-stage twiddle tables and powers instead of magnitudes. Band ranges are computed once per rate and band count.
- User-visible rates and ranges are in [`menu-and-controls-spec.md`](menu-and-controls-spec.md#oled-display).

## Board services

Both boards run the native runtime through the shared Pi host adapter, which
owns OLED, NeoTrellis, NeoKey, encoder, store, sample, and MIDI device I/O.
Accounts, capabilities, audio cards, and USB gadget composition per board are
in [`board-profiles.md`](board-profiles.md).

- Jack is the always-on primary route; USB and HDMI audio are independently
  selectable mirrors of the Jack mix. See [Jack and mirror outputs](#jack-and-mirror-outputs).
- A panic inside a board's Jack or mirror output callback is caught there: that
  stream outputs silence from then on without touching its source again and is
  marked terminal. A terminal Jack stream ends the runtime with the Jack audio
  fault, and the service restarts it; a terminal mirror is reported Faulted and
  stays route-local until it is selected again.
- Reboot, power-off and USB apply use the lanes in the
  [device apply boundary](#device-apply-boundary). Check, Apply, and Rollback
  use the updater and only this board's device ZIP; see
  [Device updates](#device-updates).
- Offline DSP profiling (`--profile-dsp`) is a native `apps/pi-zero`
  diagnostic branch that runs before hardware startup, compiled only into the
  `profiling` build (production builds refuse the flag). It exercises the
  existing realtime-engine scenarios and reports snapshots; it implements no
  playback, control, device, or TypeScript fallback.
- Restarts follow the [restart policy](#restart-policy).

### Jack and mirror outputs

Jack is the always-on primary route in both Latency and Capacity modes on
both boards. USB and HDMI audio are independently selectable mirrors of the
canonical Jack mix, and HDMI audio is separate from HDMI video. Readiness
depends on Jack; an absent, waiting, or faulted mirror stays route-local. Both mirror rings
exist from startup; an unselected one is inactive, so the Jack mix only checks one flag for it.
The side outputs start, stop and reopen on one worker per output on both boards, off the runtime
thread, and never restart the Jack stream. Simultaneous outputs run on
independent clocks and can drift or echo; nothing aligns them.

### Restart policy

Both units wait 5 s before restarting. The Raspberry unit (`Restart=always`)
restarts after any exit. The Orange unit (`Restart=on-failure`, no start limit
via `StartLimitIntervalSec=0`) restarts after a failure, but not after a clean
exit 0 or exit status 78 (`RestartPreventExitStatus=78`). A Perf. Mode app
restart exits with status 75; both units count that as a clean exit
(`SuccessExitStatus=75`), and the Orange unit restarts it anyway through
`RestartForceExitStatus=75`.

## Native Audio Recording Boundary

- `crates/media-recording` owns bounded realtime-safe ingress, worker-owned 44.1 kHz stereo signed-16 little-endian PCM WAV writing, PNG-frame/PCM AVI writing, frame-timeline gap handling, lifecycle, container finalization, and collision-safe partial/final naming.
- Desktop resolves its platform Audio/Music directory through Tauri and uses `Octessera/recordings` for audio and `Octessera/screen-recordings` for Audio+Video. Raspberry defaults are `/home/pi/recordings` and `/home/pi/screen-recordings`; Orange defaults are `/var/lib/octessera/recordings` and `/var/lib/octessera/screen-recordings`.
- PlaybackRuntime owns recording lifecycle presentation; host adapters own ingress and finalization. See [Recording formats](#recording-formats), [Take files](#take-files) and [Recording status](#recording-status).
- Board adapters and the desktop adapter attach exactly one tap to the canonical final stereo mix; mirrored USB/HDMI output callbacks do not create recording owners, and recording ingress performs no filesystem I/O in an audio callback.
- Desktop UI only emits the native recording actions and renders native status; it has no recording or file-writing path.

### Recording formats

`Rec Audio` writes WAV under the audio recording root. `Rec A+V` writes an AVI under the screen-recording root with 272x128 lossless PNG-frame video (`MPNG`) at 20 fps (OLED on the left, the four NeoKeys as a bottom-aligned 16-pixel column in the middle with black back/play/shift/layer glyphs, the 8x8 NeoTrellis grid on the right as 16-pixel blocks, LED colors at full brightness) and 44.1 kHz stereo signed-16 little-endian PCM audio. Audio is the master timeline: each video unit advances every 2,205 audio frames, and the latest accepted OLED frame and native LED colors at or before that tick are held until the next one.

### Take files

Each worker reserves a `.partial.wav` or `.partial.avi` path, syncs and renames it atomically to `.wav` or `.avi` on a complete take, and uses `.incomplete.wav` or `.incomplete.avi` when audio gaps or audio ingress overflow occurred; dropped screen frames are logged and the previous picture is held. Worker failures retain the partial file, except when the header itself could not be written (a full card): that empty file is removed. Collision-safe reservations add a suffix instead of replacing an existing take.

### Recording status

PlaybackRuntime owns recording lifecycle presentation: successful starts report `Recording started`, duplicate starts report `Recording is already running`, manual stops report `Recording saved` or `Recording incomplete` (a Stop with no take running toasts `No recording to stop` and asks the host for nothing), clean max-duration completion reports `Max time: saved`, and an Audio+Video take cut at its file-size cap reports `Max size: cut short`. Recording follows the normal OLED Sleep timer. Host adapters own recording ingress and finalization and return these status results.

## Constructor Boundary

- Every image change goes through the board constructors
  (`release-board-artifacts.yml`).
- Raspberry runtime updates do not replace the full image, kernel, or device
  tree. Raspberry full-image update remains manual.

### Raspberry service sandbox

The Raspberry `octessera.service` (image and provisioned dev boards) runs as `pi` with
`ProtectSystem=strict`, `PrivateTmp=yes` and `ProtectControlGroups=yes`; it may write only
`/home/pi` (store, samples, recordings, restore), `/run`, `/var/lib/octessera` (show hold) and
`/opt/octessera`. It keeps `NoNewPrivileges=no` because its power, update, USB role and SD2
calls run through `sudo -n` inside the unit. The power and update helpers share this sandbox
(the updater stages into `/opt/octessera`); USB role and SD2 work runs as its own root unit,
started with `sudo -n /usr/bin/systemctl start`, outside this sandbox and its bounding set. For the
same reason it carries none of the directives that imply `NoNewPrivileges` for a non-root
`User=` (for example `RestrictNamespaces=`, `LockPersonality=`, `ProtectKernelModules=` or
`ProtectKernelTunables=`), and no `ProtectHome=`, because everything it owns lives in
`/home/pi`.

## Vendored CPAL Boundary

- The vendored CPAL path and exact patch are documented in
  [`third_party/cpal-0.15.3/PROVENANCE.md`](../third_party/cpal-0.15.3/PROVENANCE.md).
  The patch affects direct Pi CPAL use and desktop/rodio transitively.
- Its boundary is exact fixed-board ALSA PCM opening and host mechanics only:
  typed host errors, stream/buffer/pause/play/wakeup/teardown semantics, and
  WASAPI compatibility.
- Runtime and adapters retain route-selection policy. Broad device discovery and
  fallback are not authorized; CPAL does not own DSP or mixing.
- Rebase or removal requires exact PCM and provenance/legal review.

## Setup Portal Boundary

- `crates/playback-runtime` owns the menu/effect/status presentation. It does not execute setup, authorize a request, or resume playback after setup.
- The fixed Pi adapters write only the start and stop markers and read only the current status file; see [Setup request seam](#setup-request-seam). The root-owned `octessera-setup.service` coordinator owns the hotspot, the portal, and the network switch; see [Setup coordinator](#setup-coordinator).
- Desktop returns typed `unsupported` setup status. No TypeScript behavior, `sudo`, `systemctl`, secret handling, root-private state access, network discovery, or fallback path belongs in the runtime or desktop UI.
- `System > Maintenance > Backup / Restore` is a separate direct action and does not use this setup boundary; see [Backup and restore sessions](#backup-and-restore-sessions) and [Staged restore](#staged-restore).

### Setup request seam

For this seam, the fixed Pi adapters create exactly the `start\n` marker at `/run/octessera-setup-request/inbox/start`, then read only `/run/octessera-setup-status/current.json`. `Stop hotspot` creates an empty `inbox/stop` marker for the running session; the coordinator polls it, stops cleanly, and publishes its terminal status only after its own cleanup, so a terminal status means the hotspot is gone. A new start first removes a stale stop marker. They do not read root-private control state, credentials, or setup secrets.

### Setup coordinator

The enabled path unit starts the only root-owned `octessera-setup.service`. The coordinator owns the hotspot (hostapd, a wildcard-DNS dnsmasq, and the per-session WPA2 passphrase shown on the OLED from the `portal_ready` status), the HTTP portal on the AP address `192.168.42.1:80` (bound only once the hotspot is up), country handling, setup-value validation and in-memory holding, the NetworkManager switch to the chosen network, finalization, cleanup, and the one current status file. The confirmed instrument `System > Connections > Wi-Fi > Setup Portal > Open Portal` action triggers this path; a fresh production image does not start an automatic hotspot. The AP user window is 10 minutes after readiness. Browser submission is provisional, and an AP disconnect is not a result; the OLED terminal result is authoritative. Success requires a usable global `wlan0` IPv4 address only, not Internet access, a default route, DNS, or ICMP, then shows the Sys. Info popup over the unchanged menu position without a reboot.

### Backup and restore sessions

`System > Maintenance > Backup / Restore` is a separate native action, never opened through the setup AP or coordinator. PlaybackRuntime owns its action/status/card presentation and the archive contract. Pi adapters select a current usable regular `wlan0` IPv4 address, bind the authenticated service to `0.0.0.0:8081`, and publish the URL, code and lifetime; with no regular address they return typed unavailable without binding or retrying. Desktop returns typed unsupported. A session uses a generated 10-character code for 15 minutes and is reused on reopen; a reopen extends it by a new 15 minutes only once its deadline has passed while a running transfer or a staged restore still keeps it open. From the deadline on, every new request gets HTTP 410 `session_expired` and a valid code no longer authorizes; only an authorized export or upload already running finishes, for at most 2 hours from its start (a full media bundle at about 2.5 MB/s), and a restore it staged keeps the session open while it waits for its 2-minute confirmation or runs. The session closes once none of these is left. Back only hides the OLED card; Stop closes the service and revokes the code. An export that leaves damaged patches or presets out names each in an `X-Octessera-Export-Warning` header and queues one `user_data_export_status` toast with the count (`Export: N items skipped`). An export or a restore's pre-restore backup runs with playback stopped. While the transport plays, `GET /export` waits for Main or Back on the device (60 s, then HTTP 409); a client that hangs up meanwhile drops the question (`export_abandoned`) and playback is left alone. After Main the Pi loop stops the playing transport and acknowledges; an export that gets no acknowledgement ends with HTTP 503 `playback_not_stopped` before anything is lifted, and a paused or stopped transport is never touched by an export. A restore approval always asks for a stop and fails unchanged if none is acknowledged. The process memory lock is lifted for the run (`munlockall` after noting which writable pages are resident), then `malloc_trim`, a relock and a re-touch of those pages follow when it ends, success or error. The runner refuses every transport start (Play button, MIDI Start, MIDI Continue) with a `Backup running...` toast while the host holds playback (`NativeRunner::set_playback_hold`), and the hold clears only after the relock and re-touch. Expiry or authentication revocation closes it, while the existing physical restore confirmation and restore-time input barrier remain native contracts.

### Staged restore

Data Backup/Restore archive validation and preference projection stay in `crates/playback-runtime`; Pi host code owns archive/media I/O and applies a physically confirmed, staged restore. Confirmation is consumed atomically before adapter status draining, publishes the typed native `RuntimeUserDataRestoreStatus { phase: RuntimeUserDataRestorePhase::Restoring }` snapshot with `Restoring...`/`Please wait`, consumes normal device input until the worker reports `Succeeded` or `Failed`, and serializes the restore with platform store jobs and direct System/patch saves. The swap moves each folder's contents, not the folder, and never copies, moves or deletes across a mount, so a mounted SD card stays in place and untouched. Bundled library folders it may not write (the Orange image owns them) stay in place too; any other folder it may not write fails the restore with a rollback. The pre-restore archive and the `.old`/`.new` recovery trees live in a runtime-owned staging folder next to the store, on the same filesystem (Orange `/var/lib/octessera/restore`, created by the image; Raspberry `/home/pi/.octessera-restore`). A successful restore keeps the two newest pre-restore archives. When the pre-restore archive skipped a damaged patch or preset, the new store also gets the old `patches/`, `current.json` and `recovery-save.json` copied raw into `backups/pre-restore-<session>/`, which later restores carry over with the rest of `backups/`; a failed restore that rolled back cleanly deletes its own archive and `.new` trees, and a failed rollback retains them all there. If power is cut mid-swap, the next start (both boards, before the store loads) finishes it: a session with only `.new` trees (swap never began) loses them; a session with any `.old` tree rolls forward, tree by tree, and its `.old` trees are deleted only once that session's pre-restore archive exists; any error leaves the session as it is for the next start. The `.oct` archive carries music and selected portable preferences, with optional media; destination-local USB role, MIDI/audio endpoint IDs, and favorites remain local. Credentials, binaries/images, and hardware identity remain outside the portable bundle.

## Device Apply Boundary

Native Rust owns the confirmed save/apply/shutdown semantic; root-owned image helpers own only fixed request validation and command execution. Each privileged action has its own fixed lane:

- Orange power and USB apply: `/run/octessera-device-apply/reboot.sock`, a root-owned, group-limited systemd socket for exactly `reboot\n`, `poweroff\n`, and `usb-gadget\n`. It does not discover or select commands. `octessera.service` requires and starts `octessera-device-apply-reboot.socket` before the runtime; the socket is enabled separately through `sockets.target` and waits only for `local-fs.target`. `octessera.service` only wants musical-default provisioning and starts anyway to show CAN'T START on a damaged store; the socket does not wait for it. See [Device apply socket](#device-apply-socket).
- Updates on both boards: `System > Maintenance > Updates` uses the root-owned updater; see [Updater socket](#updater-socket) and [Device updates](#device-updates).
- SD2 transfer: Orange through the root-owned storage socket, Raspberry through a fixed root unit; see [Orange SD2 transfer](#orange-sd2-transfer) and [Raspberry SD2 transfer](#raspberry-sd2-transfer).
- Raspberry USB data role: applied live by its own root systemd unit; see [Raspberry USB data role](#raspberry-usb-data-role).

### Device apply socket

The socket service validates the regular `/var/lib/octessera/presets/system.json` file, its expected runtime ownership/mode, and the canonical audio/gadget schema only for `reboot\n` and `usb-gadget\n`, then invokes only `/usr/bin/systemctl reboot`, `/usr/bin/systemctl poweroff`, or `/usr/bin/systemctl restart octessera-orange-usb-gadget.service` for the matching exact request before returning `accepted\n`; `usb-gadget\n` is also rejected while `/run/octessera-usb-storage.state` marks an active SD2 transfer; malformed, unknown, extra-byte, timeout, or failed requests return `rejected\n` without invoking another command.

Native Rust owns the confirmed save/apply/shutdown semantic and sends the power requests through the adapter lane after external MIDI panic and internal audio silence; the platform worker sends `usb-gadget\n` during a live apply, after saving System, while music keeps playing. The image helper owns only the fixed request validation, reboot config validation, and power command execution; it does not accept command arguments, config payloads, or arbitrary commands. Orange has no `octessera-runtime` sudoers entry.

### Updater socket

When Internet is available, `System > Maintenance > Updates` uses the separate root-owned `/run/octessera-update/update.sock` socket for Octessera runtime-only `check\n`, `apply\n`, and `rollback\n` actions. The socket service runs `octessera-update serve`, which answers one action with a bounded `ok`/`error` result (the runtime waits 60 s for `check`, 240 s for `apply`, past the broker unit's 180 s start timeout, and 30 s for `rollback`, then shows `No answer yet, the update may still finish` for `apply` and `No answer yet for update check` or `rollback` for the others); it does not expose a general command or privilege broker. The updater changes the runtime release under `/opt/octessera` and the Octessera-owned root files that release carries (see [Release assembly](workflows/release-assembly.md)). Sudoers, initramfs, Armbian, kernel, device-tree, and image replacement remains a reflash.

### Orange SD2 transfer

Orange SD2 transfer uses a separate root-owned `/run/octessera-orange-storage-control/storage.sock` socket. Its systemd service accepts only one bounded `storage-start\n` or `storage-stop\n` request from `octessera-runtime`, invokes only the fixed storage action, and returns bounded `accepted`/`rejected`, sanitized `HOST_STATE`, and error fields. The lifecycle owns the shared SD-card/gadget locks and state, refuses root/parent/wrong/duplicate-label candidates, never binds while locally mounted, and restores the configured UAC2/MIDI gadget after a successful stop. The service runs in the host mount namespace (no filesystem sandbox), because a private namespace would keep its unmount and remount from reaching the runtime; Orange has no storage sudoers entry. This board/storage side owns the UDC, gadget mass-storage setup and teardown, local unmount/remount, and recovery; the external host owns its eject.

### Raspberry SD2 transfer

Raspberry SD2 transfer runs the exact `sudo -n /usr/bin/systemctl start octessera-usb-storage@start|stop.service` call; the oneshot root unit runs `octessera-usb-gadget storage-start|stop`, which unmounts/remounts the SD, loads the gadget modules, and swaps the Audio/MIDI gadget for mass storage. The root work runs as its own unit because the umount, mount, modprobe and `system.json` reads need capabilities outside the app's bounding set. A failed unit reports `USB SD2 transfer storage-start|stop failed` with the systemctl error; the helper's own reason is in the unit's journal. After a successful start the app reads the UDC `state` under `/sys/class/udc` to show `USB SD2 transfer active` or `USB SD2 transfer waiting for host`. The `octessera-usb-storage` sudoers entry permits only those two starts and the gadget restart.

### Raspberry USB data role

Raspberry USB data-role apply is live: the Pi platform worker serializes the validated System write and the exact `sudo -n /usr/bin/systemctl start octessera-usb-role@host|gadget.service` call (or `sudo -n /usr/bin/systemctl restart octessera-usb-gadget.service` when only USB Audio or MIDI To changed). The root work runs as its own systemd unit because sudo inside the app's service would inherit its narrow capability bounding set. A helper failure keeps the saved System for the next boot. Host apply is rejected before writing when the authoritative SD2 state exists; the root helper changes only the exact managed `dtoverlay=dwc2,dr_mode=...` line in the single `[all]` block, then switches the live controller: Host tears down the gadget first, then the helper unbinds the single dwc2-bound controller, loads the runtime `dwc2` overlay with the matching `dr_mode` from the firmware `overlay_prefix` directory, binds it again, and Gadget runs `octessera-usb-gadget setup`. A live-switch failure exits nonzero after the boot config is already updated, so the next boot applies the role. The gadget service rebuilds the gadget from the saved System file; while an SD2 transfer is active the app skips the USB step, and stopping SD2 rebuilds the gadget instead. Systemd skips gadget setup in Host mode; SD2 start rejects Host before mutation, while SD2 stop remains available to validate active state, tear down mass storage, remount the original SD when required, remove state, and leave the gadget absent. Constructor/provisioning own helper installation and boot reconciliation; deploy-fast and runtime updates do not mutate boot configuration.

## OLED Boot Handoff Boundary

- The final systemd paths on both boards play the same OLED boot sweep, specified in `resources/oled/boot-sweep-v1.json` and described in [Branding assets](../hardware/docs/branding-assets.md#canonical-oled-boot-sweep). It is a source and test contract; check the real panel through the board test procedures.
- First boot is not designed to wait six minutes. Upstream filesystem resize is ordered before the runtime, and six minutes is only the upstream maximum timeout; the normal animated splash covers that work.
  - The root-installed systemd animators on both boards are the only loops and run alongside service loading once their fixed OLED devices are ready. Raspberry explicitly wants and waits for `systemd-udev-settle.service` before opening its GPIO/SPI devices, rather than depending on device units or polling. Either board may stay blank until systemd starts its animator.
  - On both boards the splash writes its first frame before it switches the panel on, so the panel never shows the random contents of its memory after power-on. The Raspberry's panel setup leaves the panel off; its static splash and its sweep each write their first frame and only then switch it on, and `--oled-off-once` never switches it on. The static splash runs the copy of the app in the initramfs, which only a new image replaces (see the reflash rule under [Updater socket](#updater-socket)), so a Raspberry that took this through an update still shows its old static splash until it is reflashed; its sweep is fixed with the update. A development Raspberry can instead rebuild the initramfs its firmware boots with `provision-pi.ps1 -UpdateInitramfs` (see [Pi provisioning](../tools/pi/provision/README.md)).
  - Native startup requests release, waits for the shared OLED lock, adopts the already-initialized display without reset, and stops the animation or persistent handoff status immediately before publishing the acknowledged first normal menu frame.
  - If native ownership has not arrived within the 30-second handoff window, both boards write one static `STARTUP DELAYED` / `PLEASE WAIT` frame and keep polling the same handoff state as the only OLED writer.
  - A matching stop request releases without black/off; only genuine writer errors or termination signals use the black-frame/display-off cleanup. Sleep and shutdown are separate OLED lifecycle paths, not boot-handoff states.
- Native runtime owns the confirmed instrument-menu lifecycle presentation. `Going to sleep`, `Shutting down`, and `Rebooting` are exact native toasts over the shared static `SPLASH_SLEEP_SHUTDOWN` background and existing toaster geometry.
  - Ordinary Reboot and Shutdown share one board-neutral lifecycle; see [Reboot and shutdown lifecycle](#reboot-and-shutdown-lifecycle). Only a failed recovery save holds power back; a running recording that does not finish its file shows a popup for three seconds and is left behind, and a MIDI panic or audio silence that fails, and a last picture that is late or fails, are logged. Power submission failures leave the accepted lifecycle closed and are reported as typed/logged failures.
  - None of this covers arbitrary administrative `systemctl poweroff` or `systemctl reboot` commands.
- Orange runtime failure does not stop or mask NetworkManager, and it does not stop an already-enabled SSH service. Fresh images keep SSH off until setup selects a key or password, and setup enables SSH only for those two modes. Wi-Fi association after a warm reboot is not guaranteed.
- An unconfigured Raspberry image keeps SSH disabled without masking its vendor SSH units, so explicit Raspberry Pi Imager customization can enable it. Imager customization must retain the fixed `pi` username because the Raspberry runtime requires that account; the setup portal's SSH-off choice remains unchanged.
- The board runtime owns `/run/octessera-boot`, including `oled.lock`, `status.json`, and `stop.request`. The lock is exclusive: the animator, native runtime, and lifecycle utilities may not write the OLED concurrently. `status.json` uses the strict phases `animating`, `release_requested`, `released`, `native_owned`, `first_menu_rendered`, and `failed`; the normal path reaches `first_menu_rendered`, while matching failure state remains attachable for recovery.
- First-menu readiness requires an actual OLED write acknowledgement. Every valid Pi audio set includes always-on Jack, and readiness depends on Jack. Optional USB or HDMI mirrors may be absent, waiting, or faulted without blocking or replacing Jack. A snapshot being queued, or a runtime service merely starting, is not readiness.
- Boot source, service, and selected-initramfs changes are constructor-required for both boards.

### Reboot and shutdown lifecycle

Ordinary Reboot and Shutdown share one board-neutral lifecycle. The request holds back further input and follow-up work until the runtime loop takes it and runs these steps in one go: the recovery save must have succeeded (if it failed, no power request is sent and the app keeps running, its recording too); the shutdown picture is shown, notes stop, and a running recording is ended and gets up to ten seconds to finish its file; an autosave still waiting is written to the default patch as at a [stop signal](#stop-signals), with a rolling backup when one is due, and one that fails is logged and holds nothing up; a recording that did not finish shows the popup `RECORDING` / `Couldn't finish the recording. Going ahead anyway.` for three seconds, and its partial file stays for the repair at the next start; the lifecycle independently attempts external MIDI panic and internal audio silence; it then force-publishes the latest terminal snapshot, zeroes the grid and NeoKey LEDs, detaches the OLED handles while keeping its pixels on, and waits up to 750 ms for the render worker to acknowledge that; finally it invokes the board adapter's fixed power path. A MIDI panic or silence that fails, and a last picture that is late or fails, are logged and do not stop the power path. An app restart takes the same steps.

The shutdown screen then stays lit until the very end. Each image installs `/usr/lib/systemd/system-shutdown/octessera-oled-off`, which `systemd-shutdown` runs for `halt`, `poweroff`, and `reboot` (not `kexec`) after every filesystem is unmounted or read-only. It blanks the OLED under `timeout 2`, writes nothing to disk, needs no `/run` state, and never fails the shutdown. Raspberry runs `octessera-pi --oled-off-once`; Orange runs `octessera-orange-oled-logo late-off`, which skips the handoff lock and runtime-user drop because every process is already gone. There is no earlier OLED-off unit. The fault and restore screens keep their own OLED-off.

### Stop signals

Both boards catch SIGINT, SIGTERM, and SIGHUP once the runtime loop starts (`systemctl stop`/`restart`, a system shutdown, or the updater stopping `octessera.service`). The handler only sets a flag; the loop sees it at the top of its next iteration, writes the pending autosave, and a rolling backup that is due, at once instead of after the debounce and two-second coalescing, waits for the store worker to finish its queued writes, and returns so the app exits. The units keep systemd's default stop timeout, which leaves ample room for that write.

### Orange handoff deadline

Orange's boot-loop handoff has a monotonic 30-second deadline that begins immediately after `handoff.start()`, before OLED initialization or adoption. At the deadline it writes the static `STARTUP DELAYED` / `PLEASE WAIT` frame once and keeps polling; matching stop requests release without black/off. Genuine errors or termination signals attempt an exact 32768-byte black RGB565 frame, then display-off `0xAE` independently, close once, and publish one attachable `failed` state. A failed handoff keeps the current boot ID and matching valid request ID so native recovery can attach it. Signal handlers only set a flag and do no I/O.

### Hardware fault mode

Hardware fault mode is shared by both boards and has one runtime renderer. A failed Grid, Keys, encoder, Seesaw INT or Seesaw startup (plus I2C init on Raspberry), or any audio startup failure, attaches the OLED from the animator through the normal native attach (Orange's attach also clears any startup fatal), and flashes one fault frame. The screen is switched on at full contrast for 10 s, then switched off again so a fault left overnight does not burn in; any encoder turn or press shows it for another 10 s. Fault mode reuses encoders the runtime already opened and opens them itself otherwise; if they cannot be opened, the screen stays on. On the Raspberry, a hardware fault also logs the Seesaw bus SDA and SCL levels and appends them, with the failing parts, to `i2c-fault-lines.log` beside the store (last 20 entries), because the journal does not survive the power cycle a stuck bus needs. Hardware failures show `HARDWARE FAULT` with every failing part (or `Several parts`): `not responding` and `Unplug power and plug it back in.` for I2C timeouts, because a warm reboot does not reset the Seesaw boards; otherwise `not found` with only the physical checks that exist for the named parts (grid cable, NeoKey socket, screen socket; the encoders are soldered, so none). When the grid failed, fault mode first lights each NeoTrellis board on its own (setup without the shared reset, then one solid color at 1/6 brightness): upper left `0x2E` blue, upper right `0x2F` white, lower left `0x30` magenta, lower right `0x31` green as seen from the play surface, the Hardware Test corner colors. A board that does not answer stays dark and is logged; if one or two stay dark, the screen names them as `Grid board`/`Grid boards` plus `<position> 0x<address>` lines, otherwise it keeps `Grid`. While playing, the shared Seesaw health monitor treats 5 s without a successful grid and key scan as a hardware fault on both boards: the runtime loop writes the exit save and exits with status 1, and the restart enters this mode. Hardware failures keep the service alive until a power cycle. Audio failures show `AUDIO NOT READY` / `Retrying...` / `If this stays for a few minutes, power-cycle the device.` and exit non-zero after 30 s so `octessera.service` restarts and retries, which heals an ALSA device still held by the previous instance or a late codec: the PCM5102 has no control interface, so these are driver or configuration problems, never a detected missing part. Orange restores the default SIGINT/SIGTERM/SIGHUP handlers first, so stopping the service ends fault mode at once, as on Raspberry. Detailed causes stay in the `octessera.service` journal (`journalctl -u octessera.service --no-pager`).

### Orange startup fatal

Orange startup-fatal presentation for the remaining failures is adapter-owned and fixed: `OLED NOT READY` or generic `STARTUP FAILED`. The splash remains the OLED writer for these. A fatal frame is bright initially, redraws once at a dim but readable level after 60 seconds if unchanged, and becomes bright again with a changed code. Raspberry does not consume the Orange fatal state.

### OLED orientation

Normal Raspberry and Orange output apply their board-specific clockwise RGB565 framebuffer transform (`source (x, y) -> transmitted (127 - y, x)`) in the HAL before writing accepted native RGB565BE bytes. Orange uses a reusable 32 KiB transform buffer, preserves RGB565 byte pairs, and keeps SSD1351 remap `0x74`. The Python splash is a separate renderer with the same physical orientation; its SSD1351 command byte is sent with D/C low and command data with D/C high, matching the Rust transport framing.

### HDMI terminal and grid

HDMI `Terminal` leaves Linux in control of `/dev/tty1`; native grid output takes a native VT lease around `/dev/fb0` and restores text on release. It does not force a connector or start/use a display server. A missing framebuffer or transient open, geometry, or write failure is nonfatal and retried. During boot handoff the splash is an observer until `first_menu_rendered`; a native startup fatal condition lets it reclaim OLED presentation for the typed fatal frame. These are source contracts; hardware display behavior is exercised separately.

### Initramfs frame

Raspberry's selected initramfs writes one clean logo+wordmark frame and does not sweep, loop, publish a marker, or adopt the OLED. Its root-installed systemd service remains the sole animator and runs concurrently with service loading; Orange's selected initramfs likewise writes one static RGB565 frame with its fixed Python closure, while its root-installed renderer, lifecycle modules, assets, and `octessera-orange-boot-splash.service` remain the only loop. These are adapter differences around one shared handoff contract.

## Dependency Rules

- UI may import type contracts and render snapshots only.
- UI must not call native core, transport, audio, MIDI, or storage bridges directly.
- Runtime may import native core and output/input adapters.
- Core crates must stay platform-agnostic.
- `crates/platform-core` and `crates/playback-runtime` must not depend on Tauri, HAL, Pi hardware crates, storage implementations, or host filesystem/sample-browser adapters.
- Platform adapters must not create independent musical audio sinks that bypass the realtime engine mixer.

## Data Flow

1. UI interaction -> `DeviceInput`
2. Runtime receives input -> native `platform-core` transition through `NativeRunner`
3. `NativeRunner` publishes typed runtime-config changes -> `PlaybackRuntime` updates transport/MIDI scheduling state
4. Rust runtime advances transport pulses -> native behavior/menu processing
5. Runtime publishes snapshot -> UI render (OLED + NeoKey LEDs)
6. Runtime publishes musical events/audio commands/platform effects -> host adapters (audio/MIDI/storage)

## Shared Runtime Contract

- The shared Pi/desktop playback seam is defined by `crates/playback-runtime/src/protocol.rs` and mirrored by the UI/device contract types where needed.
- Host -> runner messages are limited to `device_input`, `transport_pulse_step`, split MIDI realtime wire messages (`midi_realtime_clock`, `midi_realtime_start`, `midi_realtime_continue`, `midi_realtime_stop`), `midi_control_change`, and `runtime_result`.
- Runner -> host messages include `snapshot`, optional `oled_frame`, `platform_effects`, `musical_events`, `midi_events`, `audio_commands`, and `runtime_status`. Every `snapshot` leaving `PlaybackRuntime` carries a positive OLED revision. `oled_frame` is changed-frame-only and precedes its matching snapshot; Raspberry and Orange pair accepted native frame bytes to normal snapshot publication or retained-last-good bytes during a typed cache fault; desktop remains a separate native consumer.
- `transport_pulse_step` is the deterministic PPQN advancement boundary; hosts must not substitute wall-clock timer semantics above this seam.
- External MIDI realtime (`clock`, `start`, `continue`, `stop`) remains explicit at the boundary and is not inferred from UI/runtime scheduling code. Desktop MIDI input is routed natively from the host adapter into the runtime worker; UI code must not observe raw MIDI bytes for display or transport state.
- Incoming Control Change messages (`0xB0`-`0xBF`), pitch bend, channel pressure and notes are the other MIDI input that passes the host filters. Hosts handle the realtime bytes of a drain as they come and send one `midi_control_change` per channel and controller with its latest value (`MidiControlChangeBatch`; bend and pressure ride it as controllers 128 and 129), so a knob sweep cannot crowd out clock pulses; a note or All Notes Off first sends the CCs that arrived before it, so CCs and keys keep their arrival order.
- `runtime_result` carries host-side outcomes for storage, MIDI port enumeration/selection, sample-browser operations, device-update status, and asynchronously identified sanitized system-info requests back into the shared runner.
- `SystemInfoRequest` is a typed platform request; adapters return typed `SystemInfoResult` or identified `SystemInfoError` values. The native runner owns loading/error/unavailable presentation, row formatting, clipping, scrolling, and dismissal. Desktop UI renders only the resulting snapshot/OLED frame.
- `NativeRunner` may emit an internal typed runtime-config change during dispatch; `PlaybackRuntime` consumes it before returning presented host messages. It is not a host adapter responsibility and is never reconstructed from snapshot fields.
- Central modulation processing is the single native path for held tick/XY sources and global LFO output. See [Modulation processing](#modulation-processing).
- Background audio preparation returns identified typed success/failure results through `runtime_result`; prep failures retain the last good runtime/audio state.
- Sample-bank preparation is atomic on both hosts, and sample preview resolution/decoding runs on the audio-prep worker. See [Sample preparation](#sample-preparation).
- Audio preparation treats superseded revisions as cancellation: no stale-prep fault is returned or latched. Both hosts coalesce the same way: a full config drops the owner requests queued before it, and owners and the latest preview queued while one prepares run afterwards in queue order. While a full config prepares, the worker holds at most 32 waiting requests; one more is dropped and reported as `audio preparation queue capacity exceeded`. A preview pressed while the queue is full waits beside it and runs at the worker's next pass; if the worker empties the queue between the failed send and that store, the preview waits for the next request. Both hosts accept this small race, because closing it would add a periodic wake to the Pi prep thread.
- Identified asynchronous results retain their request ID/revision through the runner round trip; `PlaybackRuntime` observes each result once and clears only the matching fault.
- Emission and persistence faults clear only after the corresponding native emission or identified save/recovery acknowledgement succeeds. Native save confirmation/toast feedback is emitted after that acknowledgement, not when a save request is queued.
- Save and load rules (two documents, System vs patch ownership, autosave, confirmed loads) live in [`menu-and-controls-spec.md`](menu-and-controls-spec.md#save-and-load).
- Every patch load (named preset, default patch, Factory Patch, Empty Patch, the patches of a
  Restore or transfer bundle) goes through one function, `prepare_patch_payload` in
  `native_runner/local_patch_document.rs`: the System document of the runner's own config plus
  the loaded patch document whole, composed by `compose_system_patch_documents` after
  `with_added_keys`/`without_retired_keys`. The hosts admit a preset or default patch, and Pi
  store-fault recovery picks a loadable patch, by calling that same composition directly.
- The load's candidate is a fresh runner seeded with that System only, never with the live patch.
  `compose_system_patch_documents` refuses a patch that leaves out a key a fresh patch holds
  (`the patch leaves out <path>`, `native_runner/patch_completeness.rs`): each array item must
  hold what a fresh item holds, and the arrays a fresh patch keeps empty (Play FX stamps, Fader
  tiles, sample and drum assignments) take their item from the shipped factory config. Exempt are
  a layer's behavior settings blocks (`build.<behavior>`) and `build.savedState`, the blocks of
  the effects an FX slot or the Play FX editor is not playing, a Play FX stamp's `params`, the Step Rate of a layer whose behavior is `none`, and the inside
  of action and binding objects, matched by key name (`action`, `shiftAction`, `pressAction`,
  `target`, `shiftTarget`), whose shape depends on their kind and which the config schema
  validates. A full-config apply checks its patch half the same way.
- A patch load stops playback as Stop does, with one MIDI panic, which is what ends the external
  notes; it ends every held gesture, Play FX, mute and Transpose, drops
  the assign mode and the sample browser, replaces the patch whole and never changes System
  settings. A patch carrying a System setting is refused
  (`a patch can't carry the System setting <key>`).
- A full-config apply (`prepare_config_payload`) takes the complete config whole on a fresh
  candidate too and keeps the transport and held gestures; only for full configs, a missing
  instrument block takes its default (`default_missing_instrument_blocks_in_full_config`). For
  patch documents, `with_added_keys` is the one place that completes a document saved before a
  key existed. Backup export writes each preset as saved, upgraded the same way; a Restore also
  brings back the System preferences it saved.
- Stop-and-silence recovery independently attempts runner transport stop, internal instrument silence, and external MIDI panic on both hosts; the silence also ends a sounding sample preview, so the runner ends its preview mark too.
- `snapshot` is the runtime display/input-facing state payload; `musical_events`, `pad_events`, `midi_events`, `platform_effects`, and `audio_commands` are the resolved outputs that Rust schedules or dispatches.
- `oled_frame` carries a positive revisioned 128×128 `rgb565be` Base64 payload on the JSON bridge. See [OLED frame payload](#oled-frame-payload).

### Modulation processing

Central modulation processing is the single native path for held tick/XY sources and global LFO output: behavior ticks and active XY captures update held sources, global LFOs advance only at 24 PPQN, and the process sums persistent, held, and LFO contributions, clamps once, and applies once per target endpoint. An active LFO step processes only dirty LFO endpoints plus other contributors sharing those keys; unrelated held grid/XY sources are retained without being resolved, reapplied, or cloned. Ordinary menu/Aux base edits rebase and recompose only the edited key/endpoint, preserving held sources so clearing a source restores the new base; changed persistent targets from one tick share one revision and delayed autosave request. Config/patch transactions reset candidate modulation state, install every persistent owner, then resample active XY so its captured base is the loaded owner value. Every LFO phase advances and wraps while playing, also while the LFO is off or at depth zero, so a re-enabled LFO stays in phrase; only enabled targeted LFOs trigger modulation work; XY Glide (`smoothingMs`) is the separate native monotonic-elapsed-time path for mapped normalized axes and does not move into desktop TypeScript or realtime-engine code.

The menu follows sources outside the step. A pulse, a clock byte, a note or CC in, a glide of the XY pad and a press of a layer's tile only note the values and rows a source changed (`native_runner/menu_catch_up.rs`); the menu takes them before the next frame is drawn, the next input is handled, or a patch or result is applied. Until then the boards' wait between steps takes the next frame as due at its next tick, without looking at the selected row. Nothing on that path reads the menu tree: a target's curve and range come from its key, its binding and the current settings. Changes from the menu, Aux turns and Faders presses show at once.

### Sample preparation

Sample-bank preparation is atomic on both hosts: every configured sample path must resolve and decode before a new bank is queued; unresolved or undecodable samples return typed `sample` failures and leave the previous banks and signatures in place. Sample preview resolution/decoding runs on the audio-prep worker, never on the runtime or host-adapter thread, and reports success only after the prepared preview reaches the audio queue.

### OLED frame payload

`oled_frame` carries a positive revisioned 128×128 `rgb565be` Base64 payload on the JSON bridge; typed native pixels remain immutable bytes before serialization. The desktop worker sends all runtime output, the answers to UI input included, as one ordered event stream, so the UI shows each frame as it arrives; it validates dimensions, format, Base64 and exact byte length, and keeps the last good frame, with a notice, when one is malformed. Raspberry and Orange adapter caches stage candidates and promote only on matching snapshot references, validate dimensions, format, Base64, exact byte length, revision idempotency/conflicts, and expose sticky typed cache faults. Same-revision byte conflicts remove candidates or poison accepted revisions until a strictly newer valid snapshot matches. Raspberry and Orange normal OLED publication consumes accepted native bytes with no semantic renderer fallback; before acceptance they publish explicit black, and after acceptance they retain last-good bytes rather than black on a bad reference.

## Audio Routing Contract

- The shared runtime audio rate is 44.1 kHz.
- Internal Synth, FM, Plucked, Drum, and Sampler instruments must enter the realtime engine before audio output (on the boards through `AudioService`).
- Instrument `Route=direct` bypasses FX bus processing and pans directly into the main mix.
- Instrument `Route=fx_bus_n` enters the selected FX bus, runs its slot FX in order, then pans into the main mix.
- MIDI instruments emit external MIDI/control data and are not an internal audio source unless an audio return path is explicitly added.
- MIDI-only instrument notes and CCs use the `midi_events` path and must not call host internal-audio musical event handling.
- `PlaybackRuntime` copies internal instruments' notes to MIDI out only for the channels in `RuntimeConfig::midi_out_internal_channels`. See [MIDI copies of internal notes](#midi-copies-of-internal-notes).
- `PlaybackRuntime` remembers, per channel and key, when it last put a note-on of its own on MIDI out (layer notes, Keys presses, Send MIDI copies), and drops any incoming MIDI In note-on on that channel and key within 250 ms of it as that device's echo, before it reaches the runner. It keeps the last 64 note-ons a MIDI In note played at once apart, with the key that played each, and drops one identical incoming note-on (velocity included) as its echo until 250 ms after that note went out, or, once that key's key-up has come in, until 20 ms after. Such a note-on is any the reply to that MIDI In note sends at once, whatever its note, channel and velocity: a MIDI Inst. or MIDI Drum part or a Send MIDI `All` copy. Note-offs are never dropped; an incoming note-off marks the note-ons its key played as released, so a player's repeated key plays once those 20 ms have passed. Control Changes, pitch bends and channel pressure it sent are guarded by value: an incoming one on the same channel and controller with a value it just sent is dropped as the echo, any other value passes.
- MIDI Drum slots are routed by the runner straight to the `midi_events` path: a Link note-on on an assigned pad becomes that pad's note and velocity on the slot's channel, with a timed note-off.
- Sample browser preview is musical audio and must route through the selected instrument slot, pan, volume, FX bus, and master output path.
- The default sample library is the `samples/` folder of WAV files; builds copy it as-is, and there is no sample manifest. Pi and desktop audio preparation leave a missing, undecodable or too-long sample's slot empty and report the affected paths with `RuntimeStoreResult::SamplesMissing`; the runtime owns the resulting `N/A-` slots and the `Samples missing` popup.
- Raspberry, Orange, and desktop audio recording tap the canonical final stereo mix once; recording ingress carries absolute session audio-frame offsets and never performs filesystem I/O in an audio callback.
- Runtime audio config commands carry `sound.voiceStealingMode`; host adapters forward it to the realtime audio policy.
- Raspberry and Orange startup read `runtimeConfig.sound.optimizeFor` as the authoritative local DSP mode. See [Perf. Mode buffers](#perf-mode-buffers).
- Snapshots carry the grid and NeoKey colors unscaled, and each host applies the brightness and the Dim Timer as it draws them: `gridBrightness` in `apps/pi-zero/src/render/native_leds.rs` and `apps/desktop/src/ui/gridLedColor.ts`, two copies of one rule in two languages. Recordings, on the boards and the desktop, take the unscaled colors on purpose, so a take shows the lights at full brightness whatever Grid Bright, Button Bright and the Dim Timer say. `displayBrightness` leaves native OLED frame bytes at full intensity and picks SSD1351 master contrast step `value - 1` through `oled_frame::oled_master_contrast_step`, which the Pi render worker sends and the desktop OLED view emulates; `buttonBrightness` is applied by desktop and Pi only to the native unscaled `neoKeyLeds` values with the shared basis-point dim rule.

### MIDI copies of internal notes

`PlaybackRuntime` copies internal instruments' notes to MIDI out only for the channels in `RuntimeConfig::midi_out_internal_channels`: every unmuted slot under System > MIDI > Send MIDI `all`, none under `midi`. Their CCs and the slot's bend (as its share of the slot's Bend Range, 14 bits) go out only for those copied channels too, and a channel that stops being copied gets its bend back at center. The engine-only controllers never reach MIDI out: the slot bend pair (128/129), the mirror pair the runtime copies from (133/134) and the forget-filter message (135). It remembers the held copies and sends their note-offs when their channel stops being copied (Send MIDI switch or Play Mix mute). A MIDI Inst strike on a key a held copy sounds takes the key over, so the internal note's release sends no note-off. Drum and Sampler `PadHit`s carry the GM note the runner picked (`midi_note`), and the runtime copies a hit as a fixed 100 ms note. A pad let go is an event of its own (`PadEvent::Release`), never a hit at velocity 0. A note-on at velocity 0 is that note's note-off and starts nothing, as in MIDI: `PlaybackRuntime` makes it one as it takes the runner's events, so neither its lists of sounding notes nor the hosts, the engine or MIDI out ever see one.

### Perf. Mode buffers

Raspberry and Orange startup read `runtimeConfig.sound.optimizeFor` as the authoritative local DSP mode. Raspberry Latency constructs the inline Jack path with output 256, ALSA period 64, internal block 128, and zero lookahead; Raspberry Capacity constructs the routing-tree Jack path with output 256, ALSA period 64, internal block 256, and 256-frame lookahead. Orange Latency constructs the inline Jack path with output 128, ALSA period 32, internal block 32, and zero lookahead; Orange Capacity requires Jack and constructs the routing-tree Jack path with output 256, ALSA period 64, internal block 128, and 128-frame lookahead. Desktop remains inline.

The same board profile (`apps/pi-zero/src/audio/audio_output/audio_profile.rs`) gives the engine its Auto start loads (`AutoStartLoads`) for the engine's lifetime: the render loads where CPU Guard Weak, Medium and Strong (`auto-soft`, `auto-balanced`, `auto-hard`) start shedding, Raspberry Latency 0.76, 0.66 and 0.62, Orange Latency 0.86, 0.76 and 0.72, Capacity on both 0.70, 0.60 and 0.56. The desktop always renders inline and takes the Orange's Latency start loads (`DESKTOP_AUTO_START_LOADS` in `apps/desktop/src-tauri/src/runtime_worker/config.rs`); the board-only DSP profile takes the board's Latency start loads. The headless desktop session (`apps/desktop/src-tauri/src/headless.rs`, the e2e scenarios) renders faster than real time and calls `EngineSource::set_renders_offline`, so a block's wall-clock time never reaches its CPU Guard and two takes of one scenario stay sample-identical however busy the machine is. A voice plays only if it passes two layers of limits: its slot's Max Voices (`instruments.N.maxVoices`, 1..64, default 8, carried in the slot's `VoicingConfig`), then CPU Guard's device budget over both pools together (Max 32 or Max 64 fixed; Auto as many as the load allows; Off the pool). The engine's synth and sample lane pools, `synthVoiceLaneCapacity` and `sampleVoiceLaneCapacity` (256 each) from `resources/platform-capabilities.json`, are the last limit. Auto's budget (`AutoVoiceBudget` in `crates/realtime-engine/src/synth/engine/auto_voice_budget.rs`) follows the load once per rendered block, from `set_runtime_load_ratio`: when the larger of the lower of the last two blocks' own loads (so a single slow block usually cuts little or nothing, though the smoothed load can still move by about 0.1 to 0.17 on one clamped block) and the smoothed load (in Capacity the workers' utilization averaged over about 250 ms, so there is no faster per-quantum load cut) is above the start load it drops at once to the voices sounding when the load went over times start over load, never below 8, and holds half a second before cutting again on a load that no longer rises; it grows back a sixteenth every quarter second once the smoothed load is 0.08 under the start, a growth step holding back only the next growth step. A lowered budget fades the quietest excess on the next block in Latency; in Capacity, where the voices sit in the worker banks, the engine flags the overrun and the routing tree's next controls window (`render_routing_tree_persistent_block`) fades it, so it starts on the next quantum the workers render. Each steal recounts only its own instrument's voices, so a deep cut stays one pass over that instrument per steal. If the FX alone keep the load above the start, the budget stays at its floor of 8.

Auto also reacts to misses. An output underrun (on a board, in either Perf. Mode: the vendored cpal ALSA worker reports each output xrun it recovers on a stream opened through `alsa_exact_output_device`, from a failed write or from the poll, as `StreamError::OutputUnderrun` through the stream's error callback instead of recovering silently, while streams on the default or enumerated devices still recover silently; `OutputUnderruns` in `apps/pi-zero/src/audio/audio_output/output_underrun.rs` counts it there and the engine stream's next data callback passes it on through `EngineSource::begin_output_callback`, at most once per callback, and drops it when CPU Guard forgot what it learned since the late callback began (a patch load that changes the audio or a CPU Guard change, counted in `AutoVoiceBudget::restarts`), so the old sound's dropout neither cuts nor teaches the new one; a mirror stream's underruns are counted for the log only) or a missed render quantum (Capacity's routing tree) reaches `note_audio_miss` in `voice_budget.rs`, which counts as an overload in every Auto mode at any load. The budget cuts at once to 7/8 of the voices sounding (at least 2 fewer, never under 8); a second miss within 0.5 s of a miss cut only teaches. A miss whose settled load is within 0.15 of the mode's start also lowers the engine's start load. The first such miss since the learned start was forgotten, and every miss that follows it within 0.5 s of the one before, so that one long stall of misses counts as one moment, lowers it by 0.06 at most (to the higher of its settled load and the mode's start, minus 0.06, never above the mode's start), so one stray miss or one long stall costs little; once 0.5 s pass without a miss, that moment is over, and each later miss, even one within 0.5 s of another, lowers it to the settled load at the miss minus 0.06 (never under 0.40, never above the mode's start, and never above what an earlier miss taught); one further under cuts but leaves the start load. The learned start does not creep back: it is a load, so an edit that makes the patch lighter lets more voices through under it. It is not saved: a patch or config load that changes the audio (the runner counts them in `NativeAudioConfigRevisions.patch_loads`, and the full audio config carries the count as `patchLoad`, so an edit's full config keeps it), a CPU Guard change (which keeps the patch load, so the next edit does not forget what the new mode learns) and a Perf. Mode change (a new engine) forget it. Max 32, Max 64 and Off cut nothing for a miss but still count it. The desktop has no device underrun signal: it opens the default output through rodio's `OutputStream::try_default`, and the vendored cpal reports `OutputUnderrun` only for exact output PCMs, so on Linux it keeps cpal's silent xrun recovery and rodio's default error callback prints nothing per xrun; it also runs the inline path, so it has no missed quanta either: no miss reaches its CPU Guard, which follows the load alone, and the desktop never opens the `Audio Overload` popup. The Pi's runtime loop logs, once per load-status drain that found new ones, `audio output underruns: <new> new, <total> since start; mirror <new> new, <total> since start`, the mirror counts being the USB/HDMI mirror stream's xruns, which never reach CPU Guard: one line can cover several underruns, and it is logged in every CPU Guard mode, whether or not CPU Guard cut for it.

The signal path: the engine counts underruns and missed quanta in `AudioLoadStatus.audio_misses`, in every CPU Guard mode, from 0 with a new engine; the board or desktop adapter passes the count on in `playback_runtime::RuntimePresentationMetrics`, and the runtime hands one miss to the native runner, which opens the `Audio Overload` popup once per re-arm. A patch load, a CPU Guard change and a Perf. Mode change re-arm it, from the menu or from a System load or restore that changes CPU Guard or Perf. Mode; the runtime takes the re-arm after every dispatch to the runner and on every advance. A re-arm starts a quiet period of about `AUDIO_OVERLOAD_QUIET_PERIOD` (2 s, in `runtime/oled.rs`), timed by the `now` the audio statuses arrive with and starting at the first one after the re-arm: no miss in it opens the popup, and the first status past its end (so up to one status interval more) counts from the misses seen before it. The change itself can make the first callbacks after it late (a stall that held the load back also delays the audio after it), so no attribution to the old or new sound can tell those dropouts apart; the quiet period drops them all. A start-up that loads a saved patch, as a board's default patch does through the normal load path (`apply_payload.rs`), re-arms like any load and so gets the quiet period too; only a start without a patch load has none, so its first miss opens the popup. A count that falls (a new engine) starts from 0 again; a new engine whose first report already equals the old engine's count is not seen as a fall, so its misses up to that count do not open the popup; that rare case is accepted. Once a miss has reached the runner, the runtime sends no more until the next re-arm. A re-arm also removes an `Audio Overload` notice still queued and closes one still up: on a board the runtime loop services the audio status before it drains host messages, so a miss and a load that both came during one stall reach the runner in the same runtime turn, the miss first, and that popup was about the old sound. The popup is a scrollable notice like `Loaded leniently`; the texts are in [System](menu-tree/system.md#audio).

## Grid Coordinate Contract

- Core logic uses a world-space grid origin at lower-left: `(0,0)` is bottom-left, `y` increases upward.
- UI/hardware-facing layers may use screen-space coordinates (top-left origin), but conversion is only allowed at boundaries.
- `platform-core` owns the fixed 8×8 pure logical row-major and logical/display projection helpers. `playback-runtime` delegates its existing display-index API to those helpers.
- `packages/device-contracts/src/gridDomain.ts` is the deliberate TypeScript boundary mirror for desktop input/rendering; it is checked against the exhaustive `resources/grid-projection-v1.json` fixture.
- The HAL keeps fixed NeoTrellis quadrant/key wiring separate from the native projection owner. Its four-device addresses, physical key ordering, and GRB output are adapter facts, not generic geometry.
- In code, grid coordinate conversion must go through these centralized boundary helpers rather than ad-hoc math; the checked fixture is verification data, not a runtime table.
