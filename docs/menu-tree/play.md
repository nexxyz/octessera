# Play Menu Tree

Part of the authoritative menu/control spec; see [`../menu-tree-spec.md`](../menu-tree-spec.md) for
the index and notation. Play turns the grid into a performance surface. Each page swaps the grid's
job: mixer faders, pan, routing and live FX bypass, tempo and swing, the global LFOs, eight
parameter sliders, momentary FX, trigger gates, a transpose keyboard, an XY pad, per-layer step rates, or
pausing, restarting and syncing layers.

## Tree

```
Play
├── Mix                                  ← page-select menu row
├── Pan                                  ← page-select menu row
├── Route                                ← page-select menu row
├── Tempo                                ← page-select menu row
├── LFO                                  ← page-select menu row
├── Faders (group)
│   ├── Action Cols: [0..8]              ← columns from the right that hold tiles, not sliders
│   ├── Tile Map (group)                 ← while Action Cols is above 0; live only, Assign stores it on a tile
│   │   ├── Type: [none | action | param]
│   │   ├── Action: <action | (none)> (picker)     ← action: plain press; the Aux click actions
│   │   ├── S+Action: <action | (none)> (picker)   ← action: Shift + press
│   │   ├── Target: <target | (none)> (picker)     ← param: the menu row a press steps
│   │   └── Assign (action)
│   └── Fader 1..8 (group)              ← one per grid column that Action Cols leaves a slider
│       ├── Target: <target | (none)> (picker)     ← plain press; Range Min/Max inside
│       ├── Invert: [on | off]                     ← while Target is set
│       ├── S+Target: <target | (none)> (picker)   ← Shift + press; its own Range Min/Max
│       └── S+Invert: [on | off]                   ← while S+Target is set
├── FX (group)
│   ├── FX Type: [none | stutter | freeze | filter sweep | pitch | tape stop | reverse | gate | dub |
│   │             wash | HP riser | crush]   ← stored as filter_sweep, pitch_shift, tape_stop, trance_gate, dub_throw, hp_riser
│   ├── Insert: [master | B1..B4 | I1..I8]   ← stored as fx_bus_n and instrument_n
│   ├── ... params of the FX Type (see Play FX); keys `play.fx.<type>.<param>`; a Rate, Time or
│   │       Length Mode shows only its matching menu rows
│   ├── Assign (action)
│   ├── Load Defaults (action)           ← confirm, then this effect's menu rows back to their defaults; not on `none`
│   └── Aux Map (group)                  ← the Play FX params/actions that auto-map to aux, with their aux markers
├── XY (group)
│   ├── X Axis: <target | (none)> (picker)   ← parameter picker
│   ├── Invert X: [on | off]
│   ├── Y Axis: <target | (none)> (picker)
│   ├── Invert Y: [on | off]
│   ├── Glide: [0..5000] ms (time steps)     ← default 80; 0 shows Off; stored as smoothingMs
│   └── Release: [hold | center]             ← stored as sample-hold, reset-center
├── Transpose (group)
│   └── Bend Glide: [0..1000] ms (time steps)  ← default 80; 0 shows Off; stored as bendGlideMs
├── Rate                                 ← page-select menu row
├── Trigger Gate                         ← page-select menu row
├── Launch (group)
│   └── Launch At: [step | beat | bar]   ← default bar; stored as launchAt
└── Recording (group)
    ├── Rec Audio: (action)              ← final internal stereo output
    ├── Rec A+V: (action)                ← synchronized audio, OLED, NeoKeys and grid
    └── Stop: (action)                   ← finalize active recording
```

The menu lists the technical bank, then the musical bank, then Recording.

## Pages and navigation

- The pages sit in two banks on the right grid column, bottom grid row first:

  | Grid row | Fn: technical | Shift+Fn: musical |
  |---|---|---|
  | 0 | `mix` | `fx` |
  | 1 | `pan` | `xy` |
  | 2 | `route` | `transpose` |
  | 3 | `tempo` | `rate` |
  | 4 | `lfo` | `trigger-gate` |
  | 5 | `faders` | `launch` |

  Other grid rows are free and do nothing. Fn or Shift+Fn + right column always selects and activates
  that bank's page, moves the menu to its Play menu row, and toasts the page's menu name
  (`Trigger Gate`). In the performance view the menu stays at root and the view's header names
  the page. While Fn or Shift+Fn is held, the other tiles do nothing on a
  Play page: the navigation overlay hides it, so brushing a tile while switching pages edits
  nothing.
- In the Play menu, `Mix`, `Pan`, `Route`, `Tempo`, `LFO`, `Rate`, and `Trigger Gate` are page-select
  menu rows: they show `!` like an action, and Main press selects and activates the page without
  entering an empty submenu. `Faders`, `FX`, `XY`, `Transpose` (its
  `Bend Glide` menu row) and `Launch` (its `Launch At` menu row) are enterable groups and activate their page too.
- Entering `Play` activates the saved page. Back, Fn + left column (layer select), and entering
  Build, Link, Shape, or System leave the Play overlay without changing the saved page. Layer
  selection does not move the menu. A Back that only finishes a menu row edit (any menu row, with or without a
  key) on the page's own menu (`FX`, `XY`, `Faders`) ends the edit and keeps the page.
- Grid releases on a Play page are consumed and never reach the active behavior.
- Aux bindings keep their targets; switching pages does not alter them.
- Every page dims the behavior tiles to a quarter and draws its markers on top. Fn
  navigation LEDs and overlay priority are defined in
  [Overlays and priority](../menu-and-controls-spec.md#overlays-and-priority).

## Mix

- Each column is an instrument. Grid row `y=0` toggles that slot's mute; grid rows `1..7` set its
  `Mixer > Volume` to `round(y / 7 × 100)`: grid row 1 is 14%, 7 is 100%. Play Mix cannot set
  0%; the menu, Aux or modulation can. Type `none` slots ignore presses; MIDI slots have no
  Mixer menu rows, so their volume grid rows ignore presses too while grid row 0 still mutes them. Mix and Pan
  presses go through the same edit as turning the menu row, so the menu row follows and an LFO or XY on
  the value wobbles around the new setting. Each press toasts the value it set: `I3 vol 57`,
  `B2 vol 57`, `Master vol 29%`, `I3 pan L5` or, bus-routed, `B1 pan L5`.
- Mute is live only: it is never saved and never marks the patch dirty. Boot and every patch load,
  Empty Patch included, start unmuted. Toasts read `I3 muted` / `I3 unmuted`.
- A muted internal instrument keeps its stored volume; the engine receives volume 0 from every
  volume path (Play Mix, menu, Aux, LFO/XY modulation, slot changes, full config syncs) until it
  is unmuted, which re-sends the effective volume. Volume grid rows still change the stored volume
  while muted. Held internal notes and one-shots keep running silently, so an unmute mid-note
  brings their tails back, like a mixer channel mute. A bus FX whose Source Tap is `Pre` hears
  its source before the fader, so a muted instrument still pumps a duck or opens a gate; with
  `Post` that stops with the mute.
- A muted MIDI slot sends no new note-ons; muting sends exact note-offs for its
  held external notes, and unmuting does not revive them. Note-offs still pass, so a key released
  while muted may send a harmless extra note-off. Another slot on the same MIDI channel keeps
  playing.
- Under `System > MIDI > Send MIDI` `All`, a muted internal instrument sends no MIDI copies:
  muting sends exact note-offs for its held copied notes, new notes and Drum/Sampler hits stay off
  MIDI out, and unmuting does not revive the held copies. The copy's bend and filter go back too,
  and unmuting sends the ones still held.
- LEDs: grid row 0 is green when active and red when muted. The volume marker sits at its rounded grid row
  clamped to `1..7` (low volumes show on grid row 1): green, or dimmed green while muted. `none` slots
  show dim gray on grid row 0 and at the marker; MIDI slots show only grid row 0, with `1..7` dark as on Route.
- Holding Shift switches the page to buses and master until Shift is released. Columns `0..3` are
  B1..B4 in the Pan page's bus colors (magenta, blue, green, yellow): grid rows `1..7` set the saved bus
  `Volume` on the instrument scale, and grid row 0 toggles a live-only bus mute (green active, red
  muted; `B2 muted` / `B2 unmuted`) with the same rules as instrument mutes: never saved, cleared on
  boot and every patch load, Empty Patch included, and the engine gets volume 0 for a muted bus from every bus
  volume path while the stored volume keeps changing. A muted bus's marker dims. Column 5 is the
  master (white): grid rows `1..7` set `System > Audio > Master Vol` through its menu edit and save System as
  a finished Master Vol edit does; it has no mute, so
  its grid row 0 has no marker. Columns 4, 6 and 7 have no markers either and keep the dimmed behavior
  tiles. Shift + press here never reaches the behavior or
  the param-mod lanes.

## Pan

- Each grid row is an instrument: `x=0` is hard left, `x=7` hard right. The stored scale is 33 positions
  (`0..32`, center `16`), shared with the menu and the audio engine.
- The eight columns map onto seven two-tile marker positions: column 0 stores `0` and lights 0+1;
  1 stores `5` (1+2); 2 stores `11` (2+3); 3 and 4 both store center `16` (3+4); 5 stores `21`
  (4+5); 6 stores `27` (5+6); 7 stores `32` (6+7).
- Pan writes the audible target. Direct instruments set `Mixer > Pan`. Bus-routed instruments
  set the bus `Pan` and keep their own, which comes back when Route is direct again (a bus takes
  its instruments in mono). Several instruments on one bus show synchronized markers at the bus pan.
- Marker colors follow the route: white for direct, magenta/blue/green/yellow for buses 1-4. `none`
  slots show a dimmed marker. MIDI slots have no pan: their grid row is dark and ignores presses, as on
  Route.

## Route

- Columns are instruments I1..I8 unless noted.
- Grid rows `0..4` set `Mixer > Route`: direct (white), B1 (magenta), B2 (blue), B3 (green), B4
  (yellow), the Pan page's bus colors. It is the menu route edit without moving the menu: the
  saved route changes, the patch is dirty, and the engine gets the new routing. Toast `I2 B1` or
  `I2 direct`. The current route is bright and the others dim; MIDI and `none` slots are dark and
  ignore presses.
- Grid row 5 is FX bypass, live only: columns `0..3` bypass the B1..B4 slot chains, columns `4..5` the
  Global FX slots 1 and 2; columns `6..7` are dark. Lit is effects on, dim is bypassed (bus colors,
  white for Global FX). A bypassed chain reaches the engine with every slot `none`; the saved
  slots are untouched. Toast `B1 FX bypassed` / `B1 FX on`, `G1 FX bypassed` / `G1 FX on`.
- Grid row 6 is empty.
- Grid row 7 is the source of every bus FX that listens to one (Duck, Gate, Filter Follow, Vocoder): pressing an
  instrument writes it into the saved `Source` of all of them, the same edit as turning each `Source` menu row, so
  the patch is dirty, autosave runs and the menu rows show it. Each keeps its own `Source Tap`.
  Toast `Duck source: I2 (3 ducks)` when all are ducks, `FX source: I2 (3 FX)` otherwise; with no
  such FX on any bus the press only toasts `No FX with a Source`. When all of them use the same
  instrument its column is red and pressing it does nothing; when they use different instruments
  each source column is dim red. A bus source (`B2`) is not shown on the grid row. Other audio
  instruments are faint red. MIDI and `none` slots ignore presses and are dark unless one of these
  FX uses them as its source.
- Bypass is never saved, never marks the patch dirty, and clears on boot and every patch load,
  Empty Patch included. One gate on the engine command path applies it to every bus slot, Global FX slot
  and full configuration the engine receives, so menu, Aux and LFO edits made meanwhile land in
  the saved config and reach the engine as soon as the bypass is undone. Toggling one resends only
  the chain it changes, which restarts that chain's effect tails: the bus's slots for a bus
  bypass, that slot for a Global FX bypass. A source press resends the slots that listen.

## Tempo

- Grid rows top to bottom:

  | Grid row | Columns 0..7 |
  |---|---|
  | 7 | Tap, then 50 55 60 65 70 75 80 BPM |
  | 6 | 85 .. 120 BPM in steps of 5 |
  | 5 | 125 .. 160 |
  | 4 | 165 .. 200 |
  | 3 | 205 .. 240 |
  | 2 | nudge -4 -3 -2 -1 +1 +2 +3 +4 BPM |
  | 1 | Swing A: 1 2 3 4 4 5 6 7 |
  | 0 | Swing B: 1 2 3 4 4 5 6 7 |

- A tempo tile or nudge sets `Link > BPM` through the same path as the menu edit, at once and
  phase-continuous: the clock keeps its position and runs on at the new rate. BPM stays in
  `40..240`. Toast: `Tempo 120`.
- Tap: the BPM is the average gap of the last four taps, set from the second tap on and clamped
  to `40..240` (`Tap 117`); the first tap only toasts `Tap`. Gaps more than a quarter away from
  their median are left out, so one missed or doubled tap does not pull the tempo; when no gap
  agrees with the others, only the newest counts and the older taps go, so two agreeing gaps at
  a new tempo take over. A gap over 2 s starts over.
- Swing grid rows set `Link > Swing A` and `Swing B` with Pan-style two-tile markers: value `n` lights
  columns `n-1` and `n`, so `4` lights the middle pair and both middle columns set `4`. Toast
  `Swing 4:5`. Equal values are straight.
- Under external sync the tempo, nudge and Tap tiles are dim and a press toasts `External sync`;
  Swing still works.
- LEDs: the exact BPM tile green, otherwise the nearest tile yellow; other tempo tiles dim gray;
  nudges dim blue (down) and dim magenta (up); swing markers white on dim gray. While playing, the
  Tap tile pulses with the Play key's beat flash: bright green on the downbeat, half green on
  other beats, dim green between them and while stopped.

## LFO

- Grid rows are the global LFOs `Link > Mappings > LFOs > LFO1..LFO8`, LFO1 on the bottom grid row. Every press goes through
  the menu edit of that LFO, so it is saved with the patch.
- Column 0 switches `Enabled` (`LFO3 on` / `LFO3 off`). An LFO without a target cannot be switched on,
  here or with its menu `Enabled` menu row: its tile is dark and a press changes nothing and toasts
  `LFO3: No binding`, as an unbound Aux encoder or fader does. The phase keeps running while off, so an
  LFO switched back on comes in at the same point as one that stayed on.
- Columns `1..7` set `Period` to `1/8`, `1/4`, `1/2`, `1/1`, `2/1`, `4/1`, `8/1`. Pressing the lit
  period again toggles its triplet (`1/4` and `1/4T`). Toast `LFO3 period 1/4T`. The phase is scaled
  to the new period, so the wave keeps its position.
- Shift + columns `1..7` set `Depth` to 15, 29, 43, 57, 71, 86, 100 (`LFO3 depth 43%`).
- LEDs: column 0 is green while enabled, brightening and darkening with the LFO's current value
  (updated with the playing display), dim gray while off, dark without a target. Period columns:
  the current straight period green, a triplet blue, the others dim green. While Shift is held the
  columns show depth instead: magenta up to the step that holds the current depth, dim magenta
  above.

## Faders

- Each column is a vertical slider; grid rows `0..7` stand for `0`, `1/7` .. `1` of its range, measured
  on the target menu row's encoder curve ([Numeric steps](../menu-and-controls-spec.md#numeric-steps)). A press
  sets that column's target to the grid row's value, Shift + press sets its second target, so the page
  drives 16 parameters.
- Each slider side has its own picked target, `Range Min`/`Range Max` and `Invert`
  (`Play > Faders > Fader n > Target`/`S+Target`): the bottom grid row gives Range Min, the top grid row Range
  Max, reversed when inverted. A new target, range or invert changes nothing until the next press.
- Each side's `Invert` is a mapping target for Aux turns, MIDI CC In, XY, layer X/Y and the other
  columns' sliders (`F3 Invert`, `F3 S+Invert` in the pickers); a mapped Invert applies at the next press.
- A press writes the value through the menu edit, like the Mix page sets Volume, so it saves,
  autosaves and takes the target from a held XY, layer axis or CC like one (last edit wins). The
  slider does not hold it: a menu edit, an Aux turn, the next CC or XY move, or a preset or patch
  load changes it freely afterwards. Sliders are not modulation sources and take no claim.
- Toast: `F3: Volume 57`, `S+F3: ...` for the Shift slider. A side without a target changes
  nothing and toasts `F3: No binding`; one whose target is not offered right now toasts `F3: Cutoff not active`.
- Targets, ranges and inverts are saved with the patch; a slider has no saved position.
- LEDs: each targeted column is a bar, bright up to the grid row nearest the value you hear (the held
  XY, layer axis or CC value while one owns the target, LFOs aside) and dim above it, green for the plain sliders and magenta while Shift is held. Columns without a
  target on the shown side, or whose target is not active, are dark.

### Action columns

- `Action Cols: 0..8` turns that many columns, counted from the right, from sliders into tiles.
  A slider in such a column keeps its target, but presses no longer set it and its Fader menu
  row hides. Each of the column's
  tiles holds one mapping:
  - `action`: a plain press runs `Action`, Shift + press runs `S+Action`, from the same list as an
    Aux click (the active layer's behavior actions and Restart Layer, Sample, Drum and MIDI Drum Assign
    per instrument, Assign FX, Drum Preview, CC Learn, the trigger probability, Delay
    Stamp, Note Mapping and Arp Pattern Assign, the [Launch](#launch) page's nine actions per layer, Rec Audio, Rec A+V, Stop) and through the same menu action. A behavior action or Restart Layer keeps the layer it was
    picked on and runs there whichever layer is active (`L5 restarted`, or `Tile: ` and the behavior action's name). If that layer's
    behavior does not offer it now (for Restart Layer: the layer has no behavior), or Sample Assign is on a non-sampler, the press only toasts
    `Tile: L5 Restart not active` (`S+Tile: ...` for Shift); an empty side, or an action-column
    tile with no mapping, toasts `S+Tile: No binding` (`Tile: No binding` without Shift). Otherwise the toast is `Tile: <action>` (`S+Tile: ...` for Shift),
    unless the action shows its own toast (the Assign FX prompt) or opens its
    confirmation.
  - `param`: a plain press steps `Target` up one menu step, Shift + press one step down, exactly
    like an Aux detent turn (normal step, no Fn), through the menu edit, so it saves and autosaves like
    a menu edit. The toast is `Tile: Volume 86` (`S+Tile: ...` for Shift), or
    `Tile: Volume not active` when nothing offers the target right now.
- Setup: in `Tile Map` pick `Type`, then the actions or the target, then `Assign` and press
  the action-column tiles. The toast is `Tile Map: press tiles to assign`; each press stamps the mapping
  as the menu rows hold it then (`Assigned`), pressing a tile that already holds exactly that clears it
  (`Cleared`), and Type `none` clears whatever it presses. Shift + press does the grid row's action
  columns (`row Assigned`), Shift+Fn + press the grid column. A press outside the action columns only toasts
  `Not an action column`. The mode stays until Back, like the other assignment modes. With `Action Cols` at 0 the Tile Map menu row hides.
  The Tile Map menu rows themselves are live only.
- Tiles and `Action Cols` are saved with the patch. Lowering `Action Cols` keeps the tiles of the
  freed columns, so they return when the columns do.
- LEDs: action tiles white, param tiles yellow, at half brightness, full while held (a release
  ends that even when the page was left while held); unmapped
  tiles dark. While `Assign` waits, unmapped action-column tiles are dim gray.

## Play FX

- Choose `FX Type`, edit its menu rows, then `Assign` and press the tiles. The toast is
  `FX <type>: press tiles to assign`, and each press stamps the FX as the menu rows hold it then and
  toasts `FX <type>` (pressing a tile that already holds the same FX clears it: `Cleared`). Shift + press
  does the whole grid row (`row FX <type>`), Shift+Fn + press the grid column. The mode stays until Back, like the
  other assignment modes; pressing a tile plays its FX again after that. The tile stores the
  type, `Insert`, and current parameter values. Type `none` clears whatever it presses.
- The editor remembers each `FX Type`'s menu rows: switching back brings them back, a first pick
  starts at the defaults, and `Load Defaults` resets only the selected type's menu rows; stamped tiles keep
  theirs (see [Typed slots](../menu-and-controls-spec.md#typed-slots)).
- `Insert` defaults to `master`. Options list `master`, then the FX buses, then the instruments.
  Insertion points: `instrument_n` on the instrument's outgoing signal before routing/pan; `fx_bus_n`
  on the bus output after its slot FX; `master` after the final mix. An instrument or bus insert
  is mono: the effect's left and right outputs are averaged before the instrument's pan or the
  bus's pan and spread, so Wash and Dub Throw sound wide only on `master`. Keeping them mono saves
  a stereo path per instrument and bus. Platform-core resolves grid
  semantics into audio commands; desktop forwards them without interpreting Play meaning; Rust runs
  the DSP.
- On the `fx` page, pressing a mapped tile starts its effect and releasing stops it, even when
  Back, a layer select, or a page switch left the page or a grid assignment started while it was
  held. At most two
  momentary FX types run at once (Play FX concurrency capability), one tile per type. A press of
  a third type is ignored with `FX limit: 2 at once`. A press of a type that already runs takes
  over: the older tile's effect stops, the new tile's starts and lights, and the older tile stays
  held underneath. Releasing the sounding tile while older tiles of its type are still held
  restarts the most recently pressed of them, which lights again (last press wins, like a mono
  synth); releasing a tile held underneath only drops it, with no audio change. For
  `pitch_shift`, `filter_sweep` and `hp_riser` on the same `Insert`, a takeover or fallback keeps
  the running effect and sends it the next tile's settings, so it glides from where it is to the
  new interval or cutoff over that tile's Slide In or Sweep In; releasing the last held tile of
  the type stops it as usual. For every other type, and for the same type on another `Insert`, a
  takeover or fallback reaches the engine as the sounding effect's stop followed by the next
  tile's start, so the release rules below apply to it.
  Toasts and menu rows show the display names (`Filter Sweep`, `Tape Stop`, `HP Riser`).
- The seven types after `pitch_shift` finish their release on their own, from a 5 ms crush fade
  to the dub_throw and wash tails. A press of the same type and Insert during that release takes
  it over instead of cutting it. Any other press that a releasing effect stands in the way of
  (the same type on another Insert, or a third effect) fades the oldest such tail out over 5 ms
  and starts; only two held effects, or a held one of the same type, turn a press down.
- LEDs: stutter yellow, freeze blue, filter_sweep green, pitch_shift magenta, tape_stop orange,
  reverse purple, trance_gate red, dub_throw deep blue, wash peach, hp_riser lime, crush rose.
  Assigned idle tiles are bright, active tiles add white, and tiles blocked by a limit are dimmed.
- `Aux Map` lists the Play FX params and `Assign` that auto-map to aux. Menu rows are editable but
  do not change the mapping target; they wear the same Aux caps as the live auto-mapped menu rows.
- While a tile of the selected `FX Type` sounds, changing one of its menu rows (a menu edit, an Aux
  turn, or an XY, layer axis or CC source on it) sends its new value to the sounding
  effect. The tile keeps its stored settings, so a takeover or fallback plays those again.

| FX Type | Menu rows | Behavior |
|---|---|---|
| `stutter` | Rate Mode `Hz \| note` (default Hz), Rate `1..32 Hz` (default 8, Hz mode) or Rate Note `1/32T..1/4` (default 1/16, note mode), Depth `0..100` (default 100) | Captures a short segment on press and loops it, and keeps it while held: a Rate or tempo change plays the next repeat at the new length, and a longer repeat runs on into the audio recorded after the slice. Rate sets segment length (longer at lower rates, at most 1 s); Depth sets wet mix. A ~2 ms ease-in and a loop-wrap crossfade prevent clicks. |
| `freeze` | Mix `0..100` (default 100), Release `10..5000` (default 500) | Captures the early sound burst (about a 120 ms injection window) into a long reverb tail that sustains while held with no new input, darkening and fading over a few seconds. On release the tail fades over Release, then the effect is removed. |
| `filter_sweep` | Cutoff `0..100` (default 84), Res `0..100` (default 0), Time Mode `ms \| note` (default ms), Sweep In `10..3000 ms` (default 120) and Sweep Out `10..3000 ms` (default 180) in ms mode, or In Note `1/32T..1/1` (default 1/4) and Out Note `1/32T..1/1` (default 1/8) in note mode | Starts fully open (about 20 kHz, inaudible) and sweeps to the target lowpass cutoff over Sweep In; on release sweeps back open over Sweep Out and is removed. A new target while held (a takeover or an edit) glides there from the current cutoff over Sweep In, evenly in octaves. Cutoff 0 targets 120 Hz (darkest) and 100 targets 8 kHz, evenly in octaves (84 is about 4.1 kHz). |
| `pitch_shift` | Mix `0..100` (default 100), Semitones `-24..24`, Cents `-100..100`, Slide In `10..3000 ms` (default 120), Slide Out `10..3000 ms` (default 180) | Pitch glides linearly in octaves; a new interval while held (a takeover or an edit) glides there from the current pitch over Slide In. The fixed `PITCH_FILL_FRAMES=1088` live-input fill and the fixed 10 ms wet/dry anti-click envelopes are independent of the slides. |
| `tape_stop` | Time Mode `ms \| note` (default ms), Stop `50..2000 ms` (default 700) and Start `10..2000 ms` (default 300) in ms mode, or Stop Note `1/16..1/1` (default 1/4) and Start Note `1/16..1/1` (default 1/8) in note mode | Plays the target from a 2 s capture ring whose read speed ramps linearly to zero over Stop while held, so pitch and speed fall together; the last 15 % of the slowdown fades to silence. On release the speed ramps back to one over Start (from the live input if the tape had stopped), then a 10 ms crossfade hands back to the dry signal. |
| `reverse` | Mix `0..100` (default 100), Length Mode `ms \| note` (default ms), Length `50..1000 ms` (default 250, ms mode) or Length Note `1/32T..1/4` (default 1/8, note mode) | Passes the dry signal while it captures one Length after the press, then plays each latest Length backwards, window after window. A new Length (an edit, or a note value at a new tempo) takes over at the next window. Windows overlap by a 5 ms crossfade, and the wet mix ramps in and out over 10 ms. |
| `trance_gate` (`gate`) | Rate Mode `Hz \| note` (default note), Rate `1..32 Hz` (default 8, Hz mode) or Rate Note `1/32T..1/4` (default 1/16, note mode), Depth `0..100` (default 100), Smooth `0..100` (default 20) | A square volume chop, open for the first half of each Rate period and starting open at the press. Smooth sets the smoothstep edge length (at least 1 ms, at most a quarter period). Depth eases in and out over 5 ms. |
| `dub_throw` (`dub`) | Mix `0..100` (default 40), Time Mode `ms \| note` (default note), Time `50..2000 ms` (default 500, ms mode) or Time Note `1/16T..1/2` (default 1/4, note mode), Feedback `0..90` (default 55) | Sends the target into a stereo pair of bus delay lines while held and adds the echoes to the dry signal. On release the send closes over 5 ms and the echoes trail off; the effect is removed once a whole delay time has passed below -80 dB, or fades out over 1 s once it has rung for 10 s. |
| `wash` | Mix `0..100` (default 60), Size `0..100` (default 80), Release `100..8000` (default 2500) | Diffuses the target into freeze's comb network at twice the size, with Size setting the feedback, and swells the wet mix in over 250 ms while held. Unlike freeze it keeps taking input. On release the send closes and the tail fades out over Release, then the effect is removed. |
| `hp_riser` | Cutoff `0..100` (default 60), Res `0..100` (default 30), Time Mode `ms \| note` (default ms), Sweep In `10..8000 ms` (default 2000) and Sweep Out `10..3000 ms` (default 150) in ms mode, or In Note `1/32T..4/1` (default 1/1) and Out Note `1/32T..1/1` (default 1/8) in note mode | filter_sweep's highpass counterpart: from fully open (20 Hz) it rises evenly in octaves to the target over Sweep In, with the resonance following, and sweeps back open over Sweep Out on release. A new target while held (a takeover or an edit) glides there from the current cutoff over Sweep In, evenly in octaves. Cutoff 0 targets about 80 Hz, 100 about 8 kHz. The wet path blends in over the first tenth of the sweep. |
| `crush` | Mix `0..100` (default 100), Bits `1..16` (default 6), Downsample `1..32` (default 6) | The bus bitcrusher on each channel: bit depth plus sample-and-hold rate reduction. The mix eases in and out over 5 ms. |

Stutter's Rate Mode, trance_gate's Rate Mode, the Time Mode of `dub_throw`, `filter_sweep`, `hp_riser` and
`tape_stop`, and Reverse's Length Mode work like a bus Delay's Time Mode: Hz or ms sets a fixed
rate or time, note a note value; only the matching menu rows show. One Time Mode switches both of a
type's times. Switching to note keeps the Hz or ms values; switching from note back to Hz or ms
writes each fixed menu row the rate or time its note played at the clock's tempo (in whole Hz or ms,
inside the menu row's range), so the effect keeps its speed. A control on a hidden Hz or ms menu row moves
nothing until the Mode goes back. Then a CC or X/Y slot lands the value it holds there, an LFO
moves around whatever the menu row lands on, and an Aux turn or a Fader, which stored nothing, leaves
the rate or time the note played. A note value longer or shorter than its ms menu row
allows plays at that menu row's end, as a note Delay does, in the sweeps, Tape Stop and Reverse. Dub
Throw's Time Note is not clamped: a 1/2 at the slowest tempo is 3 s, past its 2000 ms menu row. At 120 BPM the default rate and note of
stutter, gate and dub match; the length types default to ms, so their notes only sound once you
switch. In note mode they follow the tempo the clock plays (the set BPM with any LFO on it, or under external sync the
measured incoming clock). The `Retiming` rule in
[Transport](../menu-and-controls-spec.md#transport) says what each does when the tempo moves
while it sounds, a let-go Dub Throw's ringing echoes included.

The `ms` menu rows use the curved time steps from
[Numeric steps](../menu-and-controls-spec.md#numeric-steps).

## Trigger Gate

- Sets each layer's trigger mode (`Link > Lx > Trigger Prob. > Mode`) from the grid, so the mode is
  saved with the patch like a menu edit. It does not edit the saved per-tile probability map.
- Grid rows are layers in Fn-navigation orientation: bottom grid row is layer 1.
- Columns `0..2` set that grid row's layer to `0%` (magenta), `custom` (yellow), or `100%` (green). The
  selected mode is bright, the other two dim. Setting a layer to `0%` releases its held notes like
  the `Shift+Fn` toggle below, those a finger or a MIDI key holds too; a new press still plays. A
  press toasts `L3 gate Custom`, as the `Shift+Fn` toggle does. `none` layers are dark and ignore
  presses, as on Rate. Shift + press sets every layer that has a behavior to the pressed tile's mode, as on
  Launch, toasting `All gates Custom`.
- Columns `3..4` are an unassigned gap. The bottom grid row's columns `5..7` are always-bright all-layer
  actions without Shift: every layer that has a behavior to `0%`, `custom`, or `100%`, toasting
  `All gates 100%`; a `none` layer is left alone, so a behavior put there later plays.
- Filtering per layer: `zero` blocks all triggers, `full` passes all, `custom` uses the stored
  per-tile probability map with that layer's `Low Prob` and `High Prob`. Triggers mapped to
  `note off` always pass while that layer's `Always Note Off` is on (the default), so a gated layer
  still releases its held notes. With it off they are filtered like any other trigger, on every
  instrument, so a note on a Hold instrument can sound on, and a key in the layer's Arp can keep
  striking, One-Shot instruments included, until a later note-off of its key, Stop, Panic, a patch
  load or a drain of the layer, such as its gate going to `0%`, ends it. Turning the menu row back on
  ends none of them by itself.
- `Shift+Fn` + left-column layer toggles that layer between `0%` and its previous mode without
  rewriting the map or changing the active layer. The previous mode is the one the layer had when
  it last went to `0%`, whatever closed it (this toggle, the page, the all-layer tile, the menu or
  a binding); `100%` when it was loaded at `0%`. Note release on disable is described in the
  [Cheat Sheet](../menu-and-controls-spec.md#cheat-sheet).
- While Fn or Shift+Fn is held, a layer at `0%` shows magenta in the layer column (bright where it
  would be blue, dim where it would be green), so gated layers are visible from any page.

### Probability map

- Stored per layer under `Link > Lx > Trigger Prob.`. Its `Assign` edits the saved four-state map
  for that layer: each press cycles `zero -> low -> high -> full -> zero`; Shift + press applies to a
  grid row and Shift+Fn + press to a column. It toasts the odds it painted: `25%`, `row 25%`, `col 25%`.
- LEDs: black `0%`, green `low`, yellow `high`, magenta `100%`.
- `Link > Lx > Delay Stamps > Assign` paints Delay Stamps the same way (see
  [Link](link.md)); LEDs blue, magenta, yellow and green for stamps 1 to 4, black for none.

## Launch

Pauses, restarts and syncs single layers, their behaviors or their scan lines, and turns scan lines
around. A layer has two parts, each with its own steps, its own start and its own pause: the behavior,
which [Step Rate](link.md#events-and-scanning) moves, and while the layer scans the scan line, which Scan Unit moves.

- Columns 1 to 7: grid rows are layers in Fn-navigation orientation, the bottom grid row is layer 1.

  | Column | Press | Shift + press | Color |
  |---|---|---|---|
  | 1 | `Pause Layer` | - | green, red while everything the layer has is paused |
  | 2 | `Pause Behavior` | - | green, red while paused |
  | 3 | `Pause Scan` | - | green, red while paused |
  | 4 | `Restart Layer` | `Sync Layer` | dim white, yellow while either part is out of time |
  | 5 | `Restart Behavior` | `Sync Behavior` | dim white, yellow while out of time |
  | 6 | `Restart Scan` | `Sync Scan` | dim white, yellow while out of time |
  | 7 | next Link `Scan Dir` | previous `Scan Dir` | blue forward, magenta reverse, white ping-pong |

- Column 8: the top tile is All, bright green while held; the bottom three pick `Launch At`, from top to
  bottom `bar`, `beat` and `step`, the current one bright green, the others dim. The four between are dark.
- A tile that would do nothing is dark: every tile of a `none` layer, the scan tiles of a layer that does not
  scan.
- `Pause`: the part stands still. After it, it goes on exactly where it stopped, and its start moves along
  by the length of the pause, so it is then as much later than the song. While the scan line is paused
  its layer is silent as the behavior moves on; while the behavior is paused the scan line reads the tiles
  that stand there, presses included. Pause Layer pauses both parts if one still runs, and lets both go on
  if both are paused.
- A layer that does not scan has only one part: `Pause Behavior`, `Restart
  Behavior` and the like do there what the action for the whole layer does (`L2 paused`). So a scan switched on
  later is paused if the layer is, and its tile shows it. When a scan is switched off, only
  what the behavior was doing counts: paused, the layer is paused, else it plays on.
- `Restart`: the part starts from its first step, there, and its start is there from then on. A paused part
  goes on. The behavior starts its world over as `Restart Layer` in Build does: what the player drew,
  recorded or pressed into a pattern stays, a growing world is fresh. With Advance on, a Sequencer goes
  to page 1, 1; with it `Off` the picked page stays. Restart Scan touches no tiles and no count. Restart
  Behavior leaves the scan line alone: where it is, the note it has sounding and what it read last, so a tile
  still lit reads as Stays On and one gone dark as Tile Off.
- `Sync`: the part goes to where it would be had it run as it is now since Play, and its start is the song's
  again. A paused part goes on. Tiles stay, also a growing world's: only its `Interval` is put
  in time, and with Advance on a Sequencer goes to the page due.
- `Scan Dir`: the line turns around where it is, at `step`, `beat` and `bar` alike, and reads the column (or grid row)
  it just read again, as a ping-pong does at its ends. So a line at Scan Unit 1/8 turned on every bar plays what
  `ping-pong` plays. Each press goes one direction on from the one that waits; back at the one that plays
  nothing waits. It edits `Link > Lx > Scanning > Scan Dir`, whose menu row follows when it lands. In
  that menu row, or from a binding, Scan Dir is an edit like any other (see
  [link.md](link.md#events-and-scanning)): the line goes where it would be had it always run that way.
- `Launch At` (`play.launch.launchAt`, saved with the patch as `runtimeConfig.launchAt`, default `bar`, a
  mapping target) says when a press lands while the transport plays: `bar` and `beat` on the song's next bar
  or beat; `step` on the next multiple of the part's own step length counted from the song's start, also for a paused part.
  A press for the whole layer lands each part at its own step. A press keeps the `Launch At` it was
  made with. It also times the [Rate](#rate) page, and a Sequencer's page picks from
  anywhere, with its Step Rate for `step`.
- A press that waits toasts `L3 waits for bar`, its tile blinks and the queue mark turns on the OLED.
  Each part has one waiting press: the newest takes the place of the one before, whatever
  it is, and a press for the layer counts for both parts. The same press again, from any control, takes it
  back (`L3 canceled`). The blinking tile shows what comes: for column 4 to 6 white a restart, yellow
  a sync, else the color it will have.
- While Stopped, paused, or waiting for an external clock's first pulse, a press acts at once. A part
  restarted while the transport is paused plays its first step on its next step in the song once Play goes on. What
  waited when the transport was paused goes on waiting. Stop drops waiting presses, while a waiting rate, Scan Dir
  or page comes in at once. An external resync or an accepted MIDI Start counts as a bar: all that waits lands
  there, then every part starts from the top. A patch load drops everything.
- What waits for one moment lands before the steps there play: the behavior's press, the line's,
  then a picked page, which so plays also with `Advance` on.
- While All is held, a press acts on every layer it applies to (`All wait for bar`, then `4 layers paused`).
  The pressed tile decides: with Pause every layer goes to the state the pressed one goes to, and with Scan Dir to
  its direction. Pressed again, it takes that action back on every layer, but what it had replaced there, such
  as a waiting `Restart`, does not come back. Leaving the page lets go of All.
- Pausing the part that plays the layer's notes, restarting both parts at one moment, and restarting the behavior of a
  layer that does not scan end the layer's own notes. Tiles and Notes In keys that are down,
  and the Arp on them, play on. A key held on Keys at Quantize `step` sounds again from the next step.
- Stop puts every part at the top, and Play starts them together, in time. Pauses last over
  Stop, Play and a behavior pick; they are never saved, and a patch load clears them. A part paused through
  Stop stands on its first step.
- In time is judged by the place of the line, the page and its count, the loop and the `Interval`, each within its
  own round, not by when the part started: a layer restarted eight bars late can be in time. A
  pattern goes by all its steps since Play, as its tiles can change from one `Cycle` to the next. A
  paused part shows no yellow.
- A press on a paused Looper is not recorded. With a Sequencer's `Prepare` on, all of these act on the
  page that plays; the page seen stays.
- Toasts as a press lands: `L3 paused`, `L3 behavior paused`, `L3 scan paused`, `L3 playing`, `L3 restarted`,
  `L3 scan restarted`, `L3 in time`, `L3 scan reverse`.
- The nine actions are click actions too (`Launch` group in the pickers of Aux clicks and Faders tiles, one
  group per action listing `L1`..`L8`), and work the same there. On a layer it does nothing on, a
  bound one only toasts `L2 Restart Scan not active`.
- `Restart Layer` in Build and Shift + Back is not one of them: it acts at once, whatever
  `Launch At` says, wakes nothing, and joins in time (see [build.md](build.md)).
- The Arp's `synced` turns stay counted from Play and the global LFOs run on, whatever a layer does here.
- While Fn or Shift+Fn is held, a paused layer (both parts, or the one it has) shows red in the layer column, bright where it
  would be blue, dim where it would be green, before the magenta of a closed gate.
- Fn + Main turn (single step) steps the parts that are not paused; where the part that plays a
  layer's notes is paused it only toasts `L3 is paused`.

## Transpose

- The left column turns transpose on or off per eligible layer (`L3 transpose off`); Shift + left column turns it on or
  off for all eligible layers (`Transpose all on` / `Transpose all off`). Both act on the same
  on/off, so a layer's own tile turns it back on after `Transpose all off`.
- Columns 1..7 form a three-octave piano: white keys on grid rows 1/3/5, black keys on grid rows 2/4/6, octaves
  -1/0/+1. Center C at `x=1, y=3` is no transpose. A press sets the offset for every eligible layer
  that is on and toasts `Transpose <±n>`, the one already set too; with no layer on it does nothing.
- A layer is eligible when any of its Link mappings that sends `note_on` or
  `note_off` plays a Synth, FM, or Plucked slot, an enabled MIDI slot, or a Sampler or Drum slot with
  `Follow Transp.` on. Offsets
  apply after mapping and before routing. Sampler and Drum tiles shift only when their
  `Follow Transp.` is on.
- LEDs: left column green (on), dim gray (off), dark (ineligible). Keys: the active offset green, center C white, other offsets dim
  blue.
- The top grid row (`y=7`, columns 1..7) is a hold-to-bend strip, not a transpose key: `x=4` is no bend,
  `x=1..3` bend down by 100/67/33 % and `x=5..7` up by 33/67/100 % of each slot's `Bend Range`.
  Holding glides in over `Bend Glide` (the page's one menu row, 0..1000 ms, default 80, `Off` at 0,
  saved with the patch) and toasts `Bend <±n%>` (`Bend +0%` in the middle); release springs back over 15/8 of it (150 ms at
  the default). At `Off` both are instant. A menu row edit, an Aux, CC In, fader or XY mapping applies
  from the next press or release. It
  bends the slots the layers that are on play (their Link note mappings, under the
  same eligibility as Transpose), sounding notes included, and adds to the wheels' bend
  and the slot's `Bend` menu row. A MIDI Inst. slot sends it as a pitch bend on its channel, scaled to
  the full bend, and Send MIDI `All` mirrors an internal slot's bend, both along the same glide. LEDs: the strip dim blue, `x=4` white, the held column green. The strip's position is not saved.
- A transpose shifts only notes pressed after it. Held notes keep sounding as they started, and
  each one's note-off, the note as played, still ends it; Stop and the other drains end them as
  usual.

## Rate

- Grid rows are layers in Fn-navigation orientation: bottom grid row is layer 1.
- Columns `0..7` set that layer's `Build > Step Rate` to `1/32`, `1/16T`, `1/16`, `1/8T`, `1/8`,
  `1/4T`, `1/4`, `1/2`, saved with the patch as from its menu row. While playing, a press waits for the
  [Launch](#launch) page's `Launch At`, counted for `step` in the steps the layer has now. The new rate comes in
  in time: the behavior goes where it would be had it always run at it from its own start. Toast `L3 waits for bar`,
  then `L3 rate 1/8`, or only that when it acts at once. The menu row follows when it lands.
- On a scanning layer the Step Rate tiles set how often its world moves, and Scan Unit in the Shift view
  how often the line does. Neither moves the other.
- Shift view: while Shift is held the same columns show and set each layer's Scan Unit instead. Toast
  `L3 scan 1/8`. Layers whose Scan Mode is `none` are dim; a press on one toasts `L3 not scanning`
  and changes nothing (the page never turns scanning on). Releasing Shift returns to Step Rate.
- The lit tile of a layer is [`Sync Behavior`](#launch), in the Shift view `Sync Scan`.
- What waits blinks, a new rate or the lit tile, and pressing the blinking tile again takes it back
  (`L3 canceled`). A press here is the part's one waiting press, as on the Launch page: the newest, also a Pause or
  Restart from there, takes the place of the one before.
- LEDs: the current value bright, the others dim; straight values green (Step Rate) or white
  (Scan Unit), triplets blue in both views. A layer on a value outside these eight (`1/32T`, `1/2T`,
  `1/1T`, `1/1`) shows no bright tile. `none` layers are dark and ignore presses.

## XY

- The full grid is a continuous two-axis surface. A press normalizes its X,Y over `0..1` (full
  width and height, no margin) and drives the global targets in `Play > XY > X Axis`/`Y Axis`.
- Targets come from the shared parameter picker
  ([Parameter target pickers](../menu-and-controls-spec.md#parameter-target-pickers)) and are stored
  under `runtimeConfig.xy`. XY is a global Play source, separate from per-layer Link axis slots.
- With neither axis bound, a press moves only the marker and toasts `XY: No binding`, as an unbound
  Aux encoder or fader does.
- `Release: sample-hold` keeps the last values after lifting; `reset-center` returns X and Y to 0.5.
- `Invert X`, `Invert Y`, `Glide` and `Release` are mapping targets for Aux turns, Faders,
  MIDI CC In and layer X/Y (not the XY axes themselves, not LFOs); a mapped change takes effect
  at the pad's next touch or move.
- `Invert X`/`Invert Y` use `value = 1 - norm`, so left (X) or bottom (Y) becomes max. Inversion
  retargets only the affected mapped axis through the Glide; the visual marker is never
  inverted.
- `Glide` (saved as `smoothingMs`) is `Off` at 0, otherwise 1–5000 ms on the curved time steps from
  [Numeric steps](../menu-and-controls-spec.md#numeric-steps). Raw markers follow the press
  immediately, while each mapped normalized axis glides independently from its current value without
  overshoot, before target range/step conversion. Numbers glide, such as Volume, Attack, Octave or a
  lane's To. A choice, a switch and a number that only names something (a page, a pattern, Random
  Seed, a MIDI channel, a note length) take the pressed value at once, and the center's with
  `reset-center`: a press from Page X 1 to 4 brings in no page between. Elapsed time is monotonic.
  `sample-hold` lets an active glide finish after release; `reset-center` moves the marker to center
  at once and glides mapped axes to 0.5.
- Shift + press latches that position: after release the marker and the axes stay there even with
  `reset-center` (with `sample-hold` it behaves like the normal hold), and the glide runs as usual.
  A plain press clears the latch and behaves as above. The latch is live only: never saved, never
  marks the patch dirty, and clears on boot and every patch load, Empty Patch included; the
  marker and the axes return to the center.
- Releasing the pressed tile ends the touch even when Back, a layer select, or a page switch left
  the page or a grid assignment started while it was held; other tiles' releases do not.
- LEDs: the touched tile is bright white while pressed, and stays bright white while latched.
  After release, `sample-hold` leaves a dim gray marker at the held value and `reset-center` a
  dimmer gray marker at center.

## Recording

- `Rec Audio`, `Rec A+V` and `Stop` run without confirmation. Their menu row keys are
  `play.recording.audio`, `play.recording.audioOled` and `play.recording.stop`; as Play actions an
  Aux click or a Faders action tile can run them (the click pickers' `Recording` group, or Fn +
  click Aux on the menu row), saved under their wire names `recording.startAudio`,
  `recording.startAudioOled` and `recording.stop`. Entering the group leaves the Play page as it
  is.
- `System > Recording > Max Time` (`runtimeConfig.recording.maxMinutes`, `1..120`, default `10`)
  limits both formats.
- `Rec Audio` emits `RuntimePlatformEffect::RecordingStartAudio { max_minutes }` and writes a
  44.1 kHz stereo signed-16 little-endian PCM WAV of the final internal stereo mix.
- `Rec A+V` emits `RuntimePlatformEffect::RecordingStartAudioOled { max_minutes }` and writes an
  AVI with 272x128 lossless PNG-frame video (`MPNG`) at 20 fps plus the same PCM audio. The frame is
  the OLED on the left, the four NeoKeys as a bottom-aligned 16-pixel column in the middle (black
  back/play/shift/layer glyphs), and the 8x8 grid on the right as 16-pixel blocks, with LED colors at
  full brightness. Audio is the master clock: each video frame advances every 2,205 audio frames,
  and accepted OLED frames and LED colors hold between updates.
- `Stop` emits `RuntimePlatformEffect::RecordingStop`, finalizes either format, and is safe when
  idle. On the boards and the desktop the writer finishes the file in the background, so
  playback timing is untouched; the disc clears and the toast appears once the file is saved.
- Both formats capture only the final internal stereo output; external MIDI instruments are not
  recorded.
- Toasts: `Recording started`; `Recording is already running` for a duplicate start; `Last take
  is saving` for a start while the last take's file is still being written, which starts nothing (a
  file that never finishes, as on a stuck card, keeps Rec refused until a restart); `Recording
  saved` or `Recording incomplete` on manual Stop; `Max time: saved` on a clean max-duration finish;
  `Max size: cut short` when an Audio+Video take reaches the 3.5 GB file cap and is cut there;
  `No recording to stop` when `Stop` runs with no take going. These results show as toasts only: the
  full-screen `CAN'T RECORD` screen is for a take that failed to write.
- Recording does not keep the OLED awake. The normal `OLED Sleep` timer applies, and an Audio+Video
  take records all-black frames (OLED, keys, and grid) while the screen sleeps.
- Roots are fixed per host adapter: desktop uses the Tauri Audio/Music directory under
  `Octessera/recordings` (WAV) and `Octessera/screen-recordings` (Audio+Video); Raspberry uses
  `/home/pi/recordings` and `/home/pi/screen-recordings`; Orange uses
  `/var/lib/octessera/recordings` and `/var/lib/octessera/screen-recordings`.
- A reserved `.partial.*` file becomes `.wav`/`.avi` after successful finalization, or
  `.incomplete.wav`/`.incomplete.avi` after audio gaps or audio ingress overflow. A dropped screen
  frame only holds the previous picture and is logged. Failed workers, and a take not finished within
  ten seconds of Reboot, Shutdown or an app restart, keep the partial file, and
  existing takes are never replaced.
- At startup each board and the desktop list the `.partial.wav` takes in the Audio folder and the
  `.partial.avi` takes in the Audio+Video folder, then a background thread saves them as
  `.incomplete.wav`/`.incomplete.avi`: a WAV gets its sizes from the file length, an AVI its sizes
  and `idx1` index from the whole chunks present, both dropping a torn tail. A file the recorder did not write,
  or one whose final name is taken, stays as it is; each result is logged. The desktop also
  leaves a take that another running instance still has open.

## Persistence

- Saved with presets and the default patch: the selected Play page, BPM and swing, the FX page
  config and tile
  assignments, instrument volumes and pans, per-layer trigger mode, `Low Prob`/`High Prob`, the
  probability map, the global X/Y bindings, X/Y glide, invert flags, and release behavior, and the
  Faders slider targets, `Action Cols` and the action-column tiles.
- Not saved: the active Play overlay on load/startup, the XY latch, Mix instrument and bus mutes, Route FX bypass, paused layers and presses that wait for
  Launch At, Tap history, Transpose
  selections/enabled state/offsets, the
  live X/Y touch (`playXyTouch`), active momentary FX, assign modes, held modifiers, and other temporary
  overlays, and the Faders Tile Map menu rows.
- Every patch load, Empty Patch included and whether or not it changes the patch, stops playback
  as Stop does and ends all live-only Play state at once: held Play FX, held tiles and their
  notes, Mix instrument and bus mutes, Route FX bypass, the XY touch and latch, Transpose, paused
  layers, what waits on the Launch and Rate pages, and the Tap history.
