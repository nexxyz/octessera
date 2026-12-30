# System Menu Tree

Part of the authoritative menu/control spec; see [`../menu-tree-spec.md`](../menu-tree-spec.md) for
the index and notation. System holds device-local settings and the instrument's housekeeping
actions. Persistence rules shared with the rest of the menu (when System edits save, what a patch
load keeps) are in [Save and Load](../menu-and-controls-spec.md#save-and-load).

## Tree

```
System
├── Presets (group)
│   ├── Load (group)                     ← one confirmed load action per preset, or (none), which refreshes the list
│   ├── Save: (action)                   ← overwrites the loaded preset
│   ├── Save As (group)
│   │   ├── Name: (text, max 32)
│   │   └── Save: (action)
│   ├── Rename (group)                   ← one pick action per preset, or (none); after a pick, New Name (text, max 32) and Apply follow
│   ├── Delete (group)                   ← one action per preset, or (none)
│   └── Refresh List: (action)
├── Saves (group)
│   ├── Auto Save: [on | off]            default off
│   ├── Backups: [on | off]              default on
│   ├── Save Default: (action)
│   ├── Load Default: (action)
│   ├── Save System: (action)
│   └── Load System: (action)
├── Recording (group)
│   └── Max Time: [1..120] min  default 10   ← takes start and stop in Play > Recording
├── Controls (group)
│   ├── Auto Map: [on | off]
│   ├── Aux Prio.: [Manual | Auto]       ← while Auto Map is on; default Manual
│   ├── Auto Hints: [on | off]           default on
│   └── Manual Hints: [on | off]         default on
├── Audio (group)
│   ├── Master Vol: [0..100] step 1          shown with %
│   ├── Audio Out (group)                ← desktop; System Default, then one action per output of the computer
│   ├── USB Audio: [on | off]            ← Raspberry and Orange; hidden on the Raspberry at USB Gear; applies live
│   ├── HDMI Audio: [on | off]           ← Raspberry and Orange; applies live
│   ├── Perf. Mode: [latency | capacity] ← Raspberry and Orange; shown as Lat | Cap; restart-sensitive
│   ├── CPU Guard: [fixed32 | fixed64 | auto-soft | auto-balanced | auto-hard | none]  ← shown as Max 32 | Max 64 | Weak | Medium | Strong | Off
│   └── Engine (group)
│       ├── CPU Warn: [70 | 75 | 80 | 85 | 90 | 95]  default 85
│       └── Bus Idle: [exact | -140 | -120 | -100 | -80]  ← exact shown as Exact;  default -120
├── MIDI (group)
│   ├── MIDI Active: [on | off]
│   ├── Send MIDI: [midi | all]          ← shown as MIDI | All; default midi
│   ├── Notes In: [on | off]             default on
│   ├── Notes Thru: [on | off]           ← while Notes In is on; default off
│   ├── In Transp.: [on | off]           ← while Notes In is on; default off; saved as midi.notesInTranspose
│   ├── MIDI To: [Computer | MIDI Gear] ← Orange; Raspberry at USB To Computer reads [Computer | Off]; one side owns both MIDI directions; applies live
│   ├── MIDI Gear (group)                ← desktop, Orange at MIDI To MIDI Gear, and Raspberry at USB To USB Gear
│   │   ├── MIDI Out (group)             ← Disconnect, then one action per detected output port
│   │   └── MIDI In (group)              ← Disconnect, then one action per detected input port
│   └── Sync / Clock (group)
│       ├── Sync: [internal | external]    ← shown as Internal | External; External follows incoming MIDI Clock
│       ├── Clock Out: [on | off]        ← the clock alone is continuous (also stopped or paused) while Sync is internal and MIDI is on; Start/Stop/Continue go out under internal Sync with MIDI on, Clock Out or not
│       └── Follow S/S: [on | off]       ← off ignores MIDI Start/Continue/Stop under either Sync
├── Connections (group)                ← Raspberry and Orange
│   ├── Wi-Fi (group)
│   │   ├── Wi-Fi: [on | off]            default on
│   │   └── Setup Portal: (action)       ← confirm Open Wi-Fi Setup; stops as Stop does, cutting every sound
│   ├── Bluetooth (group)
│   │   ├── Bluetooth: [on | off]        default off
│   │   ├── Audio Out: [on | off]        ← while Bluetooth is on; default off
│   │   ├── Devices (group)              ← while Bluetooth is on; one connect/disconnect action per paired device
│   │   ├── Pair New (group)             ← while Bluetooth is on; searches while open; one pair action per found device, then Searching... or Search Again
│   │   └── Forget (group)               ← while Bluetooth is on; one forget action per paired device
│   ├── SD Card 2 (group)                ← Raspberry and Orange
│   │   ├── Start Transfer: (action)     ← hidden on the Raspberry at USB Gear
│   │   └── Stop Transfer: (action)
│   └── USB To: [Computer | USB Gear] ← Raspberry only; applies live
├── Display (group)
│   ├── Ghost Tiles: [on | off]
│   ├── Num Style: [bar | numbers]       ← shown as Bar | Numbers; default bar
│   ├── Main Font: [Octessera | Original]   default Octessera; menu rows and toast (m5x7)
│   ├── Small Font: [Octessera | Original]  default Octessera; breadcrumb and footer hints (Tom Thumb)
│   ├── Home Visual: [none | scope | spectrum | waterfall]  ← shown Title Case; default scope; the home page's signal band
│   ├── View on Back: [on | off]         default on; Back on the home page opens the performance view
│   ├── View at Boot: [on | off]         default off; startup ends in the performance view
│   ├── Dim Timer: [0..600] step 10 s
│   ├── OLED Sleep: [0..600] step 10 s
│   ├── OLED Bright: [1..16] step 1      default 12 (desktop 16); one SSD1351 contrast step each
│   ├── Grid Bright: [10..100] step 5      default 20 (desktop 100); above 20 can cause flicker
│   ├── Button Bright: [10..100] step 5
│   └── HDMI Video (group)               ← Raspberry and Orange
│       ├── Mode: [Terminal | Live Grid | Plain Grid | Behavior | Cycle]   ← stored as terminal, live-grid, plain-grid, active-behavior, cycle-behaviors
│       ├── Bars per Cycle: [1..64]      ← Cycle only
│       └── Grid Lines: [on | off]       ← every Mode but Terminal
├── Live Show Mode (group)               ← Raspberry and Orange
│   ├── Start 48h: (action)              ← confirm, then Wi-Fi off and housekeeping postponed for 48 h
│   └── End: (action)
├── Maintenance (group)
│   ├── Updates (group)
│   │   ├── Check: (action)
│   │   ├── Apply: (action)              ← Raspberry and Orange
│   │   └── Rollback: (action)           ← Raspberry and Orange
│   ├── Backup / Restore: (action)       ← Raspberry and Orange
│   ├── Saved Copies (group)             ← Recovery Copy, then backups newest first as `Bak MM-DD HH:MM:SS` (UTC save time; `MM-DD HH:MM:SS #n` for a later one of the same second), then Refresh List
│   ├── Hardware Test: (action)
│   ├── Reset (group)
│   │   ├── Empty Patch: (action)
│   │   ├── Factory Patch: (action)
│   │   └── Factory System: (action)       ← device settings back to factory, then Restart?
│   └── Sys. Info: (action)
├── Panic: (action)                    ← CC 120/121/123 on every MIDI channel; sends no MIDI Stop
├── Basic Help: (action)
├── Reboot: (action)
└── Shutdown: (action)
```

Ordering exceptions to the parameters-before-actions rule are listed in
[Menu Structure](../menu-and-controls-spec.md#menu-structure).

## Resolved per platform

System children after conditional menu rows are resolved:

```
Desktop:
Presets, Saves, Recording, Controls, Audio, MIDI, Display,
Maintenance, Panic, Basic Help, Reboot, Shutdown

Orange and Raspberry:
Presets, Saves, Recording, Controls, Audio, MIDI, Connections, Display,
Live Show Mode, Maintenance, Panic, Basic Help, Reboot, Shutdown
```

Conditional branches:

```
Desktop
  Audio: Master Vol; Audio Out; CPU Guard; Engine (CPU Warn, Bus Idle)
  MIDI: MIDI Active; Send MIDI; Notes In; Notes Thru; In Transp.; MIDI Gear (MIDI Out, MIDI In); Sync / Clock
  Display: Ghost Tiles … Button Bright; no HDMI Video

Orange
  Audio: Master Vol; USB Audio; HDMI Audio; Perf. Mode; CPU Guard; Engine (CPU Warn, Bus Idle)
  MIDI: MIDI Active; Send MIDI; Notes In; Notes Thru; In Transp.; MIDI To (Computer, MIDI Gear); MIDI Gear (MIDI Out, MIDI In) while MIDI To is MIDI Gear; Sync / Clock
  Connections: Wi-Fi (Wi-Fi, Setup Portal); Bluetooth; SD Card 2 (Start Transfer, Stop Transfer)
  Display: Ghost Tiles … Button Bright; HDMI Video (Mode; Bars per Cycle when cycle-behaviors; Grid Lines except in terminal)

Raspberry, USB To: Computer
  Audio: Master Vol; USB Audio; HDMI Audio; Perf. Mode; CPU Guard; Engine (CPU Warn, Bus Idle)
  MIDI: MIDI Active; Send MIDI; Notes In; Notes Thru; In Transp.; MIDI To (Computer, Off); Sync / Clock
  Connections: Wi-Fi (Wi-Fi, Setup Portal); Bluetooth; SD Card 2 (Start Transfer, Stop Transfer); USB To
  Display: Ghost Tiles … Button Bright; HDMI Video

Raspberry, USB To: USB Gear
  Audio: Master Vol; HDMI Audio; Perf. Mode; CPU Guard; Engine (CPU Warn, Bus Idle)
  MIDI: MIDI Active; Send MIDI; Notes In; Notes Thru; In Transp.; MIDI Gear (MIDI Out, MIDI In); Sync / Clock
  Connections: Wi-Fi (Wi-Fi, Setup Portal); Bluetooth; SD Card 2 (Stop Transfer); USB To
  Display: Ghost Tiles … Button Bright; HDMI Video

Raspberry and Orange
  Maintenance: Updates (Check, Apply, Rollback); Backup / Restore; Saved Copies; Hardware Test; Reset (Empty Patch, Factory Patch, Factory System); Sys. Info

Desktop
  Maintenance: Updates (Check); Saved Copies; Hardware Test; Reset (Empty Patch, Factory Patch, Factory System); Sys. Info
```

On the Raspberry, USB Gear hides USB Audio, MIDI To, and SD Card 2 Start Transfer, but keeps
HDMI Audio and Stop Transfer for cleanup. Switching back to Computer does not restore the outputs that
USB Gear switched off.

## Confirmations

Unless listed otherwise, a confirmation offers `Cancel` and `Confirm` with Cancel selected, and
nothing changes until Confirm.

| Action | Title | Text |
|---|---|---|
| Presets > Load | `Confirm Load` | `Load preset <name>? Unsaved changes are lost.` (with Auto Save on: `It replaces your saved patch. Save As first to keep it.`) |
| Saved Copies > <copy> | `Confirm Load` | `Load <copy>? Unsaved changes are lost.` (with Auto Save on: `It replaces your saved patch. Save As first to keep it.`) |
| Presets > Delete | `Confirm Delete` | `Delete preset <name>?` |
| Save As > Save | `Confirm Save` | `Save preset <name>?`, or `Overwrite preset <name>?` when a preset already has that name; after a save, Save As drafts a fresh name. With 256 presets (`USER_DATA_MAX_PRESETS`, the most a backup carries) a new name opens no dialog and toasts `Not saved: 256 presets max. Delete one first.` |
| Presets > Save | `Confirm Save` | `Overwrite preset <name>?` |
| Rename > Apply | `Confirm Rename` | `Rename <old> to <new>?`, or `Overwrite preset <new> with <old>?` when another preset already has the new name |
| Save Default / Load Default | `Confirm Save` / `Confirm Load` | `Save current patch?` / `Load saved patch? Unsaved changes are lost.` (with Auto Save on: `Load saved patch? Auto Save is on, so there's nothing older to go back to.`) |
| Save System / Load System | `Confirm Save` / `Confirm Load` | `Save System settings?` / `Load System settings?` |
| SD Card 2 Start Transfer | `Confirm SD2 Transfer` | `Playback stops while your computer has SD2. First stop recording, turn USB Audio off and set MIDI To: MIDI Gear.` (Raspberry: `MIDI To: Off.`) |
| SD Card 2 Stop Transfer | `Confirm SD2 Transfer` | `Eject the SD2 card on your computer first, then stop the transfer.` |
| Setup Portal | `Open Wi-Fi Setup` | see [Setup Portal](#setup-portal); options `Cancel` / `Open Portal` |
| Live Show Mode > Start 48h | `Live Show Mode` | options `Cancel` / `Start` |
| Updates > Apply | `Confirm Update` | `Apply the update now? Octessera restarts. Save your patch first.` |
| Updates > Rollback | `Confirm Roll Back` | `Roll back to the previous release? Octessera restarts. Save your patch first.` |
| Hardware Test | `Confirm Hardware Test` | `Run the hardware test? Playback stops.` |
| Reset > Empty Patch | `Confirm Load` | `Load an empty patch? Unsaved changes are lost. Device settings stay.` (with Auto Save on: `It replaces your saved patch. Save As first to keep it.`) |
| Reset > Factory System | `Confirm Reset` | `Put device settings back to factory? Patches and presets stay. Then it asks to restart.` |
| Reset > Factory Patch | `Confirm Load` | `Load the factory patch? Unsaved changes are lost. Device settings stay.` (with Auto Save on: `It replaces your saved patch. Save As first to keep it.`) |
| Panic | `Confirm Panic` | `Send MIDI panic?` |
| Audio > CPU Guard > Off | `Confirm Off` | `CPU Guard off: a heavy patch can overload the audio. Turn it off?`; Cancel leaves CPU Guard where it was. Leaving Off asks nothing. |
| Reboot / Shutdown | `Confirm Reboot` / `Confirm Shutdown` | `Reboot Octessera?` / `Shut down Octessera?`; with unsaved changes and Auto Save off also `Unsaved changes stay in Maintenance > Saved Copies > Recovery Copy.` |

Refresh List, Updates > Check, Backup / Restore, Sys. Info, Basic Help,
Live Show Mode > End, MIDI port and Bluetooth menu rows run without confirmation.

## Presets and Saves

- `Presets > Load` lists one confirmed load action per named preset, or a `(none)` refresh action.
  The list refreshes at startup and after the instrument's own saves and deletes; `Refresh List`
  rereads it after an SD2 transfer or a backup restore.
- `Presets` holds the named presets. `Saves` holds Auto Save, Backups, the default musical patch
  (`Save Default`, `Load Default`) and the local device settings (`Save System`, `Load System`).
  These actions use the same native input on hardware and desktop. When each one writes, and what a load keeps, is defined in
  [Save and Load](../menu-and-controls-spec.md#save-and-load).

## Recording

- One `Max Time` (`runtimeConfig.recording.maxMinutes`, `1..120`, default `10`) limits both
  formats. The take actions live in [Play > Recording](play.md#recording).

## Controls

- `Auto Map` and `Aux Prio.` are described under
  [Auto-map](../menu-and-controls-spec.md#auto-map), `Auto Hints` and `Manual Hints` under
  [Footer hints](../menu-and-controls-spec.md#footer-hints). All four are System settings.
- No System setting or action is a mapping target
  ([Parameter target pickers](../menu-and-controls-spec.md#parameter-target-pickers)).

## Audio

- `Master Vol` keeps key `masterVolume`.
- `Audio Out` (desktop only; the boards never show or save it) picks the computer output the
  simulator plays on. The marked menu row is the output that sounds now. Opening the group asks the
  host for the list again (`AudioOutputsRequest`), and a click (`audio.output:<name>`,
  `AudioSelectOutput`) moves the sound at once, also while playing, with the toast
  `Audio Out: <name>`. An output that does not open toasts `Audio Out failed` and changes nothing.
  The desktop host keeps the pick by device name in `audio-output.json` in its store, outside the
  System document, so no board, backup, System load or patch load carries it. `Factory System` puts
  it back on `System Default`. A pick that is not there at start, or is unplugged (toast
  `Audio Out lost`), stays saved as the menu row `Missing: <name>` while `System Default` plays and
  is marked; the next Play, or a click on it, looks for it again. A `System Default` that stops
  still waits for Play. A click on `System Default` always opens the computer's current default; a
  later change of that default needs another click. Of several quick clicks only the last one
  opens. Outputs of the same name are numbered.
- The Jack (DAC) mix is always on. `USB Audio` and `HDMI Audio` are optional mirrors of it on the Pi
  boards, never replacements. HDMI audio is separate from HDMI video. Simultaneous physical outputs
  run on independent clocks and can drift or echo; they are not sample-aligned.
- `Perf. Mode` persists `runtimeConfig.sound.optimizeFor` as `latency` or `capacity` and shows the
  compact values `Lat` and `Cap`. It also sets the loads where CPU Guard starts shedding
  (below); it changes no voice or FX limit. Desktop hides it and plays as an Orange in Latency.
- `CPU Guard` stores `sound.voiceStealingMode` in System, not with the patch, and is no mapping
  target. A voice plays only if it passes two layers of limits, in this order: its instrument's
  `Max Voices` (Shape, 1..64, default 8; each Unison copy is one voice), then CPU Guard's device
  budget, which counts Synth, FM, Plucked, Drum and Sampler voices together. Behind both sits the
  engine's pool, 256 synth and 256 sample voices, the last limit. `Max 32` and `Max 64`
  (`fixed32`, `fixed64`) are fixed budgets that ignore the load; a System saved with the older
  `fixed12` or `fixed16` loads at `fixed32`. An Auto mode (`Weak`, `Medium`, `Strong`) plays as
  many voices as the load allows, up to the pool. It follows the render load, on the Pi's
  two-core render the busier render core's share of each block. Weak, Medium
  and Strong start shedding above a render share of:

  | Start load | Weak | Medium | Strong |
  | --- | --- | --- | --- |
  | Raspberry, Latency | 0.76 | 0.66 | 0.62 |
  | Orange (and the desktop), Latency | 0.86 | 0.76 | 0.72 |
  | Capacity, both boards | 0.70 | 0.60 | 0.56 |

  In Latency each sits below where that board first underran in the load ramps (a render ratio of
  0.79 on the Raspberry, 0.89 on the Orange). In Capacity all three sit below where the factory
  patch first missed quanta (a worker utilization of about 0.73), but heavy-FX patches missed
  from 0.60: there only Strong starts below the first miss, Medium starts at it and Weak above
  it, so on such a patch those two meet a miss first, which cuts at once and lowers the start
  load (below). In Latency the load
  is read from the blocks just rendered: once two blocks in a row run over, a burst is cut within
  those two blocks. A single slow block usually cuts little or nothing, though the smoothed load
  can still move by about 0.1 to 0.17 on one clamped block. Above its start load the budget
  drops to the voices sounding when the load went over, times start load over load (a load a
  quarter over its start keeps 80 % of them), drops again while the load still climbs, and
  again after half a second if it stays over; it never drops below 8. The excess starts fading
  on the next block in Latency and on the desktop. In Capacity the load follows the render
  workers' utilization averaged over about 250 ms, so there is no faster load cut there; the
  excess fades on the next block the workers start, one block later because they render a
  block ahead. Once the smoothed load is 0.08 under the start it grows back by a sixteenth
  every quarter second. FX count toward the load too: if the FX alone, with nothing playing,
  sit above the start load, an Auto mode stays at its floor of 8 voices until the FX get
  lighter.

  Auto also reacts to misses. In every Auto mode, whatever the load, an output underrun on a
  board (ALSA ran out of audio and restarted the output, in either Perf. Mode) or a missed render
  quantum (Capacity) counts as an overload. It cuts at once to 7/8 of the voices sounding (at
  least 2 fewer, never under the floor of 8). A second miss within half a second of a miss cut
  only teaches; misses after that cut again. A miss whose settled load is within 0.15 of the
  mode's start also lowers that engine's start load, so the patch gets shed earlier from then
  on. The first such miss since the start was last forgotten, and every miss that follows it
  within half a second of the one before, lower it by 0.06 at most (to the higher of the
  settled load and the mode's start, minus 0.06, never above the start), so one stray miss or
  one long stall of misses costs little; a later one lowers it to the settled load at that miss
  minus 0.06 (never under 0.40, never above the mode's start) and only ever further. A miss
  further under the start comes from something other than the voices, so it cuts but teaches
  nothing. The learned start does not
  move back up on its own: it is a load, not a voice count, so an edit that makes the patch
  lighter lets more voices through under it anyway. It is not saved anywhere: a patch load that
  changes the sound, a CPU Guard change (which also restarts the budget from the whole pool) and
  a Perf. Mode change (a new engine) all forget it, and the patch relearns it if it needs to;
  editing the patch keeps it. `Max 32`, `Max 64` and `Off` cut nothing for a miss; they still
  count it for the popup below.

  The first underrun or missed block after a patch load (or after a CPU Guard or Perf. Mode
  change, from the menu or from a System load) opens the `Audio Overload` popup, once, not on
  every miss. For about 2 s after such a load or change no miss opens it, since the change itself
  can make the first audio after it late; the first miss after that does. CPU Guard still cuts
  at once for every miss, and a start-up gets the same quiet period when it loads a saved patch (a board's default patch loads like any other), so only a start without a patch load has none. Such a load or change also
  closes one still up, since it was about what played before. It is a scrollable notice
  like `Loaded leniently`: the main encoder scrolls it, Main or Back closes it, and playback and
  the grid keep going. On `Weak` or `Medium` its body reads
  `CPU limit reached, so the quietest notes were cut. Try fewer effects or notes at once, or System > Audio > CPU Guard > Strong to cut earlier.`
  On `Strong` it reads `CPU limit reached, so the quietest notes were cut. Try fewer effects or notes at once, or lower Max Voices in Shape > I1-I8.`
  On `Max 32`, `Max 64` or `Off`, which cut nothing for the miss, it reads
  `CPU limit reached. System > Audio > CPU Guard > Medium or Strong cuts the quietest notes to keep the sound clean.`

  Every steal takes the quietest voice first: a releasing one before a held one, a
  note under 30 ms old last, the oldest of equals. `Off` sheds nothing for load: only each
  instrument's Max Voices holds, stealing within the instrument, and a new note drops once its
  pool is full, so a heavy patch can overload the audio. Choosing `Off` on the menu row asks first
  (`Confirm Off`, see [Confirmations](#confirmations)); Cancel keeps the previous mode. A System
  loaded with `none` plays it without asking. A patch saved before 0.9.4 still carries it; loading
  drops it, and a System document saved before then starts at `auto-balanced`.
- `Engine > CPU Warn` persists `runtimeConfig.dsp.workerWarningThreshold` and `Bus Idle` persists
  `runtimeConfig.dsp.busIdleThreshold`. `CPU Warn` only sets where the header CPU meter turns red
  ([status icons](../menu-and-controls-spec.md#status-icons-and-transport-indicators)) and sends
  nothing to the engine. `Bus Idle` propagates straight to the realtime engine without rebuilding
  prepared audio or changing structural render-plan revisions; bus silence handling is a separate
  runtime phase.

## MIDI

- `MIDI Active` is the global runtime MIDI gate. It selects no port or device.
- `Send MIDI` picks which instruments' notes reach MIDI out. `MIDI` (the default) sends
  only MIDI Inst. and MIDI Drum slots; `All` also sends Synth, FM, Plucked, Drum and Sampler
  notes on their slot's channel (slot 1 is channel 1), with their filter CCs (74, 71) and their bend as a share of the slot's Bend Range. A Drum hit sends the GM note of its voice's
  Sound (kick 36, rim 37, snare 38, clap 39, closed hat 42, low tom 45, open hat 46, high tom 50),
  a Sampler hit note 36..43 for slots 1..8, each as a 100 ms note at the hit's velocity; Pad
  Tune/Fine do not change the note. Clock and CC out are unaffected. Switching to `MIDI` sends a
  note-off for each internal note still held on MIDI out; MIDI Inst. and MIDI Drum notes are untouched. An
  instrument muted in Play Mix sends no copies, and muting it ends its held copies the same way. It
  is a System setting, not saved with patches.
- `Notes In` (saved as `runtimeConfig.midi.notesIn`, default on) lets a keyboard on the MIDI input
  play the layers live: channel 1..8 plays layer L1..L8 on its `Tile On Inst`, channels 9..16 are
  ignored, and a Tile On that plays no note keeps a channel silent. A key goes through the same live keys as a
  finger on the grid: it sounds at once with its own note and velocity, not quantized to a step and
  with no Delay, and is in its layer's Arp pool and plays the Retrig of the Delay Stamp on the tile
  the layer's mapping plays the note on (the one its Looper records; none for a note off the scale,
  on no tile) while it is down; its key-up takes it out of the pool and drops the copies still to
  come. It skips the layer's note mapping and set: the key is the note. Synth, FM,
  Plucked and Sampler slots get the note itself (a Sampler plays slot 1..8 for notes 36..43 and ignores other notes); a
  note on a `hold` slot lasts while the key is held: the key's note-off ends it, and the
  instrument's own decay or sample end can end it sooner. A `oneshot` slot plays the key like any
  one-shot note, its Gate or the whole sample, and the key-up ends it early only with Note Off `cut`. A Drum slot plays the voice whose Sound has that GM note. A MIDI
  Inst. or MIDI Drum slot forwards the note to its own MIDI channel while it is enabled and
  `Notes Thru` is on; with Notes Thru off they ignore the keyboard. An incoming
  note-on taken as the device echoing back what Octessera put on MIDI out is dropped: no sound, no
  forward, no recording. The echo guard is armed only while MIDI In and MIDI Out are the same device
  (same port ID, or the same port name, as most USB gear names its In and Out alike) or
  `MIDI To` is Computer; with In and Out on different devices every key plays.
  Armed, it also drops an incoming CC on a channel and controller Octessera sent within 250 ms (an
  X/Y lane's CC 74/71 coming back cannot move a CC In target). An echoed Start/Continue/Stop is
  dropped whichever devices In and Out are.
  That is any note-on on a channel and key Octessera played itself (MIDI
  Inst. and MIDI Drum parts, Keys presses, Send MIDI `All` copies) within 250 ms before,
  at any velocity, so a thru faster than that cannot loop them; a key really played on that channel and
  key within those 250 ms is not heard. For keys forwarded from MIDI In, an identical note-on
  (channel, note, velocity) arriving within 250 ms of the note going out is the echo, and after the
  key-up only until 20 ms after, so a short tap through a fast thru does not loop. Note-offs
  always get through, so a real key-up is never lost, and pressing the key again plays, unless
  Octessera itself played that channel and key within 250 ms before. Stop,
  Panic, a patch load, MIDI Active off and Notes In off release every held keyboard note, forwarded
  ones too, and Pause keeps the keys still down; a keyboard's All Sound Off (CC 120), All Notes Off (CC 123) or channel mode change (CC 124-127) releases the keys still down on its channel. The
  sustain pedal (CC 64) on a channel holds that layer's keys that come up while it is down (a
  Drum slot ignores it); they let go together when it comes up, the layer's Looper records their
  release then, and a key still sounding in the layer's Arp stays in its pool. All Sound Off,
  All Notes Off, channel mode changes, Reset All Controllers (CC 121), Stop, Panic, a patch load
  and Notes In off release the sustained keys and clear the pedal. A CC In slot listening to CC 64
  still hears it. A keyboard's pitch bend on channel n bends the instrument layer Ln's keys play (see
  [Bend Range](shape.md)); Reset All Controllers, Notes In off and MIDI Active off put it back to center, and Panic and a patch load
  put every bend at rest (live Bend menu rows, strip and Link Bend lanes too); Stop leaves it, except that an internal slot drops its Link Bend lane's tile bend, back to its own bend on the engine and its Send MIDI copy; a MIDI Inst. keeps its lane bend (unless a Send MIDI copy shares its channel). When the MIDI In port goes away or is
  replaced (its keyboard unplugged, another port picked, or `MIDI To` switched between the
  computer and MIDI Gear), the host sends that All Notes Off on all 16 channels, so a key held there is
  let up as if its finger lifted; the desktop notices an unplugged keyboard within a second, and one
  plugged back in within that second needs its port picked again. The key's layer, while its Looper overdubs, records the note as a press and release of
  the lowest-index tile its current Link mapping plays as that note (after Play Transpose), when
  the key sounds; a Drum, Sampler or MIDI Drum slot uses its lowest-index tile stamped with the voice, sample
  slot or note the key played. The release is recorded at the key-up, on a Drum too, so the loop
  holds the tile as long as the key was held; whether that cuts a drum hit is the slot's Note Off.
  The press lands on the step a grid press would ([build.md](build.md#behavior-notes), looper): the nearest step while playing, the
  step the loop waits on while stopped, and a release in its press's step moves one step later.
  A note no tile plays still sounds but is not recorded. The Looper keeps the tile and
  the key's velocity, as the tile's intensity, not the note: replay plays it through the layer's
  mapping and [Intensity](link.md#intensity) at that moment, so an Arp on the
  layer replays one key as its arpeggio, and a later scale or
  mapping change re-pitches the recording. Off ignores incoming notes. It is a System setting, not saved with patches.
- `In Transp.` (saved as `runtimeConfig.midi.notesInTranspose`, default off): on, a Notes In
  key plays through its layer's Play Transpose as a finger on the grid does (the Looper still
  records the tile that plays what you heard), a Drum or Sampler pad only under its slot's
  Follow Transp.; off, the key you play is the note you hear. It is
  a System setting, not saved with patches, and not a binding target.
- `Notes Thru` (saved as `runtimeConfig.midi.notesThru`, default off) lets `Notes In` forward keys
  to MIDI Inst. and MIDI Drum slots. Off, Notes In ignores those slots: no forward, no Looper
  recording. Turning it off in the menu sends a note-off for each forwarded key still held; keys on
  internal slots keep playing. Octessera takes a keyboard as input and is no MIDI thru box, so
  forwarding has known limits: identical note-ons less than 20 ms apart lose every other hit; a thru
  that echoes each note twice loops; with the slot's channel different from the keyboard's, a key-up
  does not clear the forwarded note's echo entry, so one identical note-on on the slot's channel within 250 ms of the forward
  can be swallowed; a thru with a round trip longer than 20 ms can loop a short tap; a thru with a round trip longer than 250 ms loops every key, held or not, as each late echo plays, is forwarded again, and has its echoed note-off release the new entry; and under Send
  MIDI `All` the copies of keys played on internal slots are passed on too, so they carry
  these limits whatever Notes Thru says. Keep the forwarding device's thru off. It is a System
  setting, not saved with patches.
- `MIDI Gear` lists `MIDI Out` then `MIDI In`. Each starts with `Disconnect`, followed by one action
  per detected port; `▸` marks the port picked, as in the other picker lists, and a pick toasts
  it (`MIDI Out: <name>`, `MIDI In off` for Disconnect). When the host cannot connect a pick,
  a saved port that boot or a System load asks for, or a gadget direction after `MIDI To`
  goes to Computer, it toasts `MIDI Out failed` (or `MIDI In failed`) and that list shows no `▸`
  until a pick or a reconnect connects that list's port; a port list refresh leaves it unmarked.
  A picked port stays picked while its device is
  gone and reconnects when it comes back; if that reconnect fails, it toasts `MIDI Out lost` (or
  `MIDI In lost`) and keeps its `▸`. A USB MIDI gadget direction (`MIDI To` at Computer) that goes away and does not
  come back within its checks toasts `MIDI Out lost` (or `MIDI In lost`) the same way.
  A Panic the host fails to send toasts `MIDI panic failed` and leaves the marks alone. A pick
  or Disconnect saves System as soon as the host reports the new port, like any other System
  preference and whether or not `Auto Save` is on; port IDs stay local.
- `MIDI To` (saved as `usb.midiOutEnabled`, true for Computer) picks one side for both MIDI
  directions. At `Computer` MIDI runs over the USB gadget port and the MIDI Gear picks are ignored but
  stay saved. The other choice is `MIDI Gear` on the Orange, whose left port takes the gear, and `Off`
  on the Raspberry, whose one port takes gear only with `USB To` at USB Gear. The Orange shows
  the `MIDI Gear` group only while MIDI Gear is chosen; it comes and goes as the value turns, and the
  cursor stays put. Away from Computer, a connected computer sees no Octessera MIDI device; USB Audio
  is its own setting and stays. The choice applies live: it
  rebuilds the USB gadget, and the gadget MIDI port connects as soon as it appears. Going to
  Computer, from the menu row once the edit ends or by a Load System or restore, counts as a pick of both
  directions: each reports once, connected when it appears, or `MIDI Out failed` (or
  `MIDI In failed`) if it has not appeared within about ten seconds. A gadget direction that goes
  away later and does not come back within about ten seconds reads `MIDI Out lost` (or
  `MIDI In lost`), once.
- General MIDI enable, ports, clock, and sync stay under `System > MIDI`. Incoming Control Changes
  drive `Link > Mappings > MIDI CC In` ([link.md](link.md#midi-cc-in)) and incoming notes drive `Notes In`,
  both under the same gate and port.

## Restart-sensitive settings

Perf. Mode is the only restart-sensitive setting. A changed edit opens the native confirmed
System-only Apply flow:

1. `Apply System` with `Restart required.`. Options: `Cancel` (default), `Save this one` (only when
   that setting can be saved on its own), and `Save System`. Back means Cancel.
2. `Saving...` / `Please wait` while the System file is written. A second Apply during this shows
   `Still saving. Try again in a few seconds.`.
3. `Restart?` with `System saved.` / `Restart the app` / `to apply?`. Options: `Continue` (default)
   and `Restart now`. Back means Continue. `Restart now` runs the same terminal lifecycle as Reboot
   with the toast `Restarting`, then only the Octessera app exits and systemd starts it again; the
   board keeps running.

The save writes only System settings, never discards unsaved musical edits, and keeps unrelated
dirty edits. Stale or failed acknowledgements never restart or advance the persisted baseline.

## Live device settings

USB Audio, HDMI Audio, MIDI To, and USB To apply while the board keeps playing. Finishing a
changed edit saves System like any other System preference, shows `Applying...`, and sends one
`apply_device_config` effect carrying the whole System document:

- The board adapter switches the USB/HDMI side outputs and the MIDI route at once. The Jack stream
  never restarts; the side outputs keep a mirror of its mix only while selected.
- Its platform worker saves the System file the USB gadget helpers read, then rebuilds the USB
  gadget when USB Audio or MIDI To changed, or switches the USB role when USB To changed
  (Raspberry). This runs off the runtime thread.
- The result toast is `USB ready`, `Applied` (HDMI Audio only), or
  `USB apply failed, reboot to apply`. A failed live step keeps the saved System, so the next boot
  applies it. While an SD2 transfer is active the USB step waits with
  `Saved, applies when SD2 stops`; stopping the transfer rebuilds the gadget from the saved System.
- Confirming USB Gear turns USB Audio and MIDI to the computer off in the same apply; scrolling
  through USB Gear and back within one edit changes nothing. While SD2 transfer is active, USB Gear
  is refused with `Stop SD2 transfer before choosing USB Gear`.
- Load System and a backup restore apply changed device settings the same way; a restore applies
  them once the restored Patch is back.
- Plug state is never an error: an unplugged computer or HDMI sink leaves its side output waiting,
  and it plays again when the device comes back.
- Desktop shows none of these menu rows.

## Connections

### Wi-Fi

- The `Wi-Fi` switch (key `wifi.enabled`, persisted as `runtimeConfig.wifi.enabled`, default on) is
  a local System setting on Raspberry and Orange. It is never part of portable patches or `.oct`
  backups, so a restore cannot switch a fresh board's radio off. Desktop has no switch menu row.
- A change applies immediately and shows `Wi-Fi off: no SSH` or `Wi-Fi on`. The Pi host mirrors the
  setting into `/var/lib/octessera/show-hold/wifi-off` on every change and once at startup, writing
  or removing the file. `octessera-show-hold-apply` (also run at boot and whenever that file
  changes) sets the NetworkManager radio with `nmcli radio wifi off|on`, which keeps saved
  connections.
- The switch and Live Show Mode are independent. The show blocks the radio with `rfkill` only while
  it lasts, and its End or expiry only lifts that block, so a switched-off radio stays off. On
  Raspberry the network-health timer runs only while no show is active and the switch is on. The
  job itself also skips its reconnect and Wi-Fi stack reset while the switch is off. While no saved
  network shows up in NetworkManager's scan list it keeps counting missed checks and brings the
  saved profile up on every third one, since a driver that refuses to join can keep the network out
  of that list, but it never resets the Wi-Fi stack there. Those misses are counted apart from the
  misses while the saved network is listed, so one that reappears starts that count at one:
  reconnect first, stack reset later.

### Setup Portal

- Stable key `system.configureWifi`, on Raspberry and Orange. The confirmation is `Open Wi-Fi Setup`
  (`Playback stops.`, `Wi-Fi disconnects.`, `Setup may change:`, `SSH, hostname,`, `and login.`)
  with `Cancel` and `Open Portal`; Cancel toasts `Canceled`.
- `Open Portal` stops and resets playback, clears note state, and sends MIDI panic/all-notes-off
  cleanup. Playback never auto-resumes. It emits the typed setup portal effect, and opening the
  portal switches the Wi-Fi setting back on, saves it to System like a Wi-Fi menu row edit (so Shutdown isn't
  refused and a power pull keeps it) and removes the switch file before the radio comes on.
- The modal reports `starting`, `portal_ready` with `Join this Wi-Fi:` then `Octessera Setup <4-char code>`,
  `Pass: <passphrase>` and `Open 192.168.42.1` for 10 minutes, `finalizing`, `succeeded`, `stopped`
  (after `Stop hotspot`), `failed` (`Setup failed` / `Close, then try again.`), `timed_out`, or desktop `unsupported`. The modal ranks after
  confirmation dialogs and ahead of system info and help.
- While the hotspot starts or runs, the card's action menu row is `Stop hotspot`; Main or Back closes the
  card and emits `SetupPortalClose` once, which ends the portal (an unfinished join is abandoned and
  the old network comes back). The card stays hidden for that session's later statuses, except
  `Wi-Fi chip stopped` / `Restart the device` when the Orange's radio crashed. During
  `Applying settings...` the menu row is `Close`: it only hides the card, the apply finishes, and its
  result shows. `Open Portal` while a hidden session has no result yet toasts `Wi-Fi Setup is
  closing` and does nothing; once the terminal status arrives it opens a fresh portal. Desktop has
  nothing to stop.
- The hotspot is WPA2-protected and runs for at most 10 minutes (`PORTAL_WINDOW_SECONDS = 600` in
  `octessera-setup`). Each portal start draws a fresh passphrase of two 4-character groups joined
  by a dash (`xxxx-xxxx`, 9 characters, the dash included), with characters from the
  case-sensitive `USER_DATA_TRANSFER_CODE_ALPHABET` that Backup / Restore codes use. The
  coordinator writes it only into the root-only hostapd config and publishes it only in the
  `portal_ready` status (`portalPassphrase`), which later phases replace.
- Accepted risk: eight random characters, about 45 bits, are a deliberate user decision. The
  alphabet leaves out OLED look-alikes, and the dash splits the password into two easy groups.
- The coordinator runs the hotspot itself: hostapd on 2.4 GHz channel 6 and a dnsmasq that hands
  out `192.168.42.2`-`.254` and answers every DNS name with `192.168.42.1`. The page server answers
  any other host name with a redirect to `http://192.168.42.1/`, so phones and computers open the
  portal on their own. The Orange uses WPA-PSK. The Raspberry's firmware always advertises both
  PSK and PSK-SHA256, so its hostapd offers both too (Linux and Android clients drop a handshake
  whose key list differs from the beacon) and requires management frame protection
  (`ieee80211w=2`), which Windows insists on once PSK-SHA256 is offered.
- The portal's network list shows each scanned SSID once, strongest first, labeled `Strong`
  (strength 67 and up), `Fair` (34 to 66) or `Weak`, from NetworkManager's 0-100 strength.
  Before starting the hotspot, the coordinator runs one bounded NetworkManager rescan (10 s at
  most) and then waits 5 s, because the Orange's radio firmware asserts when the access point
  starts right after a scan. On Raspberry an empty or timed-out scan is retried once (another 10 s
  at most); the Orange never scans twice. The list is fixed for the portal session, and the page offers only
  open and WPA networks from it. **Other network…** takes a typed SSID (1-32 bytes of UTF-8, no
  control characters) with a WPA password or, ticked open, none; `/stage` gets it with
  `wifiHidden: true`, skips the scanned-list check, and the join profile sets `hidden=true`, so
  NetworkManager probes for the SSID directly.
- After Apply, the coordinator stops the hotspot, hands `wlan0` back to NetworkManager and joins
  the chosen network through a new profile. Older profiles for that network are deleted only once
  the join has an address; a failed join (a wrong password, say) deletes the new profile, so the
  old network comes back, and setup ends as `failed`. The hotspot is not restarted in the same
  session; a new `Open Portal` retries.
- The browser's Applying page is provisional and an AP disconnect is expected; the OLED result is
  authoritative. Success needs only a usable global `wlan0` IPv4 address, not Internet access, a
  default route, DNS, or ICMP.
- Each phase change wakes the OLED and restarts the sleep and dim timers, so the result is not
  missed while the phone is busy; a repeated status with the same phase does not.
- Success hides the card, opens the Sys. Info popup and requests system info, so the new address
  is on screen. The menu stays where it was (`Connections > Wi-Fi > Setup Portal`); Main or Back
  closes the popup. A repeated success status does not reopen it. Timeout cards auto-hide, a failure
  stays until dismissed, and a new `Open Portal` retries.
- On Orange the coordinator reads the kernel log before launching the hotspot and once a second
  while the portal runs. The Wi-Fi chip's firmware crash (`WCN Assert` / `WCN: marlin power off`)
  can only be cleared by a restart (a driver reload oopses the kernel), so it ends setup as
  `failed` with `radio_restart_required`, shown as `Wi-Fi chip stopped` / `Restart the device`.
  The radio is down at that point, so the browser cannot show it. Because the firmware can assert
  seconds after the hotspot hands `wlan0` back, a stop, failure or timeout on Orange publishes its
  result only once `wlan0` is connected again, the crash marker appears, or 10 s have passed. A
  hotspot that never reaches access-point mode without such a crash ends as `operation_failed` on
  both boards.
- Before hostapd starts, the coordinator waits (within the same 10 s as the unmanaged state) until
  wpa_supplicant no longer knows `wlan0` over D-Bus. NetworkManager reports `unmanaged` about
  100 ms before wpa_supplicant's teardown finishes, and a hostapd that started during that
  teardown failed (`Could not set channel` on Orange, `Failed to set beacon parameters` on
  Raspberry); that was why repeated starts in one boot failed.
- The portal can change Wi-Fi, hostname, SSH, and the board's admin login (`pi` on Raspberry,
  `octessera` on Orange) without a reboot. It does not start or advertise Backup / Restore.

### Bluetooth

- `Bluetooth` (key `bluetooth.enabled`, persisted as `runtimeConfig.bluetooth.enabled`, default off)
  powers the board radio; off powers it down. The remaining menu rows appear only while it is on.
- `Audio Out` (key `bluetooth.audio`, persisted as `runtimeConfig.bluetooth.audio`, default off)
  sends a copy of the final mix to the first paired, connected speaker. The primary callback fills a
  bounded, never-blocking monitor tap, and a background feeder (SCHED_OTHER, nice 10, on the DSP
  cores) plays it through bluez-alsa. Monitor audio is dropped under pressure, lags by a few hundred
  milliseconds, and never changes the wired outputs; a disconnected speaker stops it.
- `Devices` lists paired devices as `name [kbd]` or `name [audio]`, with ` - on` for connected ones.
  Pressing a menu row connects or disconnects it.
- `Pair New` emits `BluetoothScan { active: true }` when it opens and `active: false` when Back
  leaves it. It opens while still empty and lists found unpaired keyboards and speakers. Below
  them a dim, inert `Searching...` menu row shows while the status says scanning, from the moment the
  page opens. When the host's one-minute scan limit ends with the page still open, the menu row becomes
  a `Search Again` action that emits `BluetoothScan { active: true }` again. A search the host
  cannot start (radio off or BlueZ refusing) answers with a non-scanning status and the toast
  `Search failed`, so the menu row turns into `Search Again` right away. Devices found stay listed when
  the search ends or a pairing fails (the host forgets them; the runner keeps them) until the next
  search reports its own list. Without BlueZ at all the
  Bluetooth worker has stopped, and the host answers with the toast `Bluetooth unavailable`
  instead. Pressing a device
  menu row pairs, trusts, then connects. A passkey shows as a modal; Back or a Main click cancels pairing.
- `Forget` removes a pairing. Results and failures arrive as `BluetoothStatus` toasts.
- While Bluetooth is on, keyboard capture also accepts Bluetooth keyboards under the same HDMI gate,
  so a Raspberry connected to a computer can be played from a Bluetooth keyboard.

### SD Card 2 and USB To

- `Start Transfer` and `Stop Transfer` keep their modal/cancel behavior. The second card is exposed
  to a USB host only while USB Audio is off, `MIDI To` is not Computer, and no recording runs. A confirmed
  Start cuts every sound as Stop does (internal audio, a sample preview, All Notes Off to each MIDI
  channel that sounded) at once, before the Pi takes or refuses it.
- `USB To` (Raspberry only, saved as `usb.dataRole`: `gadget` for Computer, `host` for USB
  Gear) is the last Connections menu row. USB Gear hides and switches off USB Audio, MIDI to the
  computer, and SD2 Start Transfer; see [Resolved per platform](#resolved-per-platform).

## Display

- `Ghost Tiles` is described under
  [Overlays and priority](../menu-and-controls-spec.md#overlays-and-priority), `Num Style`, `Main Font`,
  `Small Font` and `Home Visual` under [Body rows](../menu-and-controls-spec.md#body-rows),
  `View on Back` and `View at Boot` under
  [Performance view](../menu-and-controls-spec.md#performance-view), and the
  brightness menu rows under [Brightness](../menu-and-controls-spec.md#brightness).
- `HDMI Video > Mode` persists `runtimeConfig.hdmi.mode`
  (`terminal|live-grid|plain-grid|active-behavior|cycle-behaviors`, default `live-grid`). Terminal releases and disables Octessera framebuffer output so the Linux terminal can
  show, while snapshots keep their black/inactive HDMI grid.
- `Bars per Cycle` (`hdmi.cycleMeasures`) appears only in `cycle-behaviors` and sets how many bars
  each behavior stays on screen before Cycle Behaviors advances.

## Live Show Mode

Board-only (Raspberry and Orange); desktop reports it as board-only.

- `Start 48h` (`maintenance.hold`) opens a `Live Show Mode` confirmation (`Cancel` / `Start`) that
  says Wi-Fi goes off for 48 h. `End` (`maintenance.release`) is direct. Both emit
  `RuntimePlatformEffect::MaintenanceHold { active }` and toast `Live Show Mode: 48h` or
  `Live Show Mode off`.
- The board writes `/var/lib/octessera/show-hold/length` (the show length, `172800` seconds) or
  removes it. While that file exists, the images' `ExecCondition` drop-ins skip fstrim, logrotate,
  systemd-tmpfiles-clean, and the Raspberry network-health logger. The daily dpkg-db-backup timer is
  masked on both images.
- On both boards `octessera-show-hold.path` runs `octessera-show-hold-apply` whenever the file
  changes and at boot. While the mode is on it blocks the Wi-Fi radio (`rfkill block wlan`;
  Bluetooth is untouched), on Raspberry also stops `octessera-network-health.timer`, and schedules a
  transient monotonic timer that re-runs the script as a tick at most five minutes later. Each tick banks
  its seconds in `show-hold/elapsed`, keyed to that show's `length` file, so the show counts powered
  time and never reads the wall clock. Once the banked time reaches the length, the script removes
  `length`. End or expiry unblocks Wi-Fi and, on Raspberry, restarts the timer unless the Wi-Fi
  switch is off.
- Skipped jobs run at their next schedule. The hold survives reboots: boot resumes from the banked
  time, so a power cut adds at most the unbanked five minutes. Starting again restarts the 48 h.

## Maintenance

### Updates

- `Check` emits `RuntimePlatformEffect::UpdateCheck` without confirmation. On desktop it opens the
  GitHub releases page; desktop has no `Apply` or `Rollback` menu rows.
- On both boards Check reports the newest published release that has this board's
  `octessera-<version>-<profile>-device-aarch64.zip` and `SHA256SUMS-<profile>-device.txt`
  pair, `Up to date (v<installed>)`, or `No release for this board yet (installed v<installed>)`
  when no release carries that pair; Apply answers the same two ways before it changes anything. Raspberry runs the updater through `sudo -n`; Orange
  sends the action over the root-owned update socket. Neither board uses the other's assets.
- These actions update the runtime release and the Octessera-owned root files it carries (units,
  drop-ins, helper scripts, setup portal); see the
  [release assembly notes](../workflows/release-assembly.md). Sudoers, initramfs, Armbian,
  kernel, device-tree, and image changes still need a reflash.
- Apply and Rollback confirm first. Apply downloads the release, verifies its checksum (a mismatch
  stops before anything changes), and replies `Installing v<version>; Octessera restarts in a
  moment`. Rollback replies `Going back to v<version>; ...`, or `No previous release to go back to`.
  Both refuse while a development build drop-in is active.
- One update action runs at a time. Check, Apply or Rollback while another is still running
  replies `Updater is busy. Try again soon.` and does nothing.
- The switch then restarts the runtime. If it is not active with its readiness marker within
  60 seconds, the previous release comes back automatically. The device keeps the current and the
  previous release and removes older ones.

### Backup / Restore

- Direct, unconfirmed action with stable key `system.backupRestore`.
- On Pi it opens the authenticated service at `http://<regular-ip>:8081`, using the usable regular
  `wlan0` IPv4 address, a generated 10-character code, and a 15-minute lifetime. The code draws from
  the case-sensitive `USER_DATA_TRANSFER_CODE_ALPHABET`, which leaves out the look-alikes `0`, `1`,
  `5`, `6`, `8`, `B`, `G`, `I`, `O`, `S`, `l` and `o`. The OLED card shows
  IP, port, code, expiry, and `> Stop service`. Back hides the card while the service keeps running;
  Stop closes it and revokes the code. While a backup download or upload is running, Stop first
  asks `Stop service?`: Main stops the service and cuts that transfer, Back keeps both and
  returns to the card. If the transfer ends while the question shows, the service stops, unless it was an upload that staged a restore: then `Restore backup?` replaces the question and decides. Main or Back answers only the question on the card the OLED last drew: a press that comes while the drawn card still shows a question the service has moved on from is used up, so a press meant for `Stop service?` never confirms the restore that replaced it. The card ranks after confirmation dialogs and the setup
  portal, ahead of system info and help. Desktop has no Backup / Restore menu row.
- Past the 15 minutes every new request gets HTTP 410 `session_expired`. A backup download or
  upload already running may finish, for up to two hours from its own start, after which the
  service closes and cuts it off. A staged restore keeps the service open until it is confirmed
  and done, or until its two-minute prompt times out. Choosing Backup / Restore again once the
  15 minutes are up, while such a transfer still runs or such a restore still waits or runs,
  gives the service a new 15 minutes under the same code, so the card's code works again;
  choosing it before then keeps the deadline it has.
- The `.oct` archive carries music, selected portable preferences, and optionally media. It is not a
  complete device backup: USB To, MIDI/audio endpoint IDs, and favorites stay local to the
  destination. Rolling `Saves > Backups` are separate and patch-only.
- An upload unpacks into a staging folder and only prepares the restore; the card becomes
  `Restore backup?` and asks for Main to apply or Back to cancel, for up to two minutes. Applying
  stops playback first, and so does an export (the card asks `Stop playback and export?` while the transport
  plays; Back or 60 seconds unanswered is HTTP 409 `Stop playback to export`). Applying swaps the store, samples and recordings in from staging next to
  the store, after writing a pre-restore archive there. It never copies, moves or deletes across a
  mount, so the SD2 card and its mount stay untouched, and the bundled sample library stays in
  place. Saving pauses while it runs. A failed restore rolls back and cleans up after itself, and
  saving resumes.

### Saved Copies

- `Saved Copies` (`Maintenance`, both boards and the desktop) lists what the patch store keeps for
  recovery: `Recovery Copy` (`recovery-save.json`, written by the recovery save Reboot and Shutdown run),
  then the rolling backups newest first, each labeled by its save time in UTC as
  `Bak MM-DD HH:MM:SS` (the latest 20). A later backup of the same second, as a board without a
  clock saves them after each boot, shows `MM-DD HH:MM:SS #2`, `#3` and so on (no `Bak`, so the
  menu row fits), counted among the backups kept. A new backup never changes the other menu rows' labels;
  a label changes only when rotation drops the oldest backup of a second that has `#n` menu rows:
  the next one of that second takes its `Bak` label and the rest move down one number. Each
  menu row carries the copy's id (`recovery`, or `bak-<stamp>`, the backup's file name), captured when
  the list was read.
  Opening the page emits `StoreListSavedCopies`; `Refresh List` does the same. An empty list shows
  only `Refresh List`.
- Picking a copy asks `Confirm Load`, waits for a pending patch save like any patch load, then
  emits `StoreLoadSavedCopy { name: <id> }`, so a backup written after the list was read never
  changes what the pick loads. The host validates the copy against the stored System, as
  for a preset, and answers `LoadSavedCopyResult`. A copy that fails to load shows `CAN'T LOAD`
  and leaves the patch in use alone.
- A loaded copy replaces the whole patch and never touches System. It toasts `Copy loaded`,
  clears the current preset name (it is no named preset), and with Auto Save on becomes the saved
  patch like a loaded preset. A copy that vanished since the list was read (rotated out) toasts
  `That copy is gone` and refreshes the list.

### Reset

- `Empty Patch` (`system.clearAll`) opens `Confirm Load`; Cancel is a no-op. Confirm first waits for the
  current patch's save like any patch load (toast `Saving, then loading`), then stops
  playback as Stop does, with the MIDI panic, and ends every held Play FX, held tile, XY latch,
  mute and Transpose, as every patch load does; it loads the empty patch (every layer `none`,
  every instrument slot empty) the way any patch loads, regenerates the preset draft name, marks the patch dirty for autosave, and keeps device/user
  preferences: every `Display` menu row (ghost tiles, Num Style,
  fonts, Home Visual, View on Back/at Boot, timers, brightness, HDMI Video), Auto Map, Aux Prio., Auto/Manual Hints, master volume, Auto Save/Backups, MIDI
  setup/status/sync, sync source, audio output buffer frames, CPU Guard, sample favorites, and
  the preset name list. Aux bindings belong to the patch, so
  all of them are cleared.
- `Factory Patch` (`factory.load`) opens `Confirm Load` / `Load the factory patch? Unsaved changes are lost. Device settings stay.` and loads the
  factory payload on Confirm, like `Empty Patch` waiting first (toast `Saving, then loading`) while a patch
  write is pending or Auto Save still owes one. With Auto Save on, it marks the patch dirty for autosave, so it becomes
  the saved default patch.
- `Factory System` (`system.factoryReset`) opens `Confirm Reset`. Confirm sends one
  `StoreResetSystem` effect (refused with `Still saving. Try again in a few seconds.` while a System
  write is pending). The host keeps the current `system.json` beside the store as
  `system.json.pre-reset-<stamp>` (a numeric suffix keeps an earlier one), writes the platform's
  factory System document, and answers with it as a System load. The runner applies it live like
  Load System, then offers the `Restart?` dialog with `Settings reset.` / `Restart now?`; when the reset changed Perf. Mode, which applies only after a restart, it reads
  `Settings reset.` / `Perf. Mode changes` / `after a restart.` / `Restart the app?`. Patches, presets, samples and Wi-Fi
  credentials are untouched; sample favorites and the MIDI port picks are System settings and go
  back to factory (empty). The desktop's `Audio Out` goes back to `System Default`. Otherwise behavior is the same on Raspberry, Orange and the desktop simulator;
  on the desktop, `Restart now` relaunches the simulator like Reboot.

### Sys. Info

`Sys. Info` (`system.info`) opens a native loading popup and emits
`RuntimePlatformEffect::SystemInfoRequest`. Desktop and Pi return an asynchronously identified,
sanitized `RuntimeSystemInfo` with OS/version, Octessera version, primary IP/MAC when available,
hostname, and the explicit board profile. Each line wraps to the OLED width instead of being cut,
so a long IP, MAC or board name shows in full and Main scrolls through the wrapped lines. The
desktop UI only renders the resulting snapshot.

## Panic, Basic Help, Reboot, Shutdown

- `Panic` (`midi.panic`) confirms with `Confirm Panic` / `Send MIDI panic?`. `Basic Help` opens
  native help with the shortcut cheat sheet.
- `Reboot` and `Shutdown` confirm, then run the recovery save. Both (and the Perf. Mode app
  restart) refuse with a toast while something is unsaved: `Still saving. Try again in a few
  seconds.` while a System write or follow-up is pending, `Save or apply System settings first`
  while System is dirty, `Still saving your patch. Try again in a few seconds.` or `Still saving the
  preset. Try again in a few seconds.` while that write runs. An unsaved patch stops neither Reboot nor
  Shutdown: the recovery copy keeps it, and with Auto Save on it is written to the default patch as well;
  with it off, the confirmation says where it is kept. The app restart, whose dialog does not
  mention the patch, refuses with `Save the patch first`, or `Still saving your patch...` with Auto Save on.
- On the desktop simulator, Reboot and the app restart relaunch the simulator; Shutdown quits it.
- One board-neutral terminal lifecycle follows. It needs the save to succeed, stops non-terminal
  follow-ups and new input atomically, and independently attempts external MIDI panic and internal
  audio silence. Only after both succeed does it publish and physically acknowledge the final
  shutdown/reboot snapshot and LED/OLED state, then submit the board's fixed power request. Save,
  safety, acknowledgement, and power-submission failures are typed and logged and never resume
  normal follow-ups incorrectly.
- Toasts stay exactly `Rebooting`, `Restarting` (Perf. Mode app restart), and `Shutting down`; the
  OLED frame is kept while native hardware teardown completes.
- An app restart submits no power request: the app exits with status 75 after the terminal frame,
  and both boards' `octessera.service` start it again five seconds later.
- Raspberry uses the exact noninteractive power commands allowed by
  `/etc/sudoers.d/octessera-shutdown`, with no broad `NOPASSWD` grant. Orange uses its fixed
  root-owned `/run/octessera-device-apply/reboot.sock` with exact `reboot\n` and `poweroff\n`
  (plus `usb-gadget\n` for the live gadget rebuild) requests and exact `accepted\n`/`rejected\n` responses. Orange reboot still validates persisted
  config in the root helper; poweroff does not depend on that validation.
- This contract covers the confirmed instrument-menu actions, not administrative
  `systemctl poweroff` or `systemctl reboot`.

## Orange runtime I/O

- Musical events, runtime audio commands, and silence route through the realtime engine at the
  shared 44.1 kHz runtime rate. Readiness depends on Jack; an absent, waiting, or faulted optional
  mirror is route-local and never blocks or replaces Jack.
- MIDI uses the native host adapter, including USB MIDI when the configured gadget port is present.
- The service scans NeoTrellis/NeoKey over `/dev/i2c-2` when the shared Seesaw INT line (header
  pin 10, H618 PH1, line 225) falls or stays low, with a 100 ms safety poll, and uses the native
  gpiocdev v2 encoder path for all four encoders. Orange HAL descriptors reverse each literal board A/B net at
  the event boundary so every encoder turns in the canonical direction without changing the shared
  quadrature decoding.
- `SW3` (aux2) offsets 227/269 and its switch offset 224 are always requested; the switch needs
  the dedicated UART0-disabled input-routing overlay. The Seesaw INT line needs the same overlay;
  without it, startup enters the same hardware fault mode as the Raspberry instead of polling.
  Lower-left grid and GRB output semantics are unchanged.
