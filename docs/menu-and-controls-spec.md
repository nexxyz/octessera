# Menu and Controls Spec (Authoritative)

This is the contract that the native runtime, the two Pi boards, and the desktop simulator are built
and tested against. It runs long because a hardware detent and a simulator keypress have to do the
same thing, down to the toast text.

## How the spec is split

| File | Owns |
|---|---|
| This file | Controls and modifiers, value editing, OLED and LED presentation, overlay priority, aux bindings, modulation, save/load, and the native behavior contract |
| [`menu-tree-spec.md`](menu-tree-spec.md) | Root menu, tree notation, and the index of section trees |
| [`menu-tree/build.md`](menu-tree/build.md) | Build tree, behavior categories, per-behavior config menu rows, behavior notes |
| [`menu-tree/link.md`](menu-tree/link.md) | Link tree, event mapping and timing, LFOs, MIDI CC In, Arp, X/Y axis slots, Aux Mappings |
| [`menu-tree/shape.md`](menu-tree/shape.md) | Instruments, FX buses, global FX, routing, sample and drum assignment, sample slot start, loops and loop fade |
| [`menu-tree/play.md`](menu-tree/play.md) | Play pages, their grid layouts, Play FX, XY |
| [`menu-tree/system.md`](menu-tree/system.md) | System tree per platform and every System setting and action |

All seven files are one spec. Each statement lives in one file and the others link to it. Any
control, menu, runtime, or parity-affecting change updates the file that owns the statement in the
same commit.

Data sources the spec relies on:

- Help copy: `resources/menu-help-texts.tsv`, with the required header row
  `id path key kind title line1 line2`. Each TSV line matches a menu entry and supplies a title plus two
  short text fields. Keep one idea per field; the runtime joins and wraps them for the display.
  Every submenu, parameter, action, and non-file selector must resolve to an entry, and native tests
  fail on missing coverage. Behavior selector leaves use behavior-specific help, behavior category
  menu rows use the stable `behavior.category.*` keys, parameter-picker leaves resolve to the target
  parameter's help, and dynamic file menu rows (sample browser files and folders) keep their `sample.*`
  action help.
- Platform dimensions and limits: `resources/platform-capabilities.json` (layer count, instrument
  count, sample slots, bus count, global FX slots, aux encoder count, Play FX concurrency, scan
  section counts, OLED size, pan positions). Generated TypeScript and Rust constants must match it.
- Display palette: `resources/display-palette.json`. Generated CSS and Rust constants must match
  it. See [Palette](#palette).
- Shipped defaults, including the factory patch that `Factory Patch` restores: `config/defaults/base.json`
  with the `desktop.json` and `pi.json` overrides, which `playback-runtime` applies when it embeds
  the base; the overrides hold device-local brightness only. The factory Life
  colony in L1 is pinned by `crates/playback-runtime/src/native_runner/tests/fixtures/factory_life_layer.json`.

## Cheat Sheet

| Combo | Function | Notes |
|---|---|---|
| Shift + Space | Stop | Internal sync: stop/reset, silence the internal audio and end every held note, fingers' and keyboard keys' too ([Transport](#transport)). |
| Shift + Space (external sync) | Resync arm | Arms a one-shot resync at the next 96-PPQN (one-bar) boundary. Playback and the grid continue; at the boundary the transport origins reset to zero and the arm clears. Armed while a downbeat is still to come, after Play from Stopped, an accepted MIDI Start, or a Continue from Stopped, it lands on that downbeat, which is the next boundary. |
| Shift + Back | Restart layer | Does what the layer's Build `Restart Layer` does: its world starts over with the settings the menu shows, and what the player made stays (see [build.md](menu-tree/build.md)); its scan line and what it counts keep their place in time. Pressed tiles and Notes In keys sound on. Nothing happens on a layer without a behavior. |
| Shift + Fn | Combined modifier | Acts as its own logical button. Fn and Shift functions are inactive while both physical buttons are held. |
| Combined modifier + Main press | Context help | Opens help for the highlighted menu entry. |
| Fn + Main press | Aux mappings modal | Opens the scrollable mappings modal from anywhere, stopped or playing. Holding Fn alone does not open it. |
| Fn + Main turn right, outside edit | Single step | While paused or stopped, advances exactly one behavior generation, and a scan line one step, and stays paused/stopped. While playing, shows `Pause first`. Turning left is consumed with no action. What is paused on Play's Launch page stays put; where that is the scan line, or on a layer that does not scan the behavior, it only toasts `L3 is paused`. Numeric edit takes priority over this gesture. |
| Main numeric edit turn | Normal/fine value change | A plain turn moves in normal steps, Fn in fine steps, with or without Shift: Shift+Main is normal and Shift+Fn+Main is fine. Fn does not change enum, bool, or text edit turns. |
| Aux1–3 numeric turn | Normal/fine bound value change | In the normal custom/auto-map target, a plain turn moves in normal steps and an Fn turn in fine steps. In the shifted custom/auto-map target, Shift is normal and Shift+Fn is fine. |
| Fn + Space | Reset stop | Stops/resets as Shift + Space does, under any sync. Takes priority over sample preview. |
| Combined modifier + Space | Reserved | No-op. |
| Fn + leftmost grid column | Select layer (1..8) | Makes that layer active and leaves any Play overlay. The menu position does not change. Tiles held on the old layer let go at once ([live presses](#trigger-types)). |
| Combined modifier + leftmost grid column | Layer trigger gate toggle | Toggles that layer between `0%` and its previous trigger mode without changing the active layer. Turning a layer to `0%` releases every key held on the instruments its note-on menu rows play, whoever pressed it (other layers, Keys, the Looper and a MIDI keyboard too), lets go of its Arp's keys and stops its pattern; a new press, by finger or MIDI key, plays while the gate is shut, as the gate never filters a live press; the key or tile that played a released note sends no second note-off when it lets go; a One-Shot sound still playing ends too, whatever its Note Off says. The Play Trigger Gate page and `Link > Trigger Prob. > Mode` do the same when they set a layer to `0%`. While the gate is closed, triggers mapped to `note off` still pass while the layer's `Link > Trigger Prob. > Always Note Off` is on (the default) and are blocked like the rest while it is off, on every instrument. Other layers are unaffected, and re-enabling does not resurrect released notes. |
| Fn held | Navigation LEDs | Left column: blue = active layer (or, while a Play page is active, every configured layer), green = configured layer, dim gray = `none` layer. A layer whose trigger mode is `0%` shows magenta instead of blue and dim magenta instead of green; one paused on Play's Launch page (behavior and scan, or the one of them it has) shows red and dim red instead, gated or not. See [Grid overlays](#overlays-and-priority). |
| Fn + rightmost grid column | Select technical Play page | Selects and activates the technical-bank page on that grid row and moves the menu to it ([banks](menu-tree/play.md#pages-and-navigation)); in the performance view the menu stays at root. Free grid rows do nothing. It never exits Play; Back (or Fn + Back, which never opens the performance view) or Fn + leftmost column leaves the Play overlay. |
| Combined modifier + rightmost grid column | Select musical Play page | The same for the musical bank. |
| Combined modifier held | Musical navigation LEDs | Shows the layer column, with the same colors as Fn held, and the musical page column. |
| Fn or combined modifier + other tile, Play page active | Nothing | The navigation overlay hides the page, so the press neither edits the page nor reaches the behavior. Without a Play page, Fn + tile still goes to the behavior. |
| Any Assign + Shift + tile | Grid row stamp | Stamps the current selection on the whole world-space grid row. |
| Any Assign + combined modifier + tile | Column stamp | Stamps the current selection on the whole column. Arp Pattern has no column fill; its Shift press sets all eight steps. The Tile Map fills only the action columns. |
| Back on the root menu | Performance view | With `View on Back` on and no popup, help or assignment mode open, opens the full-screen [performance view](#performance-view). Back closes it onto the same root menu row. |
| Fn + Back | Back without the view | Goes back as Back does but never opens the performance view, so on the root menu it leaves an open Play page. |
| Fn + Aux press | Alternate aux binding | Binds the focused number, choice or on/off menu row, such as an instrument's Auto Label, as that aux Turn target, or the focused action as its `!` press target; a System setting or action is refused. |

## Control Mapping

Simulator keys are physical key positions, the same as the [USB-host keyboard](#usb-host-keyboard)
map, so they work on any layout.

| Control | Simulator key | Function |
|---|---|---|
| Main encoder turn | ← ↑ / → ↓ | Move cursor / adjust values |
| Main encoder press | Enter / Numpad Enter | Enter group / enter or exit edit / trigger action |
| Back button | Backspace / Esc | Go back / exit edit / Restart Layer (with Shift) |
| Space button | Space | Play / Pause |
| Shift + Space | Shift+Space | Stop/reset, cutting every sound; under external sync, arms the next 96-PPQN boundary instead |
| Fn + Space | Ctrl+Space | Reset stop, cutting every sound |
| Shift + Fn + Space | Shift+Ctrl+Space | Reserved no-op |
| Shift + Back | Shift+Backspace / Shift+Esc | Restart Layer |
| Grid tile | 32 grid keys, Left Alt for the top half | Press and release a tile, like the NeoTrellis |
| Aux encoder 1-3 turn | `1`/`3`, `Q`/`E`, `A`/`D` | Adjust a numeric target in normal steps; enum/bool targets keep ordinary discrete turns. Aux encoders 1-3 are PCB `SW2`-`SW4` and use the native GPIO event path on both boards |
| Aux encoder 1-3 press | `2`, `W`, `S` | Trigger the bound press mapping. On both boards the aux 2 (`SW3`) switch line is the UART TX pin, which the image keeps free by disabling the UART; an unclaimable encoder line shows `HARDWARE FAULT` / `Encoders` on both boards |
| Fn + Aux encoder press | Ctrl + Aux key | Alternate action: bind the current value as Turn target or the current action as `!` press target |
| Fn + Main encoder press | Fn+Enter | Open/close the Aux mappings modal; holding Fn alone does not open it |
| Shift + Aux encoder turn/press | Shift + Aux key | Numeric turns move in normal steps (fine with Fn); uses only the shifted aux binding bank |
| Fn + Aux encoder turn | Ctrl + Aux key | Fine numeric turn on the normal custom/auto-map target |
| Shift + Fn + Aux encoder press | Shift+Ctrl + Aux key | Bind the current value/action into the shifted aux binding bank |
| Shift + Fn + Aux encoder turn | Shift+Ctrl + Aux key | Fine numeric turn using only the shifted custom bank |
| Shift + Fn | Shift+Ctrl | Combined modifier; acts as its own logical button and disables Fn/Shift functions while both are held |
| Combined modifier + Main press | Shift+Ctrl+Enter | Context help for the highlighted entry |
| Fn + Main encoder turn right outside editing | Ctrl+→ | Single behavior generation step while paused/stopped. While editing, numeric values turn finely and other edit types keep their ordinary turn |
| Fn + leftmost grid column | Ctrl + leftmost grid column | Select the active layer (1..8); hold Fn to see layer indicators |
| Fn + rightmost grid column | Ctrl + rightmost grid column | Select/activate a technical Play page; hold Fn to see page indicators |
| Shift + Fn + rightmost grid column | Shift+Ctrl + rightmost grid column | Select/activate a musical Play page; hold Shift+Fn to see page indicators |
| Shift + Fn + leftmost grid column | Shift+Ctrl + leftmost grid column | Toggle that layer's trigger gate without changing the active layer (see the Cheat Sheet for note release) |
| Any Assign + Shift + tile press | Shift + tile | Stamp the entire grid row |
| Any Assign + combined modifier + tile press | Shift+Ctrl + tile | Stamp the entire column |

### USB-host keyboard

The USB-host keyboard and the simulator share one map; the tests of both check it against
`resources/keyboard-map.json`, which is verification data, not a runtime table. Every key is bound by its physical
position (`KeyboardEvent.code` on the desktop, Linux evdev codes on the boards), never by the
character it types, so QWERTZ, AZERTY, Dvorak, Colemak and non-Latin layouts all land on the same
tiles and controls. Only keys present on ANSI, ISO and JIS boards are used. Tables name each key
by its US position name and show the German and US keycaps.

| Key position (US code) | German keycap | US keycap | Native control | Repeat |
|---|---|---|---|---|
| `ArrowLeft` / `ArrowUp` | ← / ↑ | ← / ↑ | Main encoder turn `-1` | Accepted |
| `ArrowRight` / `ArrowDown` | → / ↓ | → / ↓ | Main encoder turn `+1` | Accepted |
| `Enter` / `NumpadEnter` | Enter | Enter | Main encoder press | Suppressed |
| `Digit1` `Digit2` `Digit3` | 1 2 3 | 1 2 3 | AUX1 turn `-1` / click / turn `+1` | Turns accepted; click suppressed |
| `KeyQ` `KeyW` `KeyE` | q w e | q w e | AUX2 turn `-1` / click / turn `+1` | Turns accepted; click suppressed |
| `KeyA` `KeyS` `KeyD` | a s d | a s d | AUX3 turn `-1` / click / turn `+1` | Turns accepted; click suppressed |
| `Backspace` / `Escape` | ⌫ / Esc | Backspace / Esc | Back button | Suppressed |
| `Space` | Space | Space | Space button (`S`) | Suppressed |
| `ShiftLeft` / `ShiftRight` | Shift | Shift | Shift modifier | Suppressed |
| `ControlLeft` / `ControlRight` | Strg | Ctrl | Fn modifier | Suppressed |
| `AltLeft` | Alt | Alt | Held: grid keys press the top half | - |

Grid keys, left to right = grid columns 1..8. Grid rows count from the bottom (world space):

| Key positions (US code) | German keycaps | US keycaps | Grid row | With Left Alt |
|---|---|---|---|---|
| `Digit4`..`Digit9` `Digit0` `Minus` | 4 5 6 7 8 9 0 ß | 4 5 6 7 8 9 0 - | 4 | 8 (top) |
| `KeyR` `KeyT` `KeyY` `KeyU` `KeyI` `KeyO` `KeyP` `BracketLeft` | r t z u i o p ü | r t y u i o p [ | 3 | 7 |
| `KeyF` `KeyG` `KeyH` `KeyJ` `KeyK` `KeyL` `Semicolon` `Quote` | f g h j k l ö ä | f g h j k l ; ' | 2 | 6 |
| `KeyC` `KeyV` `KeyB` `KeyN` `KeyM` `Comma` `Period` `Slash` | c v b n m , . - | c v b n m , . / | 1 (bottom) | 5 |

- A grid key down sends the same `grid_press` as the NeoTrellis tile, and key up its
  `grid_release`. The release goes to the tile that was pressed, even if Left Alt changed in
  between. Auto-repeat of grid keys is ignored. Right Alt (AltGr) is ignored. On Windows, AltGr
  arrives as a `ControlLeft` keydown directly followed by an `AltRight` keydown whose
  `getModifierState('AltGraph')` is true; the simulator then takes back the Fn press of that
  `ControlLeft` and ignores its keyup, so AltGr never holds Fn. A real left Control is Fn at once.
- Key presses and releases update the matching native button or modifier state. Key-repeat on
  arrow and AUX turn keys emits extra turns; repeats of Enter, the AUX click keys, Back, Space,
  Shift, and Control emit no extra edges.
- Releasing an AUX click key clears its held keyboard state without retriggering the click.
  Disconnect, disable, read failure, shutdown, and simulator focus loss use the same held-state
  cleanup, which also releases every held tile.
- Unused: `KeyZ` and `KeyX` (German y and x, US z and x) and the ISO key `IntlBackslash` (German
  `<`).
- Space is the hardware Space/S button; the `KeyS` position is the AUX3 click. Modifier
  combinations keep their meaning: Shift+Space is Stop (Resync arm under external sync),
  Control+Space is Reset stop, Shift+Control+Enter opens context help, and Shift, Control or both
  with a grid key act like the matching NeoKey modifiers with a tile.
- The simulator suppresses the default action of mapped keys and of Left Alt while it has focus,
  so Alt does not move focus to the window menu.
- Raspberry captures only while `USB To` is `USB Gear`, and follows a live change at once.
  Orange captures on its separate USB-C host connector, independent of USB0
  OTG/gadget behavior.
- Both boards capture only in the graphical HDMI modes `live-grid`, `plain-grid`,
  `active-behavior`, and `cycle-behaviors`. `Terminal` disables capture and switches HDMI to the
  login console on tty2; the graphical modes take back tty1. Whenever the runtime service
  stops (stop, restart, crash), the display falls back to that login on tty2. While Bluetooth is On,
  Bluetooth keyboards are accepted under the same gate.
- Hotplug and HDMI-mode changes apply live. The first supported keyboard is selected and grabbed
  exclusively, a second keyboard is ignored while one is selected, and a disconnect or gate change
  releases held logical controls and the grab. A supported keyboard reports every mapped key
  except Numpad Enter.

### Input dispatch

- Simulator grid drag follows the active behavior's interaction mode. Paint behaviors drag-toggle
  or draw tiles: a drag presses each tile once, and only where that changes it the way the first
  tile changed; momentary behaviors such as Keys press every tile entered. Either way the pointer
  releases the previous tile when it enters another one, like a finger sliding across the grid
  buttons, so it holds one tile at a time.
- Raspberry and Orange share one encoder dispatch: consecutive same-direction turns from one encoder
  coalesce and clamp to a `-127..127` delta, reversals stay ordered, and pending turns dispatch
  before an encoder press. Each input pickup drains at most 16 encoder events so other runtime work
  is not starved.
- Simulator dial drags send one turn per 12 px of drag, never accelerated, so a fast drag steps
  through every value a hardware turn would; keyboard keys and the mouse wheel send one turn per
  detent too.

### Help popup and Aux mappings modal

Help popup:

- Combined modifier + Main press opens it. Main turn scrolls the text; Main press closes it.
  Text longer than the screen shows the menu scrollbar, counting the `Close` menu row.
- The title is `Help: <title>`, or the bare title when that does not fit the header. The body,
  like a confirm dialog's detail, wraps to the pixel width of a plain body line in both glyph sets;
  a word wider than a line breaks after `/`, `-` or `_`, else between letters. Every menu row has
  its own help entry; a picker list's entries get the help of what they pick.
- Overlays (help, confirm, setup and transfer cards) mark the selected option with the bar alone,
  like menu rows: no `>` text marker.

Aux mappings modal:

- Fn + Main press opens it from anywhere, stopped or playing. Releasing Fn does not close it, and
  holding Fn alone does not open it.
- It lists all 12 mappings, with unbound entries shown as `-`:

  | Bank | Aux | Turn | Click |
  |---|---|---|---|
  | Normal | 1..3 | Mapping or `-` | Mapping or `-` |
  | Shifted | 1..3 | Mapping or `-` | Mapping or `-` |

- The first line names the auto-map context it shows (`Auto: Synth Filter`, `Auto: Play FX`). On an
  instrument's page that is `Osc 1`, `Osc 2`, `Amp Env`, `Filter Env`, `Index Env` or the type's
  filter (`FM Filter`), and the type's name (`FM`, `Drum`) on its other pages, for every type.
- Both banks show the manual binding first, then auto-map. Each encoder takes a `Trn` line and a
  `Clk` line below it, with its cap icon (its pips, with the Shift bar in the Shift bank) once in
  the left gutter, level with the `Trn` line. Each control word is followed on its line by its
  target as the control's use toast shows it (`Trn I1 Cutoff: 151`, `Clk Assign FX`; `Trn -` when
  unbound), without the manual/auto source: a turn with the short name of what it belongs to and
  its current value (`I1 Cutoff: 151`, `B3 Dly Mix: 35%`, `L5 Density: 3`, `M` for the master
  chain), a click with its action (`Assign FX`, `L5 Reseed Stars`). A long target wraps onto
  continuation lines at the text column, right of the gutter, and the `Clk` line follows the last
  of them.
- Main turn scrolls. Aux turns and clicks do nothing while it is open and do not touch the
  underlying menu or bindings.
- Plain Main press, Fn + Main press again, or Back closes it. Shift + Fn + Main press opens context
  help instead. After closing, Main, Shift+Main, Fn fine turns, and Aux bindings work as usual.

## Transport

- Icons: Play `▶` (green flash on full-note/measure boundaries, yellow flash on other beats),
  Pause `⏸`, Stop `■`.
- Sync `external` follows incoming MIDI Clock and nothing else switches that on. With MIDI Active
  on, clock arrives from the picked MIDI In or, while `MIDI To` is `Computer`, from the computer. Play from
  Stopped under external sync waits for the first clock; when none can come it toasts
  `No clock: MIDI is off` (MIDI Active off) or `No clock: no MIDI In` (no MIDI In picked and
  `MIDI To` not at `Computer`), and Play stays waiting. With a MIDI In picked and `MIDI To` not at `Computer`, Play asks the host
  for the MIDI In list; when it comes while Play still waits, it toasts `No clock: MIDI In unplugged` if the
  host's last status for the picked port says it is not connected, or `No clock: MIDI In failed` if that
  status is a connect error (a listed port the host could not open, such as a Windows port another
  app holds). Before the host's first status for the MIDI In it toasts nothing.
- Stop, accepted MIDI Start, and resync put the song and both parts of every layer, its behavior and its
  scan line, on their first step, Pattern phase and the Looper playback position included. Evolved worlds,
  configuration, and recorded loops are kept; other behavior-owned state follows each behavior's
  reset contract.
- Stop (Shift+Space, Fn+Space, host Stop, accepted MIDI Stop) cuts. It silences the internal audio
  wholesale, as Panic does: every Synth, FM, Plucked, Drum and Sampler voice fades out over the
  same fixed 3 ms whatever its Release, the output dips with it, and the bus, master and Play FX
  tails (echoes, reverb) are cleared; a Play FX still held keeps working on what plays next, and a
  note struck right with the Stop starts once the cut is over (a few ms), whole. It also fades out
  a sample preview and ends its mark, and forgets latched
  CC74/CC71 values; releases every held key from every source, live keys still under a finger or
  down on a keyboard included, so their finger-up or key-up ends nothing, an Arp on them stops and
  a fresh press plays again; drops every press, copy and release still waiting for its Delay or
  Retrig; stops Looper playback; and sends All Notes Off (CC123) once to each external MIDI channel
  that sounded a note since the previous Stop.
- Pause stops playback and rings out. What the live keys still under a finger or down on a
  keyboard sound keeps sounding, One-Shots included unless a Hold key on their voice is ended, until
  their finger-up or key-up or their Gate, as while playing; on an Arp layer the Arp goes on with them instead. Every other key, an
  Arp turn included, gets its note-off at once, which does what its instrument's Note Off says: a
  Hold note, a Hold Sampler tile (looping or not) and a One-Shot whose Note Off is `cut` end, while
  a One-Shot whose Note Off is `ignore`, internal or MIDI, rings out its Gate or plays its sample out.
  A key that sounds the same voice as a kept live key held down, as Play Transpose can move a step
  onto the note a keyboard key holds, is only forgotten: that live key's note sounds on until its
  own finger-up or key-up. A released key that ends by itself (a One-Shot, an Arp turn, a MIDI
  Drum hit) on a kept key's voice is only forgotten too, while a released Hold key is ended even if
  a kept One-Shot, and no kept key held down, shares its voice, which ends that One-Shot's sound too, so its finger-up then
  ends nothing.
  Synth release tails and bus FX tails ring, and Looper playback stops. Nothing waiting for its Delay or Retrig fires later. Pause sends no All Notes Off, keeps latched CC74/CC71 values, and a sample preview plays on.
  Pause and Stop send MIDI Stop after the Clocks of every pulse already played, so a follower
  has counted them all when it stops.
- While transport runs, clearing or replacing a behavior reinitializes or restores its own state but
  keeps where the layer's two clocks count from, so the new behavior and its scan line join in time (see
  [link.md](menu-tree/link.md#events-and-scanning)).
- With `Prepare` on, the Sequencer's grid shows another page than the one that plays, silent and without
  the scan line (see [the Sequencer](menu-tree/build.md)).
- While the transport plays, a picked Sequencer page waits for `Launch At`, and so does the page handed
  over by `Prepare` going off with `Advance` `Off`. Stopped or paused, either turns at once whatever
  `Launch At` says, and the next step plays it (see [Launch](menu-tree/play.md#launch)).
- The Sequencer's grid stands still between edits and page turns: page 1 step 1 plays on the
  downbeat, empty leading tiles are timed rests, and later pages continue without restarting.
- A layer has two clocks: Build Step Rate moves its world, and while it scans Link Scan Unit moves its
  line. Each step of the world goes in this order: the world moves, then the result plays. On a scanning
  layer the line's steps play instead, reading the tiles as they stand; where both fall on one time
  the world moves first, and between two steps of the line it moves in silence. On either clock step n
  comes n step lengths after Play, counted from 0, so
  every layer takes a full first step on the downbeat, scanning or not, whatever its behavior. A part
  paused on Play's Launch page takes none. A
  spawn with `Step` 0 lands there.
- The downbeat is PPQN 0. Play from stop (button, or an accepted MIDI Start/Continue-from-stop) on
  the internal clock plays that first step of every layer at once. Where Sync goes back to internal while Play still waits for
  its first external clock, the first step comes with the next internal pulse instead, and the later ones
  stay in time. Pause and Resume add no step. With external sync, the first
  MIDI Clock after the start is the downbeat: it plays the first step without advancing, and the
  next clock reports PPQN 1. MIDI Clock Out is a continuous 24 PPQN clock on the internal clock while MIDI is on, also stopped or paused, at the current tempo (none with Clock Out or MIDI off); it sends one Clock together with Start so receivers start
  on the same downbeat; Continue from Pause sends no extra Clock. A resting Clock Out carries on in time from the last playing clock, with each clock stamped at its own time; a stall under 1 s may catch up as a burst, like the playing path, and a longer one starts the clocks afresh. Start and Continue happen at their normal time, never held for the next clock. An accepted MIDI Start while
  playing or paused rewinds, so it also sends Start and that Clock, not Continue. Song Position Pointer (`0xF2`) is neither sent nor followed: an incoming Continue resumes from Octessera's own paused position. An incoming
  Start, Continue or Stop within 250 ms after Octessera sent the same message, counting from
  when it goes on the wire or is due to, is taken as its echo and ignored, as for echoed
  note-ons, so a device that echoes realtime messages cannot loop an endless restart; a real
  Start within that window is ignored too. Play from stop ends what still
  sounds, a note a single step left included, before the first step's notes, but a live key
  still under a finger or down on a keyboard keeps sounding until its finger-up or key-up, unless
  a drain its layer's modulation left waiting for the next step or press lets it go, as Play
  lands that drain; a key sharing the voice of a live key kept that way is only forgotten or
  ended as at Pause. An accepted MIDI Start, from Paused or while playing, and the armed resync's boundary do
  the same.
- Armed external resync: a downbeat still to come, after Play from Stopped, an accepted MIDI
  Start, or a Continue from Stopped, is the next boundary, so a resync armed before it merges with that start
  and does not rewind again a bar later. Otherwise clocks
  strictly before the next 96-PPQN boundary process normally. The
  boundary clock is consumed by the reset; every layer plays its first
  step at reported PPQN 0. The next clock reports PPQN 1 and does not repeat it.
- External clock tempo: under external sync, tempo-following lengths (Gate as a note, Link Arp
  turns, a bus Delay's note Time, bus FX and instrument Vibrato note rates, slices and releases,
  tempo-synced Play FX)
  use the measured clock tempo, which the BPM menu row shows in brackets while the clock runs; the
  set BPM is used only before the clock's first beat is timed. The last measured tempo holds across a
  config or patch load and across a clock restart (the clock gone for a moment), where the first
  full beat after the restart is read like a bar: it sets the tempo when it is more than 1% off,
  and a nearer one waits for the next reading to agree, as below. Leaving external sync forgets it, so switching back
  starts from the set BPM until the first beat is timed again. Leaving external sync also ends a
  wait for the first clock, so the song starts on the next internal pulse, and drops an armed
  resync. A bar's reading moves the measured
  tempo at once when it is more than 1% off it, a nearer one only once the reading before is off
  it by more than 0.25% to the same side, so clock jitter, one outlier bar, or one late clock that
  reads a bar slow and the next fast, leaves the tempo alone. Clocks that arrive together in one
  read are each timed by their own arrival, so they measure the same tempo as clocks arriving one
  at a time.
- Retiming: what is timed in notes and still sounds or waits (a note-mode bus Delay's Time, a
  bus FX note Rate, Glitch Slice or the Release of a Duck, Gate or Filter Follow, an instrument Vibrato's Rate Note on sounding
  notes, tempo-synced Play FX held or still ringing, an
  Arp's turn waiting while stopped or paused) follows one rule: it is retimed once the tempo it follows has moved more
  than 0.25% off the tempo it was last timed to (less than one BPM even at 240, so every BPM step
  retimes). A config or patch load always retimes them; a sync source switch retimes them only
  when the tempo they now follow is more than 0.25% off. Each plays its note at the engine
  tempo clock's tempo and takes the new one its own way: a note-mode bus Delay glides to its new
  Time (as on a Time edit);
  a bus LFO or an instrument Vibrato in Note mode changes speed from where its wave is, and with
  Phase Lock on it stays on
  the beat (see the Phase Lock rule below); a Glitch takes its new Slice at the next slice and the
  Release of a Duck, Gate or Filter Follow changes at once; a Trance Gate keeps its place in the chop; a Stutter keeps the
  slice it caught on the press and plays its next repeat at the new length (a longer repeat runs
  on into the audio recorded after the slice); a Dub Throw's
  echoes bend to the new time, held or still ringing after you let go; a Filter Sweep or HP
  Riser sweep and a Tape Stop's slowdown or spin-up go on from where they are at the new speed,
  and a Reverse plays the window it is in out and the next one at the new Length. Notes already sounding keep their length.
- Phase Lock: a bus LFO (Tremolo, Vibrato, Chorus, Flanger, Filter LFO, Wah, Auto Pan) in Note
  mode with Phase Lock on takes its phase from the engine tempo clock at the start of every audio
  block, and on each multiple of its note from the song's start it sits at its `Phase`, read as
  the instrument Vibrato's: 0 the middle of the wave rising, 90 the top, 270 the bottom. At the
  default 270 a locked LFO is at the minimum of what it moves: Tremolo quietest, Filter LFO and
  Wah at their lowest cutoff, Auto Pan at its leftmost, and bus Vibrato, Chorus and Flanger at
  their shortest delay (their pitch passing through center). So a 1/4 Tremolo dips right on every
  beat and a 1/1 Filter LFO sits lowest on every downbeat; at 90 the Tremolo is loudest and the
  Auto Pan rightmost on the beat. Bus Vibrato, Chorus and Flanger move a delay time, so their
  pitch follows the wave's slope: at 90 the delay is longest, the pitch is highest at 180 and
  lowest at 0. Start, Continue, a rewind and a load line it up at once; a tempo change, a BPM LFO
  or a measured clock moving bends its speed without a jump. A Rate Mode, Rate Note, Phase or Phase
  Lock change while it plays glides it onto its new place on the beat within about a second and a
  half (its speed bends by at most 2 Hz), so the change never clicks. A place that moved back behind
  the LFO takes whichever way lands sooner: the LFO slows down, to no less than a quarter of its
  speed, until that place catches up, or, if that would take longer, runs on round to it at up to
  4 Hz faster; so a small Phase step back on a slow note slows it briefly instead of sweeping a
  whole wave, and it never stops. With the transport stopped it keeps moving with the clock at its
  tempo. A note faster or slower than its `Rate` menu row allows (Tremolo 0.05..40 Hz, the others
  0.02..20 Hz; a 1/32T at 240 BPM is 48 Hz) plays at that limit and runs on from where it is, off
  the beat, until the tempo brings it back in range, where it glides back onto the beat the same
  way. With Phase Lock off a Note-mode LFO runs free at its note's speed, from where it is. Hz mode
  is unchanged.
  An instrument Vibrato in Note mode with Phase Lock on follows the same rule in every voice, with
  Phase read the same way (default 0, the sine's middle heading up): each note starts on the
  beat, and a Rate Mode, Rate Note, Phase or Phase Lock change while it sounds, or a return into
  its 0.5..12 Hz range, glides it onto the beat the same way.
- Late pulses: when the runtime falls behind and catches up several pulses in one read, every
  pulse still advances behaviors, Arp clocks, the Looper, LFOs, modulation and random draws, and
  plays its releases. When a read catches up more than a beat, no pulse before its last strikes
  a note or tile hit, so the music resumes in time instead of with a burst of old notes. Under
  external sync, where each clock arrives on its own, a clock read more than a beat (at the
  clock's tempo) after it arrived plays its releases but strikes nothing; each clock counts from
  its own arrival, even when several reach the runner in one read, so the last beat of such a
  backlog still sounds, late. A Start's downbeat
  clock or an armed resync's boundary clock queued behind a stall still plays its steps. A
  catch-up of a beat or less plays everything. Notes of each pulse sound at that pulse's time,
  but an audio-engine parameter an LFO moves reaches the engine at the read, so the sound follows
  the read's last pulse.
- Pause and layer trigger-gate changes preserve phase, and Pause/Continue resumes the exact phase.
  A behavior or scan line paused by itself (Play's [Launch](menu-tree/play.md#launch) page) goes on where it stopped.
  A true stop/reset returns to origin.

## Seeded Randomness

- Randomness is unseeded unless a source opts in. Every layer draws its Build and Link randomness
  from streams of its own, so neither another layer nor which layer is selected changes what a
  layer rolls. An unseeded layer's streams start from fresh OS randomness when the runtime starts,
  on every transport reset and patch load, and when its Seeded switch turns off; its Build stream
  also whenever its world is built again (Restart Layer or Restart Behavior, a behavior change, or
  a setting that restarts the world), and its Link stream also where a seeded one restarts, as
  below. Hash-style
  choices follow that stream too, so a world drawn only from per-tile hashes (Cracks, Coral, Maze
  Growth and the like) also starts differently each time. Rhythm, Musical and weave patterns on
  an unseeded layer follow only their own `Pattern` menu row.
- `Build > Seed` (`randomSeed`, `1..9999`, default `1`) is one shared per-patch seed.
- `Build > Lx > Seeded` (`layers.N.build.seeded`, default off) makes that layer's behavior
  randomness, including hash-style choices and the Rhythm/Musical/weave `Pattern`, follow a
  stream mixed from Seed and the layer index.
- `Link > Lx > Seeded` (`layers.N.link.seeded`, default off) does the same for that layer's trigger
  probability and random arp order.
- Seeded streams restart on every transport reset (stop, play-from-stop, accepted MIDI Start,
  resync), on patch load, and when Seed or the layer's Seeded switch changes. `Restart Layer`
  restarts that layer's own two, Build and Link. `Restart Behavior` restarts Build's, and Link's
  restart with the part that plays the notes: with `Restart Scan` on a layer that scans, with
  `Restart Behavior` on one that does not. The same starting
  world, inputs, and timing then replay the same result on every platform.
- Restarting a stream never resets an evolved grid, so an exact replay starts from the same world
  (a loaded patch with saved grid state, or Restart Layer).
- Instrument and FX audio-rate noise is never seeded. A layer that listens to the sound (`spectrum`,
  `volumes`, `waveform`) plays what it hears, which no seed repeats exactly.

## Menu Structure

- The full tree is in [`menu-tree-spec.md`](menu-tree-spec.md). The root order is Build, Link,
  Shape, Play, a blank spacer menu row, then System.
- Link lists the layers `L1`..`L8` first, then `BPM`, `Swing A`, `Swing B` and the
  `Mappings` group (`Aux Mappings`, `LFOs`, `MIDI CC In`); entering Link selects the active layer's menu row.
  Shape lists the instruments `I1`..`I8`, then `FX Buses` and `Global FX`.
- Build lists the layers `L1`..`L8`, then `Seed`. Every layer's group holds its behavior selector
  and parameters; only the active layer's group also holds its actions (for example
  `Seed Random`, and `Restart Layer`). A Fn + tile layer switch moves the actions to the new layer's group
  at once, also while the menu is open in Build, so every menu row acts on the layer it is listed under.
  The cursor stays on its menu row; on an action the switch takes away, it moves to `Beh.`. Entering a
  layer's group makes that layer active.
- A menu row that does nothing with what a menu row of the same section holds is hidden until it
  does something again: Arp settings without a Mode, `Invert` without a target, Vibrato settings
  while it is off, faders that `Action Cols` covers. It keeps its value, saves it, stays in the
  binding pickers, and a binding to it still moves it. One open for editing stays until the edit
  ends, then the cursor moves to the next menu row. What Build picks never hides a Link menu
  row, and so on between sections. The [menu trees](menu-tree-spec.md) say when each one shows.
- A change from outside the menu (an Aux turn, a Faders press, MIDI CC In, modulation) never moves
  the cursor or takes edit mode, also when it adds or removes menu rows, such as an instrument Type
  change: the cursor stays on its own menu row and page. When its menu row is removed (not only hidden,
  as above), the cursor stays at its place, on the neighboring menu row, and leaves edit mode; when an open group goes away, such as a
  voice group the new type lacks, the group closes onto its place on the page above. Two exceptions:
  a Sample Slot change moves a cursor on the old slot's `Edit` menu rows to the same menu row of the new
  slot, and a Reset or Clone that closes a group inside the open instrument moves the cursor to that
  instrument's `Type`. MIDI CC In and modulation (LFO, XY, layer slot) that change an instrument's Type, Note
  Mode, Route, Sample Slot or Vel Levels, the Play FX Type, a bus or Global FX slot Type, or a
  layer's Scan Mode, Arp Mode, X or Y Steps or a Link lane's `Enabled`, show the menu rows
  of the new value with the next frame or input, and a MIDI channel change shows in the
  instrument's label; a value that stays the same rebuilds nothing. A Bluetooth status
  result or a MIDI port list result that adds or drops devices or ports in an open list keeps the
  cursor on its device or port the same way.
- Menu rows that open a submenu or selector render a trailing `>`.
- System groups list parameters and submenus before action menu rows, with three exceptions:
  `Presets` keeps `Save` right after `Load`, `Maintenance` keeps the `Saved Copies` group right
  after `Backup / Restore` and the `Reset` group between `Hardware Test` and `Sys. Info`, and the dynamic `Rename` group lists preset choices before
  `New Name` and `Apply`. Other sections use the orders shown in their trees.
- Navigation memory applies only to `System`, `System > Controls`, `System > Audio`,
  `System > Audio > Engine`, and `System > Display`. It is native and ephemeral, is cleared on menu
  rebuild, and does not apply to any other menu, dynamic list, sample browser, preset list, MIDI port
  list, parameter picker, help, confirm dialog, or assignment overlay.
- Breadcrumbs show the current page label in full and its ancestors short, fitted to the 15
  OLED title columns. Short forms: `Build`/`B`, `Link`/`L`, `Shape`/`S`, `Play`/`P`,
  `System`/`SYS`; the root menu's breadcrumb names the active layer, `L<n>: <layer name>` (`L3: raindrops`, an empty layer `L8: none`); ancestor labels starting `Layer N` or `Bus N` shorten to `LN`/`BN`. Instrument
  pages use the instrument's type name without its route (`I1: Synth`, `I1: MIDI Inst.`), while
  the Shape menu rows `I1`..`I8` keep the route (`I1: Synth direct`). When the path does not fit, ancestors
  drop from the left behind `../` (`../Synth/Filter`, `../Filter Env`); if even `../` plus the page
  does not fit, only the page shows, and a page label longer than 15 characters is clipped at its
  end. Real paths look like `/B/L1: life`, `/S/FX Buses`, and `../Reset`. Section color follows
  the canonical section path, not the shortened text.
- Named target selectors (instrument slot, layer index, mixer route) display computed names, for
  example `I1: Synth`, `L3: rain`, `B2`, never raw IDs.
- The instrument selectors under `Link > Lx > Scanning` and `Link > Lx > Events` keep options as
  `none` plus `I#: name`. Unselected menu rows show only `I#`; the selected menu row shows the full
  `I#: name` on the same menu row (`Instr. I1: Synth`). Long selected values scroll horizontally while
  browsing and editing.

### Typed slots

A typed slot holds one type at a time, and each type has its own settings: a layer's behavior,
an instrument's Type, each FX bus and Global FX slot's effect, and the Play FX editor's
`FX Type`.

- Every setting of a type has a key of its own under the type's name
  (`layers.N.build.life.randomTickInterval`, `instruments.N.fm.index`,
  `mixer.buses.N.slot1.delay.feedback`,
  `mixer.master.slots.N.eq.midQ`, `play.fx.freeze.mixPct`), so no key ever names two types'
  settings.
- The slot remembers each type's settings. Switching type shows the new type's remembered
  settings, or its defaults on first use; nothing carries over between types.
- A patch saves the slot's current type in full. A type it is not using saves only the settings
  that differ from that type's defaults, and loads with the rest at the defaults. A setting added
  after a release is the exception: a saved block that leaves it out loads it at the value it had
  before it existed, so a parked type that saves any other change keeps it too. A parked Drum kit
  with other changes therefore always saves its Base Vel: 96, the default, because a block without
  Base Vel loads at 127, and any other value because it differs from 96. A parked kit with no
  changes saves nothing and loads at the defaults.
- A binding (Aux turn, Faders slider or tile, MIDI CC In, LFO, Play XY, layer X/Y slot) to a
  type the slot is not using stays saved and does nothing, and works again when the type comes
  back. A switch that leaves bindings like that toasts `2 bindings not active` (`1 binding not
  active`), after its own toast when it has one (`Loaded I1 fm Bell. 1 binding not active`).
- The last menu row of the type's page, `Load Defaults`, asks first, then puts the current type's settings
  back to their defaults and toasts `Defaults loaded: Synth` (`Defaults loaded: Delay`). It resets settings, never content
  or routing: loaded samples and stamped tiles stay (the instrument's own `Reset` clears those), a
  MIDI Inst.'s or MIDI Drum's `Enabled` and `Channel` stay, and so do the other types' settings
  and every binding. A behavior's Load Defaults changes only the settings that differ from their
  defaults, so its world keeps going (the layer's `Restart Layer` starts it over) unless one of those
  needs a fresh world. The confirmation says what stays, or that the world restarts (`I2 Sampler
  settings to defaults? Samples and stamps stay.`, `I5 MIDI Inst. settings to defaults? Enabled
  and Channel stay.`, `L1 life settings to defaults? The world stays.`, `... The world
  restarts.`). A Sequencer and a Looper always keep their world. A pattern behavior's restart
  keeps the tiles pressed by hand, and when there are some its confirmation says `... The world
  restarts; your edits stay.`. When Cycle goes back too, the restart clears them as a Cycle edit
  does, and the confirmation says `... The world restarts.`. It cannot be bound: Fn + Aux on it toasts `Nothing to bind`.

### Parameter target pickers

Modulation slots, Aux Turn bindings, Play XY axes, LFO targets, MIDI CC In targets, and Play
Faders slider targets share one menu-mirrored picker.

- The picker and its `Current` menu row name the target as its Aux toast does (`Target: I1 Amp Attack`).
- Children: `(none)`, then `Current: <label>` when bound, then `Range Min` and `Range Max` when the
  binding is numeric and the picker is not an Aux Turn or Faders Tile Map picker (those step their
  menu row), then the target tree.
- The tree mirrors the root order (`Build`, `Link`, `Shape`, `Play`). Under Build, layers
  with behavior `none` expose no behavior targets; other layers expose their own Step Rate as
  `layers.N.algorithmStep`, a listening layer its `Listen To` as `layers.N.build.listenTo`, and their
  config fields/actions as `layers.N.build.<behavior>.*`
  (also the ones hidden right now, such as the Sequencer's level menu rows by `Levels`),
  and `Seed` (`randomSeed`) follows the layers. Fn + Aux on the active layer's Step Rate binds
  that layer's `layers.N.algorithmStep`, so the binding stays with the layer.
  Under Link, each layer lists its Link menu's settings with the same labels and groups, including
  the menu rows the menu shows only while Scan Mode, an Arp Mode or a lane is on, and each axis's
  `Slot 1 Invert` and `Slot 2 Invert`; `BPM`, `Swing A` and `Swing B`
  follow the layers, then a `Mappings` group with each LFO's `Enabled`, `Period` and
  `Depth` and each MIDI CC In slot's `Invert`. Under Play, the FX page's menu rows come first, then
  `Faders` with each Fader's `Invert` and `S+Invert`, then `XY` with `Invert X`, `Invert Y`,
  `Glide` and `Release`, then `Transpose` with `Bend Glide`, then `Launch` with `Launch At`.
- No picker offers a mapping its own settings, and choosing one anyway, or assigning it with
  Shift + a grid tile, is refused with `That setting can't be assigned.`: a CC In slot's picker leaves out that slot's menu rows, a layer
  X/Y slot's picker its own `Invert`, a Fader's pickers that column's Inverts, the XY axes'
  pickers the XY settings, and LFO pickers every LFO setting, as a source driving its
  own setting would feed back. A mapped LFO setting takes effect at that LFO's next step, a mapped
  `Invert` at its slot's next CC, tile or Faders press, and the XY settings at the pad's next
  touch or move; an Invert on a slot without a target stays off. Under Shape, the instruments `I1`..`I8` come first, each in its slot
  whatever its type, then `FX Buses` and `Global FX`.
- `Range Min`/`Range Max` constrain the output of every source (slots, XY, LFOs, MIDI CC In) and the
  values a Faders press sets, while
  keeping the target's capability `min`/`max` metadata. Missing sides fall back to the target range; equal
  values produce a fixed value. A loaded or remapped range that partly leaves the target range is clamped into it;
  one wholly outside it is dropped, so the binding uses the full target range. Enum and bool bindings
  ignore user ranges.
- Every control sweeps what its setting offers now, not what it offered when it was bound: `Listen To`
  the choices of the layer's behavior, a Drum kit's `Voice` the voices under their current sounds,
  `Gate` from Off or from 10 ms as the instrument's type starts it, and a Vibrato, Chorus or Flanger
  `Depth` as far as its `Base` leaves it. A Depth held by a control moves with its top when Base
  moves.
- An edit that sets several settings at once is an edit of each: a control resting on one of them
  lets go until it moves again, and settings the edit leaves alone keep their control. Picking a
  behavior sets `Listen To`, `Scan Mode`, `Scan Dir` and `Note Preview` (and `Scan Axis` for one that
  scans), a drum voice's `Sound` all of that voice, a factory instrument or kit load all it brings,
  Load Defaults the settings it puts back, and an instrument's Reset or Clone the whole slot that changes.
- LFO target pickers list only numeric, live-safe targets and never another LFO's settings. The
  instrument-specific numeric targets are listed in [shape.md](menu-tree/shape.md#binding-targets).
- Mappings are for performance: no picker, Faders tile, Fn + Aux bind or param-mod lane takes a
  System setting or action. Fn + Aux press on one toasts `That setting can't be assigned.` and
  keeps the binding. A saved patch's Aux turn or click, Faders slider or tile, MIDI CC In, Play XY
  or layer X/Y mapping on a System setting or action loads with that mapping cleared; the rest of
  the patch loads as saved. Play > Mix's master column is a page of its own, not a mapping.
  Recording's `Rec Audio`, `Rec A+V` and `Stop` live in `Play > Recording` and are Play actions,
  so an Aux click or a Faders action tile can start or stop a take; `Max Time` stays in System.

## Value Editing

- Number, enum, and bool menu rows enter edit mode on Main press; Main or Back finishes the menu row, and so
  do the two inputs that move the menu off a menu row being edited: a Fn Play page pick and a sample
  pick bound to an Aux click (a changed System value saves). In the
  restart flow, Back means Cancel at the `Apply System` choice and Continue at the `Restart?`
  choice.
- Bool menu rows behave like a two-option enum, display `On`/`Off`, and change on encoder turn, not on
  menu row press. Text menu rows show an in-text cursor while editing: Main moves the cursor one character
  on, and Main on the empty cell after the text, or Back, finishes the menu row. A space typed at the
  end stays while editing, so the next character can follow it; finishing the menu row, or a jump to
  another menu row such as a Play page, drops trailing spaces. A name menu row left without a change keeps
  its Auto Label on.
- Structural selector edits apply immediately while the menu row is in edit mode, through key-specific
  fast paths: instrument type, instrument route, FX bus slot type, and master FX slot type. A
  behavior applies when its selector item is pressed. Dynamic parameter menu rows also apply while
  editing.

### Numeric steps

The same rule covers Main and Aux turns: there are two step sizes, normal and fine (Fn, with or
without Shift). Saved values and ranges never
change; only the distance per detent does.

| Menu row kind | Normal detent | Fine (Fn) detent |
|---|---|---|
| Linear (default) | `step × m`, where `m = (span + 10·step) / (20·step)` rounded down and clamped to `1..5` | one `step` |
| Times: every menu row whose key ends in `Ms` | 1 ms below 20 ms, 5 ms to 100 ms, 25 ms to 1 s, 100 ms above | 0.1 ms below 20 ms where the value stores tenths (otherwise 1 ms), 1 ms to 100 ms, 5 ms to 1 s, 25 ms above |
| Frequencies and Q: keys ending in `Hz` except instrument `cutoffHz`, plus FX `Q` and `Mid Q` | multiply by 2^(1/24), about a quarter-tone | multiply by 2^(1/96) |
| Reverb `Decay` and delay `Feedback` (non-negative ranges) | distance to the top (1.0, or 100%) scales by 2^(1/4) | scales by 2^(1/16) |

- Time steps snap to the step size; frequency steps always move at least one stored unit. Curved
  menu rows ignore the menu row's linear `step`.
- Time menu rows include envelope Attack/Decay/Release on every instrument; Plucked Decay; Drum Decay,
  Attack, and Sweep Time; instrument Vibrato `Delay`; `Note Length`, MIDI Drum `Gate`, bus FX
  delay/slice/compressor/duck/gate/filter-follow times in ms mode, mod-delay `Base` and `Depth` (stored in tenths), and the Play
  FX times (Freeze and Wash `Release`, Filter Sweep and HP Riser `Sweep In`/`Sweep Out`, Pitch
  Shift `Slide In`/`Slide Out`, Tape Stop `Stop`/`Start`, Reverse `Length`, Dub Throw `Time`).
- Frequency menu rows include Plucked `Body Freq`, instrument Vibrato `Rate`, FX `Rate`, `Center`, EQ
  `Mid Freq`, and the Play Stutter `Rate`. Instrument filter cutoffs keep their logarithmic `0..255`
  index with linear steps.
- Bipolar mod-delay `Feedback` stays linear. `Play > XY > Glide` and `Play > Transpose > Bend Glide` are time menu rows like the others.
- Faders menu rows, Play XY, layer X/Y axes and MIDI CC In map onto the same curve: the value at a
  share of a target's range is the one whose value bar shows that share, so a Wah `Center`
  slider climbs evenly in octaves instead of jumping from 40 Hz to 1.7 kHz in its first grid row.
  LFO depth stays a linear share of the range.

## OLED Display

### Frames and layout

- Native presentation publishes a positive-revision `oled_frame` (`128x128`, `rgb565be`) only when
  the bytes change, immediately before the semantic snapshot that references `oledFrameRevision`.
  Frame bytes are always full intensity; OLED Bright dims the panel itself (see Brightness).
  PlaybackRuntime never emits a snapshot with revision `0`,
  including when presentation input is absent or malformed. Before the first valid frame an invalid
  snapshot is suppressed and a typed fault/status is emitted; after a valid frame, non-OLED
  snapshot state continues with the prior positive revision and a typed retain-last-good
  fault/status.
- Desktop consumes these runtime frames. Raspberry and Orange render OLED, LEDs, and HDMI from the
  native presentation scene on the render worker, with the runtime error state attached. No
  TypeScript or semantic Pi renderer fallback is permitted.
- On Raspberry and Orange, the first menu frame at boot, runtime-error and dismissal frames, the
  power terminal frame, and the Raspberry audio-fault frame are native presentation scenes. The
  first scene is physically written before native scenes, HDMI, or candidate readiness proceed. A
  changed snapshot revision schedules a scene even when the display generation is unchanged, so
  host-side state such as runtime errors reaches the screen. Boot splash, direct boot fault, and
  shutdown splash frames remain adapter paths.
- At startup the boot logo (the boards' boot splash, the desktop startup splash) stays up while the
  System document and saved patch load. The menu is built once after both loads finish, so the
  first menu shown is the saved patch's. A missing saved patch starts on defaults, and a failed
  load shows its error frame over that menu.
- Picking another MIDI Out (or Disconnect) first ends the MIDI notes still held, on the old port,
  and so does a change of `MIDI To` or `USB To`, by its menu row, Load System or a restore, which moves
  MIDI out between the computer and the MIDI Gear ports; those also let every held Notes In key
  and pedal up, as a MIDI In pick does. A One-Shot note's Gate note-off still waiting goes to the old port
  too, not later to the new one. Every bend on the old port goes to center, a MIDI Inst.'s and the
  Send MIDI copies', and every filter a lane moved there back to 64 (CC 74 and CC 71). A bend still
  played, such as a wheel held up, and the filters last sent go to the new port once it is
  connected, and to a lost one that comes back. A device setting that moves no MIDI port (USB Audio, HDMI audio)
  leaves held and waiting notes alone.
- Picking another MIDI In (or Disconnect) lets every held Notes In key up at once and the wheels
  rest, as its key-up will never come; an unplugged MIDI In does the same through the host's All
  Notes Off and Reset All Controllers below.
- Active Sensing (`0xFE`): once MIDI In has sent it, more than 300 ms without any message (an echo of a
  note-on, CC, Start, Continue or Stop Octessera sent does not count; an echoed note-off or clock does) lets every held
  Notes In key up and the wheels rest, as All Notes Off and Reset All Controllers on all 16
  channels would (MIDI 1.0's timeout for a lost cable or device). A device that never sends it is never timed out, and picking another MIDI In (or
  none) forgets the old one's. That release is Octessera's own, so the echo guard never drops it.
  Octessera sends none.
- Every note-off Octessera sends is `0x8n` with release velocity 64, MIDI 1.0's value for a sender
  without release velocity.
- Program Change (`0xC0`) and SysEx are dropped on input and never sent; Bank Select (CC 0/32) is
  an ordinary CC to CC In. A MIDI Inst. sends no program.
- MIDI is hot-pluggable. A remembered MIDI Gear port that is not plugged in stays selected without
  an error, its MIDI status reads `not connected`, and it connects when it appears; the runtime looks for added or removed MIDI devices once a
  second and reconnects the remembered ports. An output that stops taking messages (unplugged, or a
  computer that is not reading the USB MIDI gadget) is logged, not shown as an error. The same
  watch reconnects the USB MIDI gadget port after a live gadget rebuild. A board matches a saved
  MIDI Gear port by device and port name when no port has the exact saved ID, ignoring the ALSA
  client and port numbers a hub re-enumeration changes, when exactly one listed port with that name
  is left after leaving out the ports the board saw listed beside the remembered one. A request
  naming an older address of the port connected now keeps that port, even with its twin listed.
  With two identical devices the board has seen side by side, unplugging the picked one leaves it
  picked and `not connected`, and the other one is not connected in its place. If only one of two
  identical devices is plugged in at boot, or the other one is unplugged and plugged back in (at
  any address, its old one included) while the picked one is away, the board takes it as the
  pick, since it cannot tell it from the picked one under a new address. If both come back in the
  same port scan under new addresses that neither held before (a hub re-enumeration, or other
  devices taking their old addresses at boot), neither is taken: the pick stays `not connected`
  until the user picks it again. If one of them comes back alone first, it is taken, as at a boot
  with only one plugged in. If they swap addresses, or one lands on the other's old address, the board takes
  whichever now holds the saved address. The port it connects that way becomes the remembered one, saved under its new ID, so its
  list marks it. The runtime follows the host's statuses rather than matching names itself: a list
  marks only the exact ID the host last reported, so a port list that comes before that reconnect
  shows no ▸ until the reconnect's status arrives, and Play's clock check calls the MIDI In
  unplugged (or failed) only when the host's last status for it says it is not connected (or
  failed to connect). A remembered port that fails to connect stays selected and saved too, and its connect
  error shows as a MIDI error; at boot or a System load that failure toasts `MIDI Out failed` (or
  `MIDI In failed`), as a pick does, and its list shows no ▸ until the port
  connects; a port list refresh leaves it unmarked. A board reconnects a connected MIDI In port
  only when its own
  device node was replaced or its exact port is no longer listed, so replugging another device
  leaves its keys down. The desktop lists its MIDI inputs once a second while a MIDI In port is
  picked, and its MIDI outputs once a second, so it notices a picked port's device unplugged
  (its status then reads `not connected`) or back (it reconnects) up to a second late. A device
  unplugged and plugged back in between two listings is listed both times and midir reports no
  closed port, so its keys stay down and the dead connection stays until the port is picked
  again. On every platform a MIDI In
  port that goes away or is replaced makes the host send All Notes Off (CC 123) on all 16
  channels, which lets its held Notes In keys and pedals up. An incoming All Sound Off (CC 120) or channel mode
  change (CC 124-127, Omni off/on, Mono, Poly, which MIDI 1.0 says end all notes too) lets them up
  the same way. CC 120 and 123-127 are handled ahead of Learn and the CC
  bindings, and in arrival order with the keys, so a key struck on the next port right after
  it stays down. Every platform remembers a port by its name (a repeated name adds `#1`, `#2`, ...),
  so it finds its device again after the port list reorders.
- Channel defaults: a MIDI Inst. slot sends on its slot number (I3 on channel 3), a MIDI Drum on
  10, the GM drum channel, in every slot; a new slot, Reset, Empty Patch and the factory patch
  all start there, and a Clone moves only the MIDI Inst. channel to its new slot's number.
- `System > MIDI > Send MIDI` gates the copy of internal instruments' notes, filter (CC74/CC71) and bend to MIDI out; at `MIDI` only MIDI slots talk.
  With `MIDI` (the default) internal notes never reach the MIDI sender; `All` sends
  them on their slot's channel. Drum hits send the GM note of their voice's Sound, Sampler hits
  notes 36..43 for slots 1..8, each a fixed 100 ms note at the hit's velocity. Clock and CC out are
  unaffected. Switching to `MIDI` sends exact note-offs for the copied notes still held, and
  leaves MIDI Inst. and MIDI Drum notes alone. An instrument muted in Play Mix sends no copies;
  muting it sends the same exact note-offs for its held copies.
- `System > MIDI > Notes In` (default on) lets a MIDI keyboard press the layers' tiles on every
  platform: a key on channel 1..8 presses one tile of layer L1..L8 as a finger does, whichever layer
  or page the grid shows, with its velocity as the press's [intensity](menu-tree/link.md#intensity),
  and its key-up lets that tile go. Channels 9..16 are ignored. What the press does is up to the
  behavior: Keys and the Looper play it (Keys at Quantize `step` from the next step), the Looper
  records it, a Sequencer steps the tile's level, Life flips the tile, and a layer without a
  behavior does nothing. From there Link and Shape treat it as any press: mapping, Delay Stamps,
  Arp, X/Y and Intensity lanes and Slots, pad levels, Note Mode, Gate and Note Off.
  - Which tile: the one whose note is nearest to the key's (of two equally near the lower note, of
    several with that note the lowest index). A key below the layer's lowest note or above its
    highest does nothing. With the notes C E G a D presses the C's tile. In Stamp mode only stamped
    tiles count.
  - On a Sampler, Drum or MIDI Drum as Tile On Inst the key picks a pad: sample slot 1..8 for notes
    36..43, the voice whose Sound has that GM note, or the pad set to that note, and presses the
    lowest-index tile whose own pad that is and that plays when pressed. With `Scanning > Mapping`
    at `repeat` only tiles that play their own pad count. A key no pad is set to does nothing.
  - `System > MIDI > In Transp.` (default off) chooses what the key is matched with: off, the note
    you hear, the layer's Play Transpose included; on, the note the tile plays before Play
    Transpose, so the keys move with it. It makes no difference to pads.
  - A tile stays with the key that pressed it until its key-up, whatever changes in between (scale,
    stamps, transpose, the layer or page shown). Several keys and a finger can hold one tile: each
    press is a press, and the tile is let go when the last of them lets go.
  - The sustain pedal (CC 64, 64 and up is down) on channel n keeps layer Ln's tiles down: every one
    a key or a finger lets go of while it is down, on every instrument, until the pedal comes up.
    The behavior gets the release when it does, so an overdubbing Looper records it then.
  - Notes In off, MIDI Active off, another MIDI In, an unplugged one, and an incoming All Sound Off,
    All Notes Off or channel mode change (on its channel) let go of the tiles the keyboard and its
    pedal hold, and leave a finger's own tiles down. Stop ends the sound while tiles and pedal stay
    down until they are let go. Pause keeps them sounding. Panic lets go of every tile, fingers'
    too. After a patch load nothing is held: a finger or key still down has to press again.
  - Off, Notes In ignores incoming notes; CC In and Learn are unaffected either way. Full rules:
    [menu-tree/system.md](menu-tree/system.md#midi).
- A MIDI Inst. gets its notes, pitch bend and Link's Filter Cutoff and Filter Res (CC 74 and 71),
  and nothing else: a keyboard's wheels and channel pressure reach it only as what their Link lanes
  send (see [Wheels](menu-tree/link.md#wheels)), never as CC 1 or pressure, a held pedal makes the
  notes longer and sends no CC 64, and poly pressure is ignored.
- The echo guard is armed only while MIDI In and MIDI Out are the same device (same port ID, or the
  same port name without its `#n` repeat suffix, as most USB gear names its In and Out alike) or
  `MIDI To` is `Computer` (`RuntimeConfig.midiEchoGuard`); with In and Out on different devices
  nothing can come back, so every key plays. Armed, an incoming CC or pitch bend with the same value
  as one Octessera sent on that channel and controller within 250 ms (20 ms for one passed on from
  MIDI In, as for a relayed note) is dropped too, once per sent message, so a keyboard's own bend
  sweep and bend return still get through while only their echoes drop, so an X/Y lane's CC 74/71
  echoed back cannot move a CC In target, and Panic's own CC 120/121/123 coming back cannot let held
  keys up. An echoed Start, Continue or Stop is dropped whichever devices In and Out are, as one can
  come back through a chain of devices and would restart the song every time. An incoming note-on is
  taken as an echo and dropped (it presses nothing) when Octessera itself played a note-on on that
  channel and key to MIDI out (a layer's MIDI part, a Keys press, a Send MIDI copy) within 250 ms
  before, at any velocity, counting from when it goes on the wire or is due to; the trade-off is
  that a player really pressing that channel and key within that window is not heard. A key-up lets
  go only of the tile its own key holds, so the echo of Octessera's own note-off ends nothing. A
  note a key played on MIDI out drops one identical note-on (channel, note, velocity) as its echo
  until 250 ms after it went out, or, once that key's key-up has come in, until 20 ms after,
  whatever note and channel the key played, so a tap released before a fast thru sends it back does
  not loop either. 20 ms covers a fast echo's round trip and stays under 32nds at 240 BPM (31 ms),
  so a drum machine's 16ths or 32nds go out. Known limits, accepted rather than fixed, wherever a
  key plays a note on MIDI out (a MIDI Inst., a MIDI Drum or a Send MIDI `All` copy): a key repeated
  at one velocity faster than every 20 ms, on the note and channel it plays, can lose every other
  hit, each second one being taken as the first one's echo; a thru that echoes each note twice
  loops, as only the first echo is recognized; a thru whose round trip takes longer than 20 ms can
  loop a short tap; and one that takes longer than 250 ms loops every key, held or not, as each late
  echo plays again. Keep the thru of the gear you play off. A key pressed within 250 ms on the very
  note, channel and velocity another held key just sent is taken for its echo and presses nothing: in
  C major, hold C#, which plays C, and press C right after it at the same velocity. Note-offs are never dropped, so a player
  repeating a key, even at a fixed velocity, plays every hit at least 20 ms apart; an incoming
  note-off leaves Octessera's own notes remembered, as a device echoes a retrigger's note-off right
  before its note-on.
- Keyboard pitch bend and sustain. Pitch bend and channel pressure from MIDI In
  reach the runtime like Control Changes, the latest per channel and controller each tick. A pitch
  bend on channel n (Notes In on) moves layer Ln's `Pitch Wheel` lanes, whose `Bend`, on from 0 to
  127 by default, bends every instrument the layer's events play a note on. The wheels of several layers and a tile's
  own bend on one slot add up, up to the full Bend Range. An internal slot bends by its
  `Bend Range` (`instruments.N.bendRange`, 0..24 semitones, default 2) times the bend, per block
  with a 10 ms glide, sounding notes included, its filter Key Tracking following the bent pitch
  (and a slot's Vibrato, `instruments.N.vibrato`, multiplies on top per voice, see
  [menu-tree/shape.md](menu-tree/shape.md); it never reaches MIDI out);
  a MIDI Inst. slot sends the bend on its own channel, unchanged (14 bits) while the wheel alone bends it over 0..127. Send MIDI `All` copies
  an internal slot's bend to MIDI out as its share of the slot's Bend Range (14 bits, 8192 the center), as a keyboard's bend passes through; the receiving synth's bend range should match the slot's Bend Range; while that Bend Range is 0 the copy stays at center, and a type change to MIDI Drum or Off puts it at center. A MIDI Inst. slot's bend moved while MIDI out is off (MIDI Active off, or no MIDI Out) reaches its channel once MIDI out is on again. A MIDI Inst. slot sends its Bend menu row and strip moves as a pitch bend ramp over the 10 ms slot glide, one bend per tick and none while unchanged. The strip's own glide is `Play > Transpose > Bend Glide` (`bendGlideMs`, 0..1000 ms, default 80, saved with the patch, mappable): the strip reaches a held column over that time and springs back over 15/8 of it (80 ms in, 150 ms out by default; both instant at 0, a single bend each way). The ramp is paced by time, one bend per host tick, so a long glide has as many steps per second as a short one, on a MIDI Inst. slot and in the Send MIDI `All` copy of an internal slot's bend alike. The echo guard drops a
  pitch bend coming back with the value just sent, as it does a CC.
  Reset All Controllers (CC 121) on a channel, Notes In off, MIDI Active off and another or a lost MIDI
  In let the wheels rest, and Panic and a patch load put every bend at rest (wheels, live Bend menu rows, released from whatever holds them (CC In, Aux, fader, XY) so moving that control again takes the menu row back, strip, a Link Bend lane's last tile bend; Panic also sends the bend again on every slot that can bend, so all but Off and MIDI Drum (a MIDI Inst. only while its MIDI Inst. toggle is on), and an Off or MIDI Drum slot gets none; a slot the load moves to another channel or type leaves its old channel and Send MIDI copy at center, as any Type, Channel or MIDI Inst. toggle change, Reset, Clone and a factory preset do for the slot they change; a Link LFO on a Bend menu row keeps swinging around 0; a MIDI Inst. slot's channel and Send MIDI copies get center too); Stop leaves the wheels, Bend menu rows and strip where they are and only takes a tile's Link Bend lane bend off an internal slot, on the engine and on its Send MIDI copy (see Link Bend below). The sustain pedal (CC 64) on channel n keeps that
  layer's tiles down (see Notes In above), so their keys stay down and in the Arp pool, and a
  One-Shot with Note Off `cut` is cut when it comes up. All Sound Off, All Notes Off, channel mode
  changes, CC 121, Panic, a patch load and Notes In off bring the pedal up; Stop leaves it down.
  CC 64 still reaches a CC In slot listening to it.
- A timed MIDI note that starts again on the same channel before its note-off is due sends that
  note-off first, at the new note's time, and drops it from the schedule, so only the new note's own
  note-off ends it.
- MIDI slots sharing a channel share the external synth's notes: a `oneshot` MIDI Inst.'s Gate
  note-off also ends that pitch for a `hold` slot on the same channel. Accepted as inherent to MIDI;
  the user docs advise one channel per slot.
- A MIDI-domain runtime error at startup (`MIDI To` saved at `Computer` while the boot-built USB gadget has no
  MIDI function) does not block the first scene: the board starts on the normal menu with that error
  frame shown. Any other startup runtime error still aborts startup.
- Fonts: body text uses m5x7 (proportional, 7 px capitals and 2 px descenders, digits on a 6 px
  advance); the breadcrumb and the footer hints use Tom Thumb (5 px capitals, 1 px descender).
  Both are compiled-in glyph tables; characters outside printable ASCII draw as `?` (`★` as `*`).
  The full runtime-error frame and the splash toast keep the older fixed 5×7 font.
- Header (`y=0..8`): the breadcrumb at `x=0` with capitals on `y=0..4`, in the current area's
  color (`display.titleColor`: Build green, Link magenta, Shape blue, Play yellow, System and the
  root menu gray), ending at or before `x=103`; a full-width 1 px rule at `y=8` in the same color
  at 62.5 % intensity, because it is always lit (burn-in care).
  Help, confirmation, setup and other screens drawn over a menu keep that menu's color; splash,
  full runtime-error frames and the off state have none. Breadcrumbs keep the page name and drop
  ancestors from the left behind `../`, measured in Tom Thumb pixels; when even `../page` does not
  fit, the page name shows alone and clips with `..`.
- Body: 8 rows on a 13 px pitch. Row `i` has its slot top at `s = 11 + 13*i`, m5x7 capitals on
  `s+1..s+7` and a selection bar on `s-1..s+9`; the last row's bar ends at `y=111`.
  A menu page (menu rows or a picker/browser list) that leaves body rows free, with fewer than 8
  rows and so no scrollbar, draws its whole row block 6 px lower, `s = 17 + 13*i`: rows, selection
  bar, caps, markers, mini bars, E2 box and text cursor move together. Full and scrolling pages,
  plain-text pages and cards keep `s = 11 + 13*i`. A slide between a short and a full page draws
  each side at its own height.
- Signal band: while `Home Visual` is not `none`, the root menu's spacer slot holds a band at
  `x=2..125`, `y=69..95` (27 rows) and System drops 18 px to `s = 100`; Build, Link, Shape and Play
  keep their menu rows. Without a band System stays at `s = 82`. The band never shows on any other
  page, under a modal, help, splash or the dark OLED.
  - Stopped, paused or silent (master peak below 0.001): one dim gray line at `y=82`. It is static
    and schedules no frames.
  - Playing: `scope` draws the master mix in blue, one point per column, by default four
    tapped samples apart (about 11 ms across at the 44.1 kHz output rate; see the visual
    adjustments below). The trace starts at the latest rising
    zero crossing that follows a dip below 30 % of the peak, so steady tones stand still; signals
    louder than a 0.25 peak fill the band, quieter ones scale linearly.
  - `spectrum` draws 62 blue bars (by default), 1 px wide with a 1 px gap, on log-spaced bands from 40 Hz to
    the tap's Nyquist (about 22 kHz at 44.1 kHz), each the loudest bin of a 2048-point
    Hann-windowed FFT of the newest tapped samples, on a 54 dB scale up to a full-scale sine. A bar jumps up and
    falls 24 of 255 levels per step; a white peak dot above it falls 6 per step.
  - `waterfall` shares that FFT and log scale, one band per band row (27, low at the bottom).
    Each step scrolls the band one column left and draws the newest column at the right, so the
    band holds about 8 s by default; levels climb black, dark teal, blue, magenta, yellow.
  - A `spectrum` or `waterfall` whose bars, peaks or history have all fallen dark draws the flat
    line. Changing the visual, stopping or leaving the page starts the next run empty.
  - If the analysis worker below cannot start, a playing band or Shape signal view shows a gray
    centered `unavailable` instead of a picture; stopped, it keeps the flat line.
  - The tap read, the scope trace, the FFT and the history run as one analysis on a worker
    thread, and only for a picture on screen while the transport plays. The capture that starts a
    step hands the worker that step's analysis, on the newest tapped samples, if the previous one
    has finished, and shows the newest finished picture, so a picture usually shows one step
    late. The runtime never waits for it: an analysis that runs long finishes later, the steps
    meanwhile keep the last picture, and the next analysis starts on the newest samples, so only
    the update rate drops. The history keeps its length in time: bars and peaks fall for every
    step since the previous analysis, and a waterfall repeats the newest column once for every
    column it missed. A step reads only the samples its picture needs (the scope its trace plus
    about 35 ms of trigger room, an FFT picture one block, the 4 s waterfall the newest 4096 samples, about 93 ms). The
    band steps every 66 ms (about 15 fps); each step is one new scene generation and one timed
    display deadline, so the boards and the desktop redraw the band at most at that rate. The
    4 s waterfall runs two FFTs a step, the 16 s and 32 s ones one FFT every second or fourth
    step. Implementation notes are in
    [runtime-boundaries.md](runtime-boundaries.md#signal-analysis-worker).
  - The audio engine copies each selected mono signal into its own 8192-sample lock-free ring once per
    block at the full output rate (the master as the mean of left and right; about 186 ms at 44.1 kHz),
    and only while a live view is on screen or a layer listens to it (Build `Listen To`); otherwise it
    costs a few relaxed atomic loads per block. The analysis
    worker reads the ring; nothing is drawn or analyzed on the audio thread. A source
    that stopped writing (an idle routing-tree worker) reads as silence.
  - The boards write only the rows that changed since the last frame, as one SSD1351 column
    window (the panel is turned clockwise); a band-only step sends 27 of 128 rows.
- Shape signal view: the `Signal` action on an instrument page (internal types only, after
  `Mixer`), an FX bus page (after `Pan`) and `Global FX` (after the slots) opens a
  full-screen picture of that page's signal: the instrument slot's own output before its volume,
  momentary FX and route; the bus chain's output before its momentary FX, pan and volume; or the
  master mix. It draws at `x=2..125`, `y=12..107` with the same scope, spectrum and waterfall
  (96 rows, one band each) as the home band, opens on `Scope`, and the breadcrumb ends with the
  picture's name (`../I1: Synth/Scope`). Main press cycles `Scope`, `Spectrum`, `Waterfall`;
  Main turn adjusts the shown picture (see the visual adjustments below); Back closes it onto the
  same page and menu row. Modifier chords (help, Aux peek, single step), popups over it, grid, Aux,
  keys and transport keep their meaning. Anything
  that moves the focus off its Signal menu row closes it: an input that moves the menu to another
  page, or a menu row rebuild that removes the menu row, such as an Aux type change to `MIDI Inst.`.
  Stopped it is the flat line; the steps, tap and frame costs match the home band.
  Switching the source lets one block the routing-tree workers rendered ahead with the old
  source land first.
- Visual adjustments: a Main turn in a full-screen signal view steps the shown picture's setting
  and toasts it; right is wider, coarser or longer, and the ends hold. The settings are
  session-only (never saved, a restart starts at the defaults) and shared by the home band and
  every full-screen view. A change starts the picture's next run empty.
  - `scope`: `Window: 6 ms`, `11 ms` (default), `22 ms`, `45 ms`, `90 ms`, that is 2, 4, 8, 16 or
    32 tapped samples a column; the toast's milliseconds follow the tap's rate.
  - `spectrum`: `Bands: 62` (default), `31`, `16`, `8`, on the same 40 Hz to Nyquist log range;
    each band is the loudest FFT bin in it. Bars are `128 / bands` px apart with a 1 px gap
    (1, 3, 7 or 15 px wide) and centered on the screen: 62 and 31 bars span `x=2..124`, 16 and 8
    span `x=0..126`.
  - `waterfall`: `History: 4 s` (two columns a 66 ms step, the older from the samples half a
    step back), `8 s` (default, one column a step), `16 s` (one column every 132 ms) or `32 s`
    (every 264 ms). The longer histories step and redraw less often.
- Performance view: see [Performance view](#performance-view).
- Footer (`y=113..127`): Aux hints on the left up to `x=107`, then the recording disc, transport
  icon and event dot, all centered on `y=121`. The toast covers the hint area.
- Every snapshot `display` object carries the required `bodyLayout`:
  - `rows` keeps the menu/help/sample/restore/confirmation/System Info/concise-MIDI row
    semantics, including the 28-character/8-row normalization, bars, selected-line scrolling, and
    scrollbars. Lines without menu-row parts draw at `x=2` (among menu rows at the page's name
    column, `x=12` or `x=6`).
  - `card` is used for the setup portal and Backup / Restore status and keeps every complete
    semantic source string in `display.lines`. Cards use `x=2`, `width=120`, `y=11`, `height=98`,
    `rowAdvance=13` (20 columns by 8 rows), reserve the final row for the selected action, and
    ignore row bars and scroll metadata. When card prose wraps or later lines do not fit, only the
    final visible prose row gets `...`. Desktop and both boards draw cards and rows with the one
    shared native OLED renderer.
- Splash graphics use the shared static `SPLASH_SLEEP_SHUTDOWN` logo and wordmark for sleep and
  shutdown with the existing toast geometry. The sleep toast is exactly `Going to sleep`.
  Either toast stays as long as its splash does. Startup and wake keep the regular logo.

### Performance view

- Entry: plain Back on the root menu, with no popup, help or assignment mode open, opens a
  full-screen view of the master mix while `System > Display > View on Back` is on (the
  default). The menu stays at root underneath on the menu row it left; the view never appears
  unasked. Any input that moves the menu off root closes it, so a later return to root, by
  input or not, shows the menu until the next Back. With `View on Back` off, Back on root only leaves an active Play page, as before.
- `View at Boot` (off by default): the startup splash ends in the view, stopped, with the usual
  `Help: Sh+Fn+Main` toast.
- Both are stored as `perfViewOnBack` and `perfViewAtBoot` in the system preferences;
  presentation only, through the key fast path.
- Header `y=0..8`: one Tom Thumb line in the root gray: the active layer as the root breadcrumb
  names it (`L6: raindrops`), two spaces and the active Play page's name while one is active
  (`L6: raindrops  FX`), and the tempo. The `CLIP` slot (`x=88..103`) stays reserved: the tempo
  is right-aligned one space advance of the header font before it, as if the line read
  `120 CLIP`, whether `CLIP` shows or not, and the breadcrumb ends a space advance before the
  tempo and clips with `..`. Nothing in the header moves when `CLIP` appears; the icons and the
  rule at `y=8` stay as on every page.
- Body `x=2..125`, `y=12..107`: the session visual of the master mix, drawn like the Shape signal
  view (96 rows) and following the [visual adjustments](#frames-and-layout). Stopped, paused or
  silent it is the dim flat line; `none` leaves the body black. It schedules no frames while
  stopped, and steps like the home band while playing.
- Footer: unchanged, with the view's Aux hints.
- Main press cycles the session visual `scope`, `spectrum`, `waterfall`, `aux`, `none` and
  toasts it (`Spectrum`, `Aux`, `No Visual`); Main turn adjusts the shown signal visual, picks the
  bank in `aux` (below), and does nothing in `none`. Shift+Main turn or press does nothing, so
  the menu stays on the menu row it left. Back closes the view. Modifier chords keep their meaning: Shift+Fn+Main opens the view's help, Fn+Main the
  Aux mappings modal, Fn+Main turn right single steps. Popups, help, confirm dialogs and toasts
  show over the view and close back onto it.
- The session visual is never saved. It starts as the stored `Home Visual`, and the home band
  shows it too, except `aux`: then the band keeps the stored `Home Visual`. Changing
  `System > Display > Home Visual` sets the stored and the session value.
- `aux` (performance view only, not the Shape signal view): the body (`y=12..116`) mirrors the
  Aux encoders as on the panel, Aux 1 top center, Aux 2 lower left, Aux 3 lower right. The footer
  hints are hidden; the transport icon, event dot and recording disc stay. `Auto Hints` and
  `Manual Hints` do not apply. Each card shows:
  - the turn target's name in the main font, centered (a click-only side shows its click with
    `!`; a side with nothing shows a dim `-`);
  - for a manual binding only, its compact `owner/page` path in Tom Thumb at 70 % of the
    target's section color, cut from the right with `..` to the card (120 px top, 61 px below).
    The owner is `I<n>`, `B<n>`, `Master`, `L<n>`, `LFO<n>`, `CC<n>`, `Play` (or the
    section for menu rows straight under it); the page is the group that holds the menu row by its short
    label, none when the owner holds it directly. A slot page is named by what it holds
    (`B1/Reverb`), with the slot number when two slots of the owner hold the same effect
    (`B3/Delay 1`); Build targets take the layer's behavior (`L1/life`); a Link axis keeps its
    axis (`L1/X Filter Cutoff`). A row of cards drops its arcs 6 px while any of them shows a
    path;
  - a 2 px semicircle arc (radius 17.5..19.5 around a pixel corner, flat ends on the center
    line). Fill style lights it from the left up to the value over a track at 28 % of the
    color; marker style lights a 20° segment at the position. The fraction is the menu row's bar
    fraction for numbers, the option index for enums. A target that is not active, and a side
    with nothing to turn, show the arc as dim gray dots;
  - the value in white inside the arc, as its menu row shows it (`1/16`, `151`, `R3`);
  - the click action with `!` under the arc when the side also turns.
  While Shift is held the cards show the Shift layer of the bank instead, in the same layout.
  An Aux turn shows no toast here: its card lights its arc white and boxes its value in the card
  color for 1.2 s, the Aux toast hold, through one state deadline. The visual has no live
  steps: it is redrawn only when a capture changes it.
- Bank (only while `aux` shows): it starts on `Manual` in each session; Main turn right picks
  `Manual`, left picks `Auto`, and toasts
  `Aux: Manual` / `Aux: Auto`. The visual names the bank in its upper-left corner (`x=2`, `y=12`)
  in the header font, in gray at half level: `Auto` or `Man`, short enough to stay clear of the
  widest top-card name (`Impulse Strength`) in both fonts. The header stays as in every visual. The
  encoders and the cards follow the bank strictly: in `Manual` only manual bindings apply and
  other sides show `-` and do nothing; in `Auto` only the auto map applies (the active Play
  page's layout, else the active layer's), so with Auto Map off every side shows `-`. Layer and
  Play page select keep the bank: the Manual cards stay on the patch-wide manual bindings, the
  Auto cards re-map. The bank is remembered for the session and never saved.
  Whenever another visual shows, or outside the view, the Aux encoders resolve by `Aux Prio.`
  as usual, and the stored `Aux Prio.` never changes.
- Fn + left column selects the layer as everywhere (the header follows, the Play overlay
  leaves). Fn/Shift+Fn + right column activates that Play page and toasts its name; the menu
  stays at root and the header shows the page.
- Assignment modes keep priority: the first Back leaves the mode, the next closes the view.
- Bound clicks run from the view: behavior actions, Play FX `Assign`, Sample, Drum and MIDI
  Drum Assign, Drum Preview, CC Learn, trigger-probability, Delay Stamp, Note Mapping and Arp
  Pattern Assign,
  Faders Tile
  Map, recording and the modals. A sample browser click (open, enter, up) closes the view
  and opens its page. `Signal` stays blocked with `Signal: Not in view`.
- Grid, keys, Aux and transport keep their meaning. The OLED dims and sleeps as on any page.

### Palette

Palette names are independent of menu sections. Runtime, Pi, and desktop UI colors use this
palette unless a behavior deliberately owns its own.

| Name | Hex | Section |
|---|---|---|
| `GREEN` | `#63D23F` | Build |
| `MAGENTA` | `#DD82CD` | Link |
| `BLUE` | `#35CFF2` | Shape |
| `YELLOW` | `#FFD447` | Play |
| `GRAY` | `#C9CED6` | System |
| `WHITE` | `#FFFFFF` | |
| `BLACK` | `#000000` | |

One grid exception: the Play Mix mute tile of a muted instrument is pure red (`#FF0000`, the
behavior primary red), so a mute never reads as a section color.

### Body rows

- The inverted highlight bar alone marks the selected menu row; there is no text marker, so a
  menu row's text sits at the same position selected or not, with or without an auto-map prefix. Every
  menu item is exactly one body row: selecting or editing never adds a menu row, and edit mode has no
  `*` marker (the snapshot's `editing` flag carries it). Group menu rows keep their trailing ` >`.
- Each menu row also carries its parts for the OLED: kind (`value`, `group` with `>`, `action`
  with `!`, `entry` for a sample-browser entry with no marker, or `picker` for a value picked
  from a list), label, value text, the edit cursor position of a text menu row being edited, the Aux
  cap (encoder 1-3, plain or Shift) whose turn or click runs it, and `active` for the entry a
  picker list has picked. Scroll metadata counts one menu row per item.
- Menu row shapes tell how a menu row changes: a right-aligned value (`Label  value`) is edited in place by
  turning; `Label: value >` is picked from the list the menu row opens; a bare `>` opens a page; `!`
  runs an action; `▸` marks the active entry of a picker list.
- Picker menu rows: the behavior selector (`Beh.: <behavior>`), the `Link > Mappings > Aux Mappings` pickers
  (`Turn`, `Click`, `S+Turn`, `S+Click`), LFO and MIDI CC In `Target`, `Link > Lx > X/Y Axis > Slot 1/Slot 2`,
  `Play > XY > X Axis/Y Axis`, `Play > Faders > Fader n > Target/S+Target`, the Faders `Tile Map`
  `Action`, `S+Action` and `Target`, `Note Mapping > Scale` and a sampler's loaded-sample menu row
  (`S1: <file>`, which opens the browser in the file's folder). The menu model marks these menu rows
  where it builds them; the value follows the label after a colon and a space at 70 % of the menu row
  color (black on the bar), clips with `..` by `x=116`, 3 columns before the right-aligned `>`,
  and on the selected menu row scrolls like a long label. A picker's breadcrumb shows only its label
  (`/B/L1: life/Beh.`).
- A picked target shows its target name (`Turn: L1 High Prob`, `Current: L1 High Prob`) even when its
  saved binding kept only the key or an old label; the name is the one its Aux toast gives, and a
  long `Current` menu row clips and scrolls like the picker menu row's value. A `Click`/`S+Click`
  picker shows the bound action's name (`Click: Assign FX`): its own entry's label, else the label of
  the menu row that runs it (for a behavior action or Restart Layer, its Build menu row on the layer it is
  bound to, so `Click: Restart Layer` whichever layer is active), and updates in place when a click binding
  changes.
- The `Behavior` group of a `Click`/`S+Click` and Tile Map `Action`/`S+Action` picker lists the
  active layer's actions and its `Restart Layer`, each bound on that layer, and follows a Fn + tile layer switch or a behavior pick. A cursor on a
  `Behavior` menu row the new list drops returns to the picker's menu row. Anything else, a group or an open
  group included, stays selected when the `Behavior` group or the `Current` menu row comes or goes above
  it.
- Entries in the lists below a picker menu row pick when pressed, so their menu rows (`..`, behaviors, note
  sets, targets, `(none)`) carry no `!`. The `Current:` shortcut menu row keeps it, as do actions in
  the sample browser and preset/kit lists and on ordinary pages.
- `!` marks an action menu row. Plain action menu rows drop one leading display space so the text lines up
  with ordinary menu rows. The OLED marks Aux-run menu rows with a gutter cap (below); only the text
  snapshot lines prefix them with `1-` (turn) or `1!` (click), `S1-`/`S1!` for the Shift bank.
  The Aux Map popup's capped `Trn` lines carry the same turn prefix (`1-Trn I1 Cutoff: 151`).
- Snapshots include rendered-row scroll metadata (`scrollOffset`, `totalRows`, `visibleRows`).
  When more than 8 menu rows exist, a 2 px scrollbar sits at `x=126..127`, `y=10..111`: a track at 1/6
  of the area color and a thumb in the area color, `max(6, 8*102/totalRows)` px tall. It is
  omitted for splash/confirm overlays unless menu metadata is present; the help popup sends its
  own.
- Left gutter: every menu row an Aux encoder runs shows its Aux cap at `x=0..6`, selected or not and never
  inverted: a disc at 28 % of the menu row color with 1-3 pips in the menu row color; a plain cap covers
  `s+1..s+7`, a Shift cap `s..s+6` with a 5 px bar at 55 % on `s+8`. On a page where any menu row
  shows a cap, the selection bar starts at `x=9` and labels at `x=12`. A page whose menu rows show no
  cap drops the gutter and lines up with the picker lists: the bar starts at `x=0` and labels at
  `x=6`, leaving `x=1..3` free, which mirrors the scrollbar room on the right. The bar, labels,
  markers, mini bars, E2 box and text cursor all follow the page's inset, the right edge stays
  put, and a slide between a capped and a cap-less page draws each side at its own inset.
- Picker lists use the list layout (`bodyLayout: "list"`) at every depth below a picker menu row:
  the behavior categories and lists, parameter-target trees, note set folders, the sample browser,
  the instrument `Preset` and `Kit` lists and the Presets `Load` list. They have no gutter: the bar
  starts at `x=0` and names at `x=6`. The active entry, and every folder or category that holds
  it, shows a 3x5 pointer at `x=1..3`, `y=s+2..s+6`, in the menu row color (black on the bar), and a
  picker opens with the cursor on it. A parameter picker points at its bound target's path, or at `(none)`
  when unbound; its `Current:` shortcut menu row carries no pointer. Preset and kit lists have no
  current entry, so no pointer. While the highlighted file's
  preview is sounding, its menu row carries `preview` and shows a 3x5 play triangle at `x=121..123`,
  `y=s+2..s+6`, in the menu row's value color; its label stops 4 px before it. The host reports the
  preview's start and length once the decoded file reaches the engine (`sample_preview_started`
  with `durationMs`); the mark ends with that length: the preview plays on through Pause,
  and only Stop, Panic, a patch load, a USB SD2 transfer start, a lost audio
  stream or another preview ends it early. Its end is a scene-only display
  step, not a snapshot deadline.
- Right column: values, `>`, `!` and mini bars end at `x=123` whether or not the page scrolls. `>`
  covers `x=120..122` and `!` sits on `x=121`, the center of the last digit cell. Unselected values
  draw at 70 % of the menu row color, values on the selection bar in black. The selection bar ends at
  `x=124` when the page scrolls (gap at `x=125`) and at `x=127` when it fits.
- Clipping: values, mini bars and markers keep their place. A label ends at least 3 blank columns
  before the value's ink and otherwise clips with `..`; on the selected menu row it scrolls through its
  room instead, one character every four snapshot attempts with a three-space gap. A text value
  longer than the room the whole label leaves clips with `..`, but always keeps at least a mini
  bar's 30 px; on the selected menu row that value scrolls instead of the label. Fixed labels are
  sized so that, with their widest value or mini bar, no menu row clips; only names (sample files,
  layer, instrument, bus and preset names, and picked values such as behaviors and targets) may
  clip or scroll. A picker's label leaves its value at least 30 px. A native test measures every
  menu row in m5x7 pixels, and the pre-push `every_walked_screen_fits_and_has_help` sweep walks every
  reachable screen in both glyph sets with device input and fails on any fixed label, value,
  overlay line or breadcrumb that clips, a selected name that does not scroll, a menu row without its
  own help, and a value that shows a raw `snake_case` id or a bare number for a text option.
- Editing (E2): the label part of the bar stays filled; the value sits in a black box from 2 px
  left of the value to the bar's right end, full bar height, drawn in the menu row color. A text menu row
  being edited shows its cursor character inverted (a block in the menu row's color with a black glyph), with
  room for a trailing cursor cell; when the text does not fit, it shows the part that keeps the
  cursor in view.
- Values show their unit right after the number (`80ms`, `35%`, `120bpm`, `-140dB`, `1.6kHz`,
  `5min`, `24st`, `-25c`), so labels carry none (`Mix`, not `Mix %`). Menu rows whose 0 switches their job off show
  `Off` there (spawn intervals and counts, Retrig, Glide, OLED Sleep, Dim Timer). Stored ids show
  display labels while saves keep the ids: Link triggers `Note On`/`Note Off`, Arp modes
  (`Outside In`), Trigger Prob. Mode `0%`/`Custom`/`100%`, FX types (`Filter LFO`), Play FX types
  (`Filter Sweep`, `HP Riser`) and targets (`B1`), HDMI modes (`Live Grid`) and instrument types
  (`Synth`, `Plucked`). Ratios read `4:1`. Every enum value in every section shows in Title Case
  (`Bar`, `Waterfall`, `Internal`, `Ping-Pong`); the menu trees list the stored ids, and `ms` stays
  a unit.
- An auto-labeled layer is named by its behavior's display name (`L5: fractal explorer`); the
  patch still saves the behavior id as its name. Instrument menu rows, breadcrumbs and pickers use the
  type name (`I3: Plucked B1`, `/S/I3: Plucked`).
- Play's page-select menu rows (`Mix`, `Pan`, `Route`, `Tempo`, `LFO`, `Rate`,
  `Trigger Gate`) show `!`: a press selects the page. `Faders`, `FX`, `XY`,
  `Transpose` and `Launch` are groups that select their page when entered. A bus-routed instrument's mixer shows a dim
  `Pan: from bus` menu row, because its bus pans it.
- Mini bars are 30×5 at `x=94..123`, `y=s+2..s+6`: a 1 px outline around a 28×3 inside. `fill`
  fills to the fraction; `marker` draws a center dot and a 2×3 position block. They draw at 70 %
  of the menu row color on black when unselected, black on the selection bar, and in the menu row color
  inside the editing box.
- `Num Style` has two modes. `bar` (the default) gives every bar-type number menu row a mini bar,
  selected or not, in place of the number; `numbers` shows numbers only and no bars.
  Each bar carries its fraction and style:
  `marker` for pan, semitones, cents, detune and envelope amount, `fill` otherwise.
- `Main Font` and `Small Font` (System > Display, after `Num Style`) each pick `Octessera` (the
  default, Octessera's edited glyphs) or `Original` (the unmodified m5x7 and Tom Thumb tables).
  Main covers menu rows, lists and the toast; Small covers the breadcrumb and footer hints.
  Stored as `mainFont` / `smallFont` (`octessera` or `original`) in the system preferences. The
  switch is presentation only: it takes the key fast path, rebuilds no menu and changes no
  stored musical value. The checks that menu rows and breadcrumbs fit must hold in both glyph sets.
- `Home Visual` (System > Display, after `Small Font`) picks what the home page shows between
  Play and System: `scope` (the default), `spectrum`, `waterfall` or `none`. See the signal band
  under the body layout.
  Stored as `homeVisual` in the system preferences; presentation only, through the key fast path.
  The band shows the session visual, which a Main press in the performance view cycles without
  saving; setting `Home Visual` sets both.
- Bar fractions follow encoder-turn space (see [Numeric steps](#numeric-steps)), so a bar moves
  evenly per detent: time menu rows use the share of normal detents from the minimum, frequency and Q
  menu rows `log(v/min) / log(max/min)`, reverb `Decay` and delay `Feedback` the log of the distance to
  the top, and every other menu row, including the instrument cutoff index, the linear share.
- Bars apply to FX params, synth/FM/sample shaping controls, editable mixer and FX bus volume/pan,
  Play FX controls, System sound/UI controls, Link axis controls, and behavior controls such as
  spawn interval/count, threshold, lifespan, and radius. Selector-like numeric menu rows stay plain text:
  MIDI channels, instrument/sample slots, layer selectors, and MIDI note ranges.
- Number value text uses compact units: `%`, `ms`/`s`, `Hz`, `bpm`, `dB`, semitones `st`/cents
  `c`, pan as `L16`/`C`/`R16`. Internal `0..1` ranges display as `0..100`.
- Times from 1 s show one decimal (`1.5s`), or two, rounded, off a whole tenth (`1.03s`), so
  each Fn fine step reads differently.

### Display priority

1. `display.off` keeps the OLED dark, on the boards and in the simulator.
2. A top-level `runtimeError` takes the full frame over splash, menu, and footer toast, and hides
   transport and event indicators. Exception: the native MIDI input-list failure keeps the concise
   `MIDI INPUTS` / `MIDI unavailable` menu frame and toast.
3. Splash.
4. Confirmation dialogs.
5. The setup portal modal, then the Backup / Restore card. Main or Back on a starting or running
   setup card (`Stop hotspot`) closes it and stops the portal; a radio crash during the stop still
   shows `Wi-Fi chip stopped`. A successful setup closes its card and
   opens the Sys. Info popup over the unchanged menu position, so the new address shows.
   An export that leaves damaged patches or presets out shows the footer toast
   `Export: N items skipped` over the Backup / Restore card. An accepted restore upload turns the
   card, shown again if Back had hidden it, into `Restore backup?` / `Replaces the` /
   `music on here.` / `Main: Restore` / `Back: Cancel` with no selected menu row (while the transport
   plays it reads `Stop playback` / `and restore?` / `Replaces the music` / `on here.` / `Main: Confirm` /
   `Back: Cancel`, and Main stops playback before the pre-restore backup runs); Main applies, Back
   cancels, and a cancel or the two-minute timeout returns to the plain card. Because the board
   takes the next Main or Back as the answer, the question wakes the OLED, keeps it from
   sleeping, and ranks above every runner screen except a running restore, including the
   runner's error screens, which show once it is answered. A runtime-latched error is drawn
   over everything, so while one is up the board passes Main and Back to it instead of
   answering; the question shows again once it is dismissed. An export request (`GET /export`)
   while the transport plays asks the same way: the card becomes `Export backup?` / `Stop playback` /
   `and export?` / `Main: Confirm` / `Back: Cancel`; Main stops playback and the export runs, Back
   or 60 seconds without an answer ends the request with HTTP 409 (`export_declined` or
   `export_not_confirmed`, `Stop playback to export`). If the client hangs up while the question is
   up (Ctrl-C on `curl`), the question is dropped (`export_abandoned`), the card disappears and
   playback is left alone. After Main the runtime must acknowledge the stop before the export
   starts; without that acknowledgement the request ends with HTTP 503 `playback_not_stopped`
   and nothing is exported. A stopped or paused board exports without asking and without
   touching the transport (its pause position, live notes and MIDI stay as they are; a stopped
   board whose Play has not been published yet is stopped for safety). A restore
   approval always stops the transport; if the runtime does not acknowledge the stop, the restore
   fails unchanged (`Restore failed` / `Nothing was` / `changed.`) before any backup is written.
   While an export or a pre-restore backup runs, the process memory lock is lifted so freed
   memory goes back to the system, then locked again, and the pages that were in RAM before are
   read back in so none stay in swap; every way of starting the transport (the Play button, MIDI Start, MIDI Continue) is refused in the
   runner with the toast `Backup running...` until the lock is back, those pages are re-touched and the run has ended. The desktop simulator has no Backup / Restore, so none of this
   applies there. The answer, the restore's
   progress and its result wake the OLED as well. A failed restore reads `Restore failed` over
   `Nothing was` / `changed.` / `Close` when the live data is as it was (it failed before the
   pre-restore archive was written, or put everything back and removed that archive), and over
   `Data may have` / `changed. Old data` / `kept as a backup.` / `Close` when the archive stays.
6. System info and help. On the boards, Sys. Info shows `IP: unavailable` and `MAC: unavailable`
   unless `wlan0` is up with a carrier (associated) and holds a usable IPv4 address. The
   `Samples missing`, `SD card repaired`, `Loaded leniently` and `Audio Overload` popups are
   help popups; `Samples missing` outranks the other three (see the SD2 samples and lenient load
   rules under save/load).
7. A Shape signal view or the performance view, then the menu, with the footer. Context toasts
   never change LED overlay priority.

### Runtime errors

- The error frame is plain language, not a debug dump. The title sits centered in the magenta
  bar. Below it, in its own rectangle (`x=10`, `y=34`, 18 columns, 12 px rows), come up to four
  wrapped text rows, a blank row, and a dim row with the operation id (for example
  `store_save_preset`, clipped with `...`). The footer reads `Press Main: OK`. Back and a Main
  press both still close it. The raw message is never drawn; one `eprintln!` line per error the
  runtime latches (domain, code, operation, full message) goes to the journal instead.
- The runtime keeps retrying `store_save_default`, `store_save_backup`, `store_save_recovery` and
  `store_save_system` while the data stays unsaved. Each of them shows its error once, in the
  runtime latch and the runner alike; its retries stay off the screen until that save works
  again. `Save Default` run by hand always shows (and logs) its own failure. A System save run by
  hand shows its failure on the runner's error screen; the runtime does not latch it again.
- Wording is chosen by operation, and only states what happens in every case of that family:
  `CAN'T SAVE` (`store_save_preset`: `<name> was not saved.` plus `A preset with that name
  exists.`, `Its data wasn't valid.` for an `invalid_payload` code, or `Check the SD card, then try
  again.`, with the name taken from the preset request
  and clipped to 14 cells, as for the load and delete screens below; a failure after the file was written reads `PRESET LIST`,
  `<name> was saved, but the preset list didn't refresh.`; `store_save_default`/`store_save_recovery`:
  `Your patch was not saved.`; `store_save_backup`: `A backup copy was not saved.`;
  `store_save_system`: `Settings were not saved.`; each followed by the SD card advice, or
  `Its data wasn't valid.` for an `invalid_payload` code), `CAN'T LOAD` (`store_load_default`:
  `Your saved patch didn't load. The patch in use hasn't changed.`; `store_load_system`:
  `Settings didn't load. The settings in use haven't changed.`; `store_load_preset`: `<name> didn't
  load. The patch in use hasn't changed.`), `CAN'T RESET` (a failed Factory System, filed under
  `store_load_system` with the message prefix `System reset failed: `: `Settings weren't reset.` plus
  the SD card advice), `CAN'T RENAME` (a Rename, filed under `store_save_preset` with the message
  prefix `Rename `: `Couldn't rename to <new name>.` plus `A preset with that name exists.` or the SD
  card advice), `PRESET LIST` (`store_list_presets`: `Couldn't list the presets. Check the SD
  card.`), `CAN'T DELETE` (`store_delete_preset`: `<name> wasn't
  deleted.` plus the SD card advice; the preset stays in the list. A preset already gone from the
  card is no failure on any host: it leaves the list with the toast `<name> was already gone`), `MIDI TROUBLE`
  (`midi_message`, `midi_list_outputs`), `AUDIO TROUBLE` (`audio_thread`: `Sound stopped.` plus
  press Play; `audio_command`), `SAMPLE TROUBLE` (any sample-domain error), `CAN'T RECORD`,
  `SETUP PORTAL`, `UPDATE`, `DATA TRANSFER`, and `OOPS` / `Something went wrong. Try again.` for
  everything else. `midi_list_inputs` keeps its concise `MIDI INPUTS` presentation.
- When a presentation exists in the display snapshot with the same title, the frame draws its
  rows (they carry the preset name); otherwise it derives the rows from the error metadata.
  PlaybackRuntime owns this layout; Pi consumes the rows.
- `PlaybackRuntime::latched_errors` is the sole owner of presented runtime-error visibility. While
  its top error is visible, ordinary physical `DeviceInput` messages are rewritten internally and
  never forwarded to platform adapters; `requestSnapshot: false` is ignored on this path.
- Awake `DeviceInput::ButtonA { pressed: Some(true) }` (Back) or
  `DeviceInput::EncoderPress { id: Some("main") }` dismisses only the exact captured top error, then
  emits the underlying menu/modal/OLED snapshot. Dismissal does not restart transport or emit any
  action, effect, event, or command. Every other input (releases, turns, aux, grid, `Other`) is
  consumed without changing state. Wake still wins: the input that wakes the OLED is consumed as wake
  input and does not dismiss.
- During the error gate, Shift/Fn/combined-modifier presses and releases update only physical held
  state and execute no mapped controls. Dismissal does not clear a modifier that is still held, and
  a release received during the gate reconciles held state before the UI is restored.

### Status icons and transport indicators

- Footer icons on `y=119..123`: the recording disc at `x=109..113`, the transport slot
  at `x=115..119` and the event diamond at `x=123..127`. Play is a 3×5 triangle at `x=117..119`
  (white, green on a measure flash, yellow on a beat flash), stop a 5×5 magenta square, pause two
  2×5 blue bars. The disc's slot is always reserved, and a toast never draws over the icons.
- While something the player set waits for its step, beat or bar on any layer, a white 7×7 `Q` stands
  around the event diamond at `x=121..127`, `y=118..124`, and the diamond inside it shrinks to 3×3:
  a Launch or Rate page press, a picked Sequencer page, or a new swing,
  which comes at the next beat. It goes once all of it has landed or was taken back.
- Event-dot and transport-flash timing uses native monotonic deadlines. The event dot holds full
  brightness for 200 ms, then fades in 100 ms steps at 1/2, 1/4 and 1/8 brightness and goes dark
  (500 ms in all); every new event restarts the 200 ms hold, so events less than 200 ms apart keep
  it steadily at full. The dot is a white 5×5 diamond. Beat/measure flashes last 90 ms. A visible start, fade step,
  flash-kind change, or expiry forces one snapshot; a retrigger while the dot is still at full
  brightness, or a same-kind flash retrigger, only moves the deadline. The fade adds at most one
  one-shot snapshot per 100 ms step; while playing, boards already capture on the 33 ms tick, so
  the fade only changes pixels (one extra OLED write per step, on the render worker).
- The CPU meter in the header's top right is three equal 2×5 bars (`x=120`, `123`, `126`,
  `y=0..4`) and is always shown on menu frames. It reads the highest load reported
  over the last 10 audio-load reports (about one second), in whole 5 % steps: persistent-worker
  utilization on the boards in Capacity mode, the audio block render ratio in Latency mode and on
  the desktop, which have no persistent workers. With `W` = `System > Audio > Engine > CPU Warn`
  (default 85): below `W/3` rounded to the nearest multiple of 5 no bar is lit (all three dark
  gray: no significant load); from there up to `floor(2W/3)` rounded down to a multiple of 5 one
  full green bar; from there up to `W` two full yellow bars; at or above `W` three red bars.
  Unlit bars are dark gray. For `W` = 85 that is gray below 30, green 30..54, yellow 55..84, red
  from 85. Green starts at 25/25/25/30/30/30 % and yellow at 45/50/50/55/60/60 % for `W` =
  70/75/80/85/90/95.
- There is no separate steady high-CPU icon and no steady-high state; the meter covers it.
- A missed-quantum flash shows a red 5×5 square with a center dot at `x=106..110` (boards in
  Capacity mode only: Latency and the desktop have no worker quanta to miss); the save flash
  a green 5×5 check mark at `x=113..117`. Both sit on the breadcrumb line (`y=0..4`) and may
  coexist. While a retried save (the patch autosave, the backup and recovery copies, or the
  System) has failed and no save of that kind has worked since, the save slot shows a red 5×5
  cross instead, on menu frames on the boards and the desktop alike. The one-shot `CAN'T SAVE`
  still shows on the first failure; the cross stays after it is dismissed, adds no deadline and
  takes no input. It clears when a save of that kind works, when `Save Default` or `Save System`
  is started by hand, and, for the patch autosave, when Auto Save is turned off or a patch,
  preset or factory patch is loaded with Auto Save off. A preset `Save As` does not clear it.
  A failed hand save with Auto Save off shows the cross too; it stays until a later save of that
  kind works, and nothing retries it.
- A red `CLIP` in the small font sits at `x=88..103` on the breadcrumb line while the output
  clips: a render block had a sample whose magnitude after Master Vol was above 1.0 before the
  final hard clamp (exactly 1.0 is not a clip), or a non-finite sample. A non-finite frame is
  output as silence, and the engine then clears the master and bus FX history it may have
  reached (delay lines, reverb combs, filter and envelope state). The audio source ORs the engine's per-block flag
  into each audio-load report (`AudioLoadStatus.output_clipped`), and the runtime holds `CLIP` for 2 s after the
  last clipped report. While it shows, the breadcrumb ends at `x=86` with the usual `..`; the rest
  of the time the header is unchanged. The hold is timed by the audio-load reports (every 100 ms),
  so `CLIP` adds no deadline: the frame is redrawn only when it appears and when it clears. There
  is no toast.
- The presentation also carries whether a System recording is running (`recordingActive`), from
  the recording status the host reports when a recording starts, finishes, or fails, and its
  pulse phase (`recordingPulseDim`). The red disc alternates full and half brightness every
  500 ms from the start of the take; a native deadline at each phase boundary refreshes the
  presentation at 2 Hz while recording. The phase holds while the OLED is dark or on a splash, so
  a sleeping screen has no pulse deadline and is not redrawn for it.
- `DeadlineMiss` is native, nonterminal ownership recovery. A newly missed persistent quantum
  replays the previous final master quantum exactly once when its frame count matches, otherwise it
  emits silence; later refills during recovery are silent. `missedQuantumFlash` stays set for five
  emitted seconds (`sampleRate * 5`), clears on the exact emitted-frame crossing, and resets on a
  later miss. Structural worker failures (`DispatchFailed`, `CompletionFailed`, `WorkerExited`,
  `InvalidBlock`) stay sticky terminal states and skip this recovery path.
- None of these status changes alter OLED layout or coordinates.

### Toasts

- Toasts render in a black box over the hint area (`x=0..107`, `y=115..127`), m5x7 text at `x=4`
  with capitals on `y=117..123`, from a 17-character window fitted to 104 px (`..` when it still
  clips). The recording disc, transport icon and event dot stay visible. While more of a longer message follows the window, its last
  two columns show `..`; they clear once the message end is in view. Longer messages wait 800 ms,
  scroll once by one column every 200 ms, and hold their end for 800 ms; they never wrap. The
  window follows the time since the toast appeared, not the snapshot rate, so the Pi and the
  desktop scroll at the same speed. A long toast stays up for its whole scroll and end pause even
  past its normal timeout. Short messages schedule no scrolling. On a splash frame (`Going to
  sleep`, the power splashes) the toast draws in the splash's own box (`y=100..117`, 5×7 font, 18
  columns) from the same scrolling 17-character window, so it scrolls exactly like a menu toast
  and never clips.
- Selected long menu rows advance one character every four display snapshot attempts (the host
  supplies a 33 ms attempt cadence while they scroll) with a three-space cycle gap. Short selected menu rows schedule no scrolling.
- A replaced toast starts its scroll over. A toast whose end shows schedules no more scroll steps.
- Aux turn toasts don't scroll. One too wide for the 17 columns names its target in the footer
  hints' short form, lower-case vowels inside words dropped from the right until it fits
  (`L1 Y Ctff Frm: 64` for `L1 Y Cutoff From`); only if that still does not fit does it show its
  end at once behind `..`, so the value is always visible. Repeated turns change the value in place
  and keep the name as shown, shortening it further only when a wider value no longer fits.
- Context changes show toasts without a prefix: picking a layer toasts it like the root
  breadcrumb (`L3: raindrops`), and picking a Play page toasts the page's menu name (`FX`). Help and confirm modals keep display priority over them. Releasing the Fn + left-column
  layer tile is consumed: it reaches no behavior and redraws nothing.
- Holding Shift, Fn, or Shift+Fn for more than one second without another mapped action shows a hint
  toast: `Sh: assign/edit`, `Fn: nav/alt`, or `Help: Sh+Fn+Main`. Startup shows
  `Help: Sh+Fn+Main` too. Existing toasts, help/confirm dialogs, assignment overlays, and consumed
  mappings suppress the hint. An open Play page suppresses the Shift hint: its assign half, the
  param-mod lanes, is off there, and Shift + grid presses take the page's own meaning (Mix's bus
  view, the Shift fader bank, a step down). Shift + Aux turns and clicks still use the Shift bank
  and Shift + Back still restarts the layer on a Play page.

### OLED animations

- Five transitions animate, in 33 ms frames with ease-out steps; the last step is the end state:
  - Selection move (cursor ±1 menu row, same page and scroll): the bar slides 13 px in 5/9/13 px steps
    (~100 ms); the text stays put.
  - Scroll (scroll offset ±1, same selected slot): the list moves 13 px in 5/9/13 px steps under the
    fixed bar; rows inside the bar's band draw selected, rows outside unselected; the scrollbar thumb
    follows.
  - Enter submenu / back (menu stack one level deeper / shallower): the body rows `y=9..113` slide
    left / right in 48/88/116/128 px steps (~133 ms). Breadcrumb, area rule and footer switch to
    the new page at once.
  - Edit enter / exit: the E2 box grows from / shrinks to the bar's right end over two frames
    (half, then full or gone; ~67 ms).
  - Toast show / hide: the black box slides up from / down to the bottom edge in 5/9/12/13 rows
    (~133 ms). A hiding toast keeps its last text. The footer icons stay visible.
- Nothing else animates: header and footer status icons only have the recording pulse and the event
  dot fade. Modals, splash, off and runtime-error screens never animate.
- Time-based, never frame-counted: the native runner compares each display capture with the one
  before; a recognized change starts an animation at that capture's instant, and every later capture
  shows the step for its own instant. A board that delivers fewer frames shows fewer steps but ends
  on time, and the end state is always the exact static frame.
- New input mid-animation jumps the running animation to its end state, and the new change animates
  from there. A change of the same kind within that kind's duration of the previous one (a fast
  encoder spin) shows its end state at once. Selection moves and scrolls count as one kind, and
  every page, selection, scroll or edit change restarts their window, even one that does not
  animate, so a spin that runs from moving the bar into scrolling the list stays a spin.
- Animations never delay input: device input, menu application, event dispatch and audio run as
  before, and the menu state changes immediately. While an animation runs, each frame boundary is a
  timed display deadline (`next_timed_display_snapshot_deadline_after`), so both boards and the
  desktop refresh at the 33 ms frame pace and stop when it ends. The boards serve these steps,
  like the indicator and recording-pulse steps, with native scene captures only: playing or
  stopped, a step never builds a runtime snapshot on the runtime thread. A stopped board builds
  snapshots only for input and the runner-state deadlines (`next_display_state_deadline_after`).
  Like input snapshots, those deadline snapshots carry the audio settings (`settings.instruments`,
  `mixer`, `panPositions`) only when `audioConfigRevision` moved past the last snapshot that
  carried them; consumers keep the last ones, as the desktop's snapshot merge does.
- The snapshot carries the resolved step as `oledAnimation` (`null` when settled): `body` is
  `select` (`fromRow`, `moved`), `scroll` (`from`, `down`, `moved`), `slide` (`from`, `forward`,
  `moved`) or `edit`; `toast` is `{text, visibleRows}`. `from` is the page being left. The shared
  renderer composes the frame; desktop and both boards draw the same pixels.

### NeoKey snapshot contract

- The native snapshot owns NeoKey presentation. Back is magenta. Space is magenta when stopped, blue
  when paused, dim green while playing at rest, yellow on beat flashes, and green on measure
  flashes. Shift and Fn are blue while combined, yellow while held, and dim gray otherwise.
- `neoKeyLeds.back`, `.space`, `.shift`, and `.fn` are required native RGB values before brightness
  scaling. Desktop and Pi apply the same basis-point rule: normal scale is
  `buttonBrightness * 100`; dimmed scale is zero for zero brightness, otherwise
  `max(buttonBrightness * 8, 400)`; each channel is `(channel * scale + 5000) / 10000`.
- `eventDotOn`, `transportIcon`, and `transportFlash` are required top-level snapshot fields.
  `transportFlash` is not duplicated under `settings`.

## Grid

### Coordinate boundary

- The grid is a fixed 8×8. Native behavior/world coordinates use a lower-left origin: `(0,0)` is
  bottom-left and `y` increases upward.
- Display and hardware frames use top-left row-major order at the boundary. `platform-core` owns the
  pure logical row-major and logical/display projection helpers; `playback-runtime` delegates its
  display-index API to them.
- Desktop `GRID_DOMAIN` is a deliberate boundary mirror for input and rendering, checked against
  every tile in `resources/grid-projection-v1.json`. The fixture is verification data, not a runtime
  projection table.
- HAL NeoTrellis wiring stays fixed adapter data: four device quadrants, physical keys, device
  addresses, and GRB output are kept apart from the shared world/display projection.

### Tile colors

Each tile's LED color comes from its behavior palette and `TileTriggerType`. Every behavior provides
inactive, active, and stable colors; the defaults are inactive black, active yellow, and stable
green. Inactive black is preferred unless a behavior needs another off color. A behavior whose
things keep their own colors (pong's ball and paddles, blockout's block grid rows) may give every lit tile its own color, which
replaces the trigger colors below for lit tiles; off tiles keep the inactive color. The Sequencer
in `Levels` `low/med/high` shows each lit tile in its level's color at full brightness, the
soft-to-strong ramp of Sampler Assign and the probability map: green `Low`, yellow
`Med`, magenta `High`; in `on/off`
every lit tile is full yellow.

| Condition | Color |
|---|---|
| Tile off | Behavior inactive color |
| `activate` | Behavior active color |
| `stable` | Behavior stable color |
| `deactivate` | `GRAY` |
| `scanned` | `BLUE` (only in scan mode `scanning`) |

Grid Bright scales the result after the palette is applied. Snapshots also expose logical
active-tile booleans so simulator paint controls never infer tile state from RGB.

### Overlays and priority

The grid is composed in this order; each step paints over the previous one.

1. Behavior tile colors.
2. Scan progress: on the active layer in scan mode `scanning`, the current scan line or lane
   segment that sounded last (before Play, the one that sounds first) gets a dim white lift.
3. The active Play page overlay (see [play.md](menu-tree/play.md)). Play FX `Assign` switches to the
   `fx` page, so FX assignment uses the FX page overlay; the Faders Tile Map `Assign` switches
   to the `faders` page and dims its free action-column tiles gray. Each page dims behavior tiles to a quarter
   and draws its markers on top. Play Mix draws the live-only mute toggles on grid row 0 (green active,
   red muted) and each volume marker on grid rows `1..7`, dimmed while that instrument is muted; while
   Shift is held it shows the bus and master view instead (see play.md). Play
   Tempo's Tap tile pulses with the Play key's beat flash while playing.
4. The active Sample, Drum, MIDI Drum, probability, Delay Stamp, note stamp or Arp Pattern assignment (only one
   assignment mode is active at a time). Each blacks out the grid first.
   - Sample assignment: tiles of the selected sample slot light green (Low), yellow (Medium),
     magenta (High), or gray (Base), the probability map's soft-to-strong ramp; tiles of other sample slots light dim gray.
   - Drum assignment: the selected voice's tiles are bright white, other assigned tiles dim white,
     empty tiles dark.
   - MIDI Drum assignment: tiles whose pad has the current Note and Pad Vel are bright white, other
     stamped tiles dim white, empty tiles dark.
   - Probability map: black `0%`, green `low`, yellow `high`, magenta `100%`.
   - Delay Stamps (`Delay Stamps > Assign`): blue stamp 1, magenta stamp 2, yellow stamp 3, green
     stamp 4, black none.
   - Note stamps (`Note Mapping > Assign`): tiles stamped with the current Tile Note light gray,
     tiles of other notes dim gray; unstamped tiles stay dark.
   - Arp Pattern (`Arp > Pattern > Assign`): a column per step, a grid row per degree (degree 1, the
     lowest key down, at the bottom); each step's tile is green (note), blue (+octave), yellow (-1 semitone) or
     magenta (both), a third as bright past Length; rests stay dark. While the layer's Custom Arp
     has keys down, the column of the step it played last gets a dim white lift and its note is
     white.
5. Param-mod lanes, only while Shift is held without Fn, no Play page or assignment is active, and
   the highlighted menu row is a bindable parameter. Grid rows `y=0..1` and columns `x=0..1` show dim gray
   lanes; X slot 1/2 paint grid row 0/1 and Y slot 1/2 paint column 0/1, green (magenta when inverted),
   bright for the highlighted target and dim otherwise. Tiles `(0,0)` and `(1,1)` are white. A
   press on a lane maps that menu row to the slot; a Build menu row (Step Rate or a behavior
   setting) maps the active layer's own value, which stays that layer's after a layer switch.
6. Fn navigation, while Fn or Shift+Fn is held and no assignment is active. All other tiles go
   black. The left column is the layer column: without an active Play page the active layer is
   blue and the other configured layers dim green, so only the active layer is bright, and `none`
   layers are dim gray; with an active Play page every
   configured layer is blue. A layer whose trigger mode is `0%` (gated by Shift+Fn + left column, which ignores `none` layers as the Trigger Gate page does,
   the Trigger Gate page, or its saved `Trigger Prob.` mode) shows magenta where it would be blue
   and dim magenta where it would be green; one paused on Play's [Launch](menu-tree/play.md#launch) page shows red
   and dim red there instead, gated or not; `none` layers stay dim gray. The right column lists the Play pages of the held bank by grid row
   (Fn: technical, Shift+Fn: musical), dim yellow, with the active page green; free grid rows are dim
   gray.

World coordinates keep the bottom-left origin and the normal LED display conversion in every
overlay.

Ghost Tiles (`System > Display`, off by default): when on, every tile that is lit on another
non-`none` layer but not on the active layer gets a very dim green lift (`+16,+35,+10`) on top of
the active layer's background color. Ghosts sit below everything else: the active layer's own
tiles, the scan progress ray and every overlay above draw over them.

Hardware Test (`System > Maintenance`, confirmed) stops as Stop does, cutting every sound and
sending All Notes Off to each MIDI channel that sounded, and takes over the OLED, grid
and NeoKey LEDs until it ends. *Main* click moves on; *Back* leaves, except on the Keys step where it
is one of the keys under test.

1. Grid LEDs: every tile dim white, corners `(0,0)` magenta, `(7,0)` green, `(0,7)` blue, `(7,7)`
   white. NeoKeys show magenta, green, blue, white from Back to Fn.
2. Tiles: pressed tiles stay green (white while held); the OLED counts `Seen N/64`. Presses don't
   reach the layer.
3. Keys: each of Back, Play, Shift and Fn marks `ok` and turns its key green.
4. Encoders: turning Main and each Aux, and clicking each Aux, marks `ok`.
5. Sound: an 800 ms A440 on the first Synth, FM or Plucked slot, again on *Play*; without one the
   OLED says so.
6. A summary of tiles, keys and encoders seen; *Main* returns to the menu.

### Sectioned scanning

- `Sections=1` scans one full column per step for `columns` and one full grid row per step for `rows`.
- `Sections=2`, `4`, or `8` split the grid into that many sections across the scan direction and
  scan each section in turn:
  - `columns`: sections are `8 / Sections` grid rows tall, starting at the bottom. The column-segment
    line moves left to right across section 1, then section 2, and so on. Total steps:
    `gridWidth * sections`.
  - `rows`: sections are `8 / Sections` columns wide, starting at the left. The row-segment line
    moves bottom to top through section 1, then section 2. Total steps: `gridHeight * sections`.
  - `reverse` runs the same step sequence backwards. `ping-pong` runs each section forward, then
    back, before the next one, with both ends played twice: twice the total steps.
  - A scan setting changed while playing is heard from the next step, with the line where it would be had
    it always run so. A Scan Dir from Play's Launch page waits for `Launch At` and turns the line where it is.
    Steps always land on the Scan Unit grid; see [link.md](menu-tree/link.md#events-and-scanning).
- A scan line with sections just walks through every section in turn, triggering events as the tile
  mapping defines them. Each step compares the tiles under the line with the tiles it held one
  step before, position by position along it; a lane, mono lanes included, is one such position.
- Stop and emergency reset return the scan index to origin.
- `Mapping`, shown while scanning with `Sections` above 1, decides whether the Link mapping runs on
  across the sections (`continue`) or every section plays with the first one's (`repeat`): then a
  tile plays with everything its matching tile in the first section has in Link, its pitch, stamps,
  probability, lanes, slots and pad, while whether it is lit, its intensity and what the grid shows
  stay its own. Scanned notes and presses by hand alike; see [link.md](menu-tree/link.md).

## Aux Encoder Binding

- Each aux encoder has a turn slot (value parameters: number/enum/bool) and a press slot (actions),
  plus a separate shifted custom bank of the same shape.
- Plain turn/press uses the normal bank and Shift turn/press the shifted bank, each with auto-map
  fallback. Shifted bindings persist as
  `runtimeConfig.shiftAuxBindings`, mirroring `runtimeConfig.auxBindings`.
- Fn + aux press binds or overwrites the matching custom slot: on a value menu row (highlighted, no
  need to be editing) it binds the Turn slot; on an action menu row it binds the `!` press slot. Shift + Fn + aux press writes the shifted
  bank instead. A System menu row binds nothing (see [Parameter target pickers](#parameter-target-pickers)).
- A regular press triggers the press slot action; a regular turn adjusts the turn slot value. Enum
  turns clamp without wrapping; bool turns go `-1 => Off`, `+1 => On`.
- `activeBehavior` updates re-initialize behavior state. A setting a behavior action turned
  (Gravity Dir, Fractal, wind direction, field sign, food layout) is kept in the behavior's
  settings block, so the next settings change starts from it.
- A behavior setting change, whether a menu edit, an Aux turn, a Faders press or a source holding
  the menu row (layer X/Y, XY or MIDI CC In), sets it on the running world: the world, its place
  and its sounding notes stay, and the next step plays the new value. Kuramoto's Frequency Spread retunes the oscillators, Lava Lamp's Blob
  Count adds blobs at the bottom or drops the newest on the next step, Cyclic's States folds
  tiles into the new count, a lowered cap (Ant Max Ants, Bounce Max Balls, Twinkle Density)
  removes the extras on the next step, Boids Flock Size, Orbit Particle Count and Physarum Agent
  Count add members beside the others or drop the newest on the next step, Pong Paddle Size
  resizes the paddles on the next step, and a pattern behavior draws its next step with the new
  value. Menu rows a world must start over for still re-initialize it: Blockout Start Rows, Keys
  Quantize and every behavior's `Pattern` menu row, which picks the layout, so the new one shows at
  once. A pattern behavior that starts over
  keeps its place in its cycle and the hits pressed in or out of it (a Cycle change clears
  those).
- Aux value changes become autosave-eligible after the native 150 ms edit debounce, counted from
  the first unsettled edit. Pi autosaves write the latest eligible revision two seconds after the
  first unsaved one, whether transport is playing or stopped; newer revisions do not move that
  deadline, so continuous edits or modulation still save every few seconds. Stopping
  `octessera.service` writes a pending autosave immediately before the app exits. Closing the
  desktop app writes the autosave it still holds, then the newer one that held save kept waiting.
- The menu lives under [`Link > Mappings > Aux Mappings`](menu-tree/link.md#aux-mappings).

### Auto-map

- `System > Controls > Auto Map` turns it on. Context-sensitive mappings fill both banks for the
  focused menu context.
- `System > Controls > Aux Prio.` (Aux Priority, `runtimeConfig.auxPriority`, `manual|auto`,
  default `manual`; shown right after Auto Map only while Auto Map is on, inserted and removed in
  place) decides an Aux side that has both a manual binding and an auto target. Manual: the manual binding wins.
  Auto: the auto target wins, so manual bindings act only where the page's layout leaves that turn
  or click empty, such as pages without a layout. The rule applies per turn and per click, plain
  and Shift bank alike, and the same resolver feeds Aux input, the menu row caps, the footer hints and
  the Fn mapping overlay.
- Each layout lists up to six entries in order of how often they are played: the first three go
  to Aux 1-3, the rest to Shift + Aux 1-3. The behavior and FX slot layouts come from
  `resources/aux-auto-map.json`, which is built into the app and parsed once at startup: each
  entry names the settings menu row it turns and the action it clicks, and a behavior's entries follow
  its Step Rate turn.
- On every layout, a turn whose menu row is hidden now ([hidden menu rows](#menu-structure)) is left empty, so
  no cap, hint or turn names it and a manual binding has that side; the turn is back when the menu row
  is. The other entries keep their places. A menu row open for editing counts as shown.
- Menu rows an Aux runs wear its gutter cap ([Body rows](#body-rows)), selected or not. The text
  snapshot lines show the same as `1-Cutoff`, `1!Assign` or `S1-Key` in place of the menu row indent.
- Behavior menu rows map Step Rate to Aux 1 and a behavior-specific set after it (for example Life:
  Count, then Interval with a Spawn press, then the glider Interval with a Glider press on
  Shift + Aux 1).
  Sequencer maps Step Rate, Page X, Page Y, then Advance on Shift + Aux 1, each page turn only while
  its menu row shows. Looper maps Step
  Rate, Length with a Punch In/Out press, then a Clear Loop press. Shapes maps Step
  Rate, Lifespan, Interval with an Add Pulse press, then Shape on Shift + Aux 1.
  The listening behaviors map Listen To (`Listen`) to Aux 2.
  Behaviors without their own layout map only Step Rate. The active layer's
  `Beh.: <behavior>` menu row uses the same layout, so its caps, footer hints and Aux turns match the
  menu rows below it.
- Instrument layouts (Aux 1-3 | Shift + Aux 1-3):

  | Context | Aux 1-3 | Shift + Aux 1-3 |
  |---|---|---|
  | Synth, FM, Plucked, Drum, Sampler Filter | Cutoff, Res, Env | Key, Type |
  | Amp (every type) | Gain, Vel | |
  | Envelopes (Synth, FM, Plucked, Sampler, Drum Filter Env) | Atk, Dec, Rel | Sus |
  | Synth oscillator | Wave, Level, Detune | PW (while Wave is pulse), Octave |
  | FM tone menu rows | Index, Ratio, Cutoff | Res, Fine, Gain |
  | Plucked string menu rows | Dec, Bright, Pick | Body, Disp, Gain |
  | Drum Voice/Edit (selected voice) | Tune, Dec, Tone | Level, Noise, Atk |
  | Drum Base Vel, Vel Levels | Base, Levels, Gain | |
  | Other Sampler menu rows, Sample Assign | Slot (Assign press), Tune, Base | Levels, Gain |
  | Mixer | Vol, Pan, Route | |

- FX slot layouts:

  | FX | Aux 1-3 | Shift + Aux 1-3 |
  |---|---|---|
  | reverb | Mix, Dec, Damp | |
  | delay | Mix, FB, Time (`Time` in ms mode, `Time Note` in note mode) | Spread |
  | tremolo, auto_pan | Rate, Depth | |
  | vibrato | Mix, Rate, Depth | Base, FB |
  | chorus | Mix, Depth, Rate | FB, Base |
  | flanger | Mix, FB, Rate | Depth, Base |
  | wah, filter_lfo | Rate, Depth, Center | Q |
  | duck, gate | Amt, Rel, Thresh | Atk |
  | filter_follow | Amt, Center, Q | Rel, Atk |
  | vocoder | Mix, Shift, Noise | Rel, Atk |
  | bitcrusher | Mix, Bits, Down | |
  | saturator | Mix, Drive | |
  | distortion | Mix, Drive, Clip | |
  | glitch | Mix, Chance, Slice | |
  | compressor | Mix, Thresh, Ratio | Makeup, Atk, Rel |
  | eq | Mix, Low, Mid | High, MidHz, MidQ |
  | vinyl | Mix, Crackle, Warp | Sat |

  Like the Delay's Time, a Rate, the Glitch's Slice and the Rel of a Duck, Gate or Filter Follow turn the menu row their Mode
  shows (`Rate` or `Rate Note`, `Slice` or `Slice Note`, `Release` or `Release Note`).

  Global FX slots offer `none | vinyl | eq | compressor | saturator | distortion | bitcrusher`
  and use the same layouts.

- Play FX layouts (Aux 1 click is always `Assign FX`): stutter Rate, Depth; freeze Mix, Rel;
  filter_sweep Cutoff, Res, In | Out; pitch_shift Mix, Semi, Cents | In, Out; tape_stop Stop,
  Start; reverse Mix, Length; trance_gate Rate, Depth, Smooth; dub_throw Mix, Time, FB; wash
  Mix, Size, Rel; hp_riser Cutoff, Res, In | Out; crush Mix, Bits, Down. Like a bus Delay's
  Time, the stutter and trance_gate Rate, the dub_throw Time, the filter_sweep and hp_riser In
  and Out, the tape_stop Stop and Start and the reverse Length turn the menu row their Mode shows
  (`Rate` or `Rate Note`, `Time` or `Time Note`, `Sweep In` or `In Note`, and so on).
- Every FX and Play FX type with a Mix menu row shows it first, in the menu and on Aux 1.
- FM Index, Plucked Decay, and the selected Drum voice Tone emit typed controls without
  reinitializing the whole slot.
- No auto-map applies inside Link. In Play, Play FX params and `Assign` use the Play FX layout
  (also listed in [`Play > FX > Aux Map`](menu-tree/play.md)).
- In the performance view the context is the active Play page's layout where it has one (Play
  FX), otherwise the active layer's behavior layout, also on Play pages without a layout (Mix,
  Pan, Route, Tempo, LFO, Faders, XY, Transpose, Rate, Trigger Gate, Launch). Layer and page select
  re-map the encoders and the footer hints follow. Manual bindings merge under `Aux Prio.`,
  except while the view shows its `aux` visual, where the picked bank applies strictly (see
  [Performance view](#performance-view)).
- No auto-map applies while an assignment mode is active (Sample, Drum, MIDI Drum and trigger-probability
  Assign, Play FX and Faders Tile Map `Assign`): no auto caps, no auto hints, and Aux input skips the auto
  layout. Manual bindings keep working, and the layout returns when Back leaves the mode.
- Only one assignment mode is active at a time: entering one leaves any other, and one Back press
  leaves it; with help shown over the mode, the first Back closes the help and the mode stays. While a mode is active, holding Shift or Fn shows no modifier hint toast.

### Footer hints

- The presentation carries, per Aux 1-3 and for the plain and the Shift layer, the turn and the
  click hint of the control that encoder runs on the focused page, merged under Aux Priority
  exactly as a turn or click resolves. Each hint has its full label (the binding or
  layout label), the color of the menu section that owns the target (Play
  remote pages own none, so a bus mix hint is Shape blue; clicks: behavior actions Build, platform
  effects by their area), and whether it comes from the auto map or a manual binding. The Shift
  layer flag is set while Shift (alone or with Fn) is held.
- A manual hint names its target: the bound menu row's label for a turn, the bound action's own menu row
  label for a click (`Clone` for `Shape > I1 > Slot Actions > Clone`). Every turn label, manual or auto,
  starts with the short name of the instrument, bus, layer or master chain it belongs to
  (`I1 Cutoff`, `B3 Mix`, `L5 Density`, `M Drive`); global targets such as `BPM` have none. A manual binding whose target no
  longer exists (its FX slot type, instrument kind or behavior changed) shows no hint on that
  side, and an auto hint it overrides under Manual priority stays hidden too.
- Slots sit at `x=0`, `37` and `74`: a cap at `x..x+6` on `y=118..124` (Shift cap `117..125`
  with its bar) in the hint's color, labels in Tom Thumb from `x+9`. A slot with nothing mapped
  draws nothing. A single turn or click label is centered on its cap (`y=119..123`); with both,
  the click label with a trailing `!` sits on `y=115..119` and the turn label on `y=123..127`.
- A label may run on through an empty neighbor's slot up to `x=107`; otherwise it stops 2 px
  before the next shown cap. A label that does not fit drops lower-case vowels inside words from
  the right, then is cut; a click label keeps its `!`. While Shift (alone or with Fn) is held the
  footer shows the Shift-layer hints under Shift caps.
- `System > Controls > Auto Hints` and `Manual Hints` (both default on) drop the auto-map or the
  manual hints. They change only the footer; menu row caps stay.

### Aux toasts

- A turn or click names its target, not the control: you know which control you touched, so the
  toast tells what it changed. A turn shows the target with the short name of what it belongs to
  and its value as the menu row shows it, for example `L1 Count: 3`, `B1 Dly Feedback: 49`. A
  bus or Global FX slot's target names the slot by its effect's short name, so the toast fits
  (`B1 Rvb Mix`, `Cmp` in the master chain); when two or more slots of the bus or master chain
  hold the same effect, each of them adds its slot number (`Dly1`, `Dly3`). The slot's own Type
  menu row, a menu row its current effect lacks and an empty slot use the slot number instead
  (`B1 S2 Type: Delay`), which stays put while Type turns. A menu row whose siblings in the same
  instrument or layer share its name adds the part it sits in: `I1 Amp Attack`, `I1 Flt Attack`
  and `I1 Idx Attack` (FM), `I1 O2 Wave`, `I1 Uni Detune`, `I1 Flt Type`, `I1 V3 Decay`,
  `L1 X Bend From`, `L1 Y Vel To`, `L1 Arp Mode`, `L1 Arp Length` and `L1 Prob Mode`. A bound
  menu row the menu hides right now keeps its name (`L1 X Bend Curve` while the lane is off). A group's `Enabled` switch
  in an instrument or layer takes the group's name (`I1 Vibrato`, `I1 Vel Levels`,
  `I1 MIDI Inst.`, `L1 X Bend`); an LFO's stays `LFO1 Enabled`. Every place a binding shows names
  its target the same way, whatever label the binding was saved with: the footer hints, the mappings
  popup, the Aux Mappings, CC In, Faders, Tile Map, XY, LFO and layer X/Y slot pickers with their
  `Current` menu rows, and the `Assigned`, Faders and XY toasts. A test holds every bindable key to a
  target name of its own.
  A turn toast too wide for the OLED takes the footer hints' short form, and one that still does
  not fit shows its end, the value, at once (see Toasts); a click
  shows its action, `Assign FX`, a slot-bound action with its slot (`I2 S1 Assign`,
  `I3 V2 Assign`, `I1 Clone`), or `L1 Spawn` for an auto-mapped behavior action on the active
  layer, unless the action shows its own toast (`L1 restarted`) or opens its confirmation
  (`Confirm Clone`). The Shift bank toasts the same way.
- Compact control labels: `Trn-1`, `Clk-1`, `S+Trn-1`, `S+Clk-1`. Toasts with no target keep
  them to fit the toast width; the mappings popup shows the encoder's cap icon beside `Trn` and
  `Clk` instead; the `Link > Mappings > Aux Mappings` menu rows spell them out
  (`Turn`, `Click`, `S+Turn`, `S+Click`).
- Unbound: `Trn-1: No binding`, `S+Clk-1: No binding`; every unbound control answers the same way
  and changes nothing (`F3: No binding`, `Tile: No binding`, `LFO3: No binding` for an LFO switched
  on without a target on its page or menu row, `XY: No binding` for a pad with neither axis bound, whose marker still follows the press).
- Fn + Aux bind: `Trn-1: Bound I1 Cutoff` for a value, `Clk-3: Bound L1 Seed Random` for an action
  (`S+Trn-1`/`S+Clk-1` for the Shift bank); with nothing bindable selected `Aux-1: Nothing to bind`.
  The instrument menu rows it binds are listed under
  [Binding targets](menu-tree/shape.md#binding-targets). The `Link > Mappings > Aux Mappings` pickers show the new binding at once. Picking a target in those pickers
  toasts the same way, and picking `(none)` toasts `Clk-3: Cleared`.
- Repeated turns of the same target keep the visible toast: only the value changes in place and the
  1.2 s timeout restarts with each turn. A different target, or a turn after the toast expired or
  was replaced, starts a fresh toast. Fresh turn toasts for different targets are throttled to one
  per 500 ms, showing the latest queued one when the throttle ends.

### Inactive (stale) bindings

- Bindings are not removed when their target context changes. If a bound target is inactive, the
  input is ignored, a scoped `not active` toast is shown, and the binding stays for later.
- Turn examples:
  - FX param missing for the current slot type: `B1 S1 timeNote not active` (the slot by number,
    as its current effect has no such menu row, and the raw key name, as the menu row is gone)
  - Instrument type changed away from the bound subtree: `I1 Filter cutoff not active`
    (a CC, X/Y slot, LFO or Fader mapped there likewise moves nothing and leaves the patch
    clean; when the slot is that type again, the value a CC or X/Y slot holds lands at once and
    an LFO moves the menu row again, while a Fader, like an Aux turn, left nothing to land)
  - Layer scan field while `scanMode` is not `scanning`: `L1 Scan Dir not active`
  - Layer behavior changed away from the bound behavior's setting (`layers.N.build.life.*`
    while L1 plays Brain): `L1 Interval not active`, until the layer plays that behavior again
- A timing menu row its Mode hides (a note-mode Delay's `Time`, an LFO's `Rate`, Glitch's `Slice`,
  the `Release` of a Duck, Gate or Filter Follow, an instrument Vibrato's `Rate`, a Play FX's Hz or ms menu rows) is not stale: a binding to it shows the stored
  value in its toast, and a turn, CC, X/Y slot, LFO or Fader on it changes nothing, in the sound
  or the patch. When the Mode goes back to Hz or ms, the value a CC or X/Y slot holds there lands
  at once; an Aux turn or a Fader stored nothing, so the menu row keeps the rate or time its note
  played, and an LFO moves around whichever value the menu row lands on.
  An auto-mapped FX Aux turn takes the menu row the Mode shows instead (see the FX slot layouts).
  A bus FX note menu row, Phase Lock or Phase hidden in Hz or ms mode, or a bus LFO's Phase hidden
  while Phase Lock is off, is not stale either: a binding to it shows the stored value in its
  toast. A CC or X/Y slot on it stores and sends its value, which plays once the menu row shows
  again; an Aux turn or a Fader on it stores nothing, as for the Mode-hidden menu rows above. An LFO
  cannot target these menu rows, shown or hidden: they step.
- A Sequencer level menu row its `Levels` hides (`Intensity` in `low/med/high`, `Low`, `Med` and `High`
  in `on/off`) is not stale either: an Aux turn, Fader, CC, XY axis or X/Y
  slot on it still sets, shows and saves its value, which plays once `Levels` shows the menu row
  again. An LFO cannot target a layer's settings, shown or hidden.
- A Sampler shows only the selected slot's `Start` and `Loop`, but a binding to another slot's
  is not stale either: its turn moves that slot and goes live as a menu edit does, and its toast
  names the slot (`I1 S3 Start`), as the pickers do (`S3 Start`).
- Press bindings store the behavior action key, or `restart_layer` for the layer's Build `Restart Layer`,
  and the layer it was bound on (`layer`, 0-based and required, in the saved `pressAction`; a
  binding to a Build menu row always takes that menu row's layer). A press runs that layer's action whichever
  layer is active, so a tile bound to L5 Restart restarts L5 while L1 is selected; its toast names the
  layer (`L5 restarted`). Only when that layer's behavior does not offer the action now (for Restart Layer: the layer
  has no behavior) is it `L5 Restart not active`; changing the behavior does not move the binding to
  another action. Auto-mapped clicks keep acting on the active layer, and their toast names it.
  A `reset_behavior`, as 0.10.0 and older saved it, loads as `restart_layer`. A Sample Assign press whose
  instrument is no longer a Sampler is also `not active`. A click saved on Twinkle's, Ink's or
  Reaction Diffusion's own clear action (`clearStars`, `clearInk`, `clearChemicals`) loads as `clearGrid`.
- A behavior action that asks first (the Sequencer's `Clear All Pages`) opens its confirmation from its
  Build menu row, a bound click and a Faders tile alike; Confirm runs it on the layer it was pressed
  for, whichever is active then.
- Scope prefixes are 1-indexed: `B<N>` bus, `I<N>` instrument, `L<N>` layer. Behavior config uses
  the active layer scope.

## Modulation

- Behavior ticks and held XY input update persistent source contributions without cloning or
  reapplying unchanged held targets. Global Link LFOs advance at 24 PPQN; with the internal clock,
  LFOs shorter than `1/8` are also evaluated at quarter-pulse steps in between (see
  [link.md](menu-tree/link.md#lfos)).
- The native process combines persistent, held tick/XY, and LFO contributions, clamps once, and
  applies one resolved value per target endpoint. An active LFO step visits only dirty LFO target
  keys plus other contributors sharing them.
- Manual modulation is last edit wins. A menu edit, Aux turn, or Faders press drops every
  held layer X/Y, Play XY, or MIDI CC source on that key, so the edit is what plays. A held
  source that moves later drops the held source that moved before it, and the next CC or XY move
  takes the key back. A layer X/Y takes the key back when a tile that starts a note lands on
  another column or grid row; tiles on the coordinate it held leave the edit playing. Changing an FX bus, Global FX or Play FX
  type counts as an edit of all that effect's parameters. LFOs keep adding on top of whichever value owns the key. What a held source
  sets is an edit, behavior settings included: it plays, is saved and stays. Clearing a source
  (unbinding or retargeting it, CC 121, an FX or behavior type change) leaves the value where it
  set it, and switching a behavior away and back brings that value back. The target's menu row
  shows the value a held source sets, in the menu row's own units, so the next encoder click steps
  from what plays; an LFO's share never reaches the menu row. The Faders bar shows
  the value of the held source that owns its target.
- `BPM`, `Swing A` and `Swing B` follow the layers in the picker's `Link` group and take every source. A held
  layer X/Y, Play XY or MIDI CC In source sets them like a BPM or Swing menu row edit: the clock
  retimes from its current phase, everything timed in notes follows (as under Retiming), and the
  menu row and the
  save take the held whole value like any held target's. An LFO rides only the clock: the tempo the internal
  clock runs at, and with it everything timed in notes (behavior ticks, swing offsets, a Gate or
  Arp turn as a note, and the rest as under Retiming), and the swing each next beat takes. The BPM and Swing menu rows and the save keep the set
  value, and Stop drops the LFO's share. Under external sync the incoming clock sets the pace and an LFO on BPM does
  nothing; a held source still sets the BPM value as the menu row does there.
- Each instrument's `Vel Scale` (`instruments.N.velocityScalePct`) is a target like its other
  numbers; a held source or a Faders press sets it like an edit of its menu row.
- Changed persistent grid/XY targets from one step share one revision and one delayed autosave
  payload; no immediate full payload or behavior-state serialization is emitted.
- Config/patch transactions reset candidate modulation state, install all persistent owners, and
  resample active XY afterwards.
- Every LFO phase advances and wraps while playing, also when the LFO is off, untargeted, or at
  depth zero; only enabled targeted LFOs trigger modulation work. Other PPQN paths never advance
  LFOs or process unrelated held sources; wall-clock time only places the quarter-pulse step of
  a short LFO inside the current pulse.
- Modulation sources, in their stable order: layer X/Y slots (per layer X1, X2, Y1, Y2), Play
  X/Y, the eight Link LFOs, the eight MIDI CC In slots, then the layers' Intensity slots (per
  layer Int1, Int2), then their Pitch Wheel, Mod Wheel and Pressure slots, which came last so no older source moved. A CC slot (a CC number, or pitch bend as `PB` and channel pressure as `AT`) holds its last value (`64`, or `8192` of pitch bend's 14 bits, is the middle of the range) like a held XY position; a
  loaded patch starts with none, and CC 121 (Reset All Controllers) lets go of the slots on its channel and
  their targets keep the values the slots set ([link.md](menu-tree/link.md#midi-cc-in)). Play Faders are not
  sources: a press sets its target like a menu edit ([play.md](menu-tree/play.md#faders)).
- Layer X/Y, Play XY, LFO, and MIDI CC In assignments are staged through the native claim
  validator. An exclusive target may have one layer/Play/CC claim, and an LFO may never claim one. A rejected
  assignment leaves binding, contribution, revision, autosave state, and menu focus unchanged and
  shows `That setting can't be assigned.`, `This control can't move that setting.`,
  `LFOs only move smooth settings.`, or
  `Already on another control. Clear that first.`. Accepted assignments and removals refresh the visible
  `Current:` label.
- Link axis lanes ([link.md](menu-tree/link.md)):
  - Pitch is additive across axes (`X Steps + Y Steps`), signed `-16..16`, and uses scale-degree
    stepping, not post-quantize.
  - `Velocity` replaces the velocity the tile's intensity gives with the lane value; that
    velocity against the base 96 scales it and the instrument's Vel Curve and Vel Scale shape it last
    (see [Trigger types](#trigger-types)). The layer's Intensity lanes work the same way on the
    tile's intensity instead of its position ([link.md](menu-tree/link.md#intensity)), and its
    Pitch Wheel, Mod Wheel and Pressure lanes on where that wheel stands ([link.md](menu-tree/link.md#wheels)). `Filter Cutoff` emits CC74 (lowpass cutoff)
    and `Filter Res` emits CC71 (lowpass resonance), and `Bend` sends its value as a 14-bit pitch bend (64 is no bend, 0 and 127 the ends of the slot's Bend Range, so an internal slot at Bend Range 0 neither bends nor sends a bent copy to MIDI out; a MIDI Inst. slot gets it on its channel as one pitch bend with the note-on, not a ramp; a MIDI Drum or an Off slot gets none) that holds until the slot's own bend (Bend menu row, strip) moves, with the wheels' bend added on top, the slot changes type or channel, a factory preset, Reset or Clone replaces it, Panic or a patch load, Stop on an internal slot, or its lane switches off or the layer leaves the slot. Stop ends an internal instrument's held CC74/CC71 values and its lane bend, so the engine slot and its Send MIDI copy go back to its own bend (Bend menu row, strip) and the wheels' and the next tile after Play bends them again; besides that copy's bend, external MIDI gets only CC123 on Stop, so gear keeps its filter, and a MIDI Inst. slot keeps its lane bend (unless a Send MIDI copy shares its channel). A tile whose bend the slot already has bends the engine no further, but MIDI out gets it again with every tile, on a MIDI Inst.'s channel or a Send MIDI copy, so gear that lost it catches up; two slots that share a MIDI channel share one bend on the gear. An internal instrument keeps the last CC74/CC71
    value until a patch load, Panic, Stop, a change of its instrument type, or its lane switches
    off or the layer leaves the slot; Pause keeps it. CC74 moves
    the instrument's own cutoff, with its Filter Env and Key Tracking, evenly in pitch: 64 leaves it
    alone, 0 and 127 take it about 3.5 octaves down or up. CC71 replaces the resonance.
  - When both the X and the Y lane of a kind are on (Velocity, Filter Cutoff, Filter Res, Bend), the
    tile sends the average of the two, one value per kind; an Intensity Filter Cutoff, Filter Res
    or Bend lane that is on joins that average, and so does a wheel's Velocity, Filter Cutoff or
    Filter Res lane once the wheel has moved. A wheel's Bend adds instead. From tiles, Filter Cutoff, Filter Res and Bend send
    with a note-on only, never with its note-off, so a ringing note keeps its sound when its tile
    goes dark. They ride with that note-on: a tile that strikes nothing sends none; when presses of
    one key merge, the loudest sounds where it is with its own tile's values; and when a Delay drops
    a copy, a muted MIDI slot or a long catch-up skips a strike, the values of the press that does
    not sound go with it. An Arp turn sends each Octaves copy its tile's values, so every copy
    carries its own. Switching a lane off (every lane of a kind), or moving the layer's Tile On Inst,
    Stays Inst or Tile Off Inst away from a slot while the lane stays on, forgets its value on the internal slots
    it no longer reaches: Cutoff and Res return to the instrument's own, Bend to the slot's own
    bend; a MIDI Inst. gets CC74 (Cutoff) or CC71 (Res) at 64, the middle, and its own bend, a
    MIDI Drum gets the same CC at 64 on its own channel, and so does an internal slot's copy on
    MIDI out under `Send MIDI` `all`; an Off slot gets no CC.
    An instrument that changes its type or MIDI channel, or whose MIDI toggle goes off, gives them
    back where it played and gets them where it plays now, and a patch load gives back every one the
    old patch's lanes moved.
    A slot another layer still holds a filter value for goes to that value instead, and a slot
    another layer's Bend lane still reaches keeps its bend. A lane whose layer has played no tile
    yet holds none. Only a filter that was sent goes back. A Delay or Retrig hit still waiting when
    the lane goes off lands without its value, so nothing comes back after it. A MIDI channel gets
    each CC at 64 once, however many of its slots the lane leaves, or the value last sent to a slot
    that stays on that channel (a MIDI Inst., a MIDI Drum, or an internal slot's Send MIDI copy); an
    internal slot still forgets its own value then. `Send MIDI` going from `all` to `midi` gives the
    copies' gear its filter back the same way, and back to `all` sends the ones held again; so do
    muting and unmuting an internal instrument whose copy goes out.
  - Each value lane applies its curve after `Grid Offs`: `linear` maps position `t` directly,
    `curve` uses the quadratic ease-in `t²`. Both clamp `t` to `0..1`, hit `From` and `To` exactly,
    and stay inside the inclusive range between them, including when `From > To`.
  - `Grid Offs` rotates axis indexing (at offset 5 the first tile gets the value of the sixth, and the rest follow and wrap). Its bounds are
    `-(GRID_SIZE-1)..+(GRID_SIZE-1)`, so `-7..7`.

### Live parameter glides

- A held source (Play XY, layer X/Y, MIDI CC In) plays the nearest whole menu step, the same
  value the menu row and the save hold, so saving, loading or letting go never moves the sound. An
  LFO adds its share on top at its exact value between menu steps, so a slow LFO glides; cutoff
  goes through the same log curve as the menu, in the whole Hz it is saved as on a whole
  step and continuously in between. Pan positions, sample Tune, and drum per-sound values stay whole steps.
- Continuous sound parameters glide whenever they change live, from a menu edit, Aux, a Fader,
  or modulation:
  - instrument and bus Volume and Pan: linear over 5 ms;
  - instrument tone, per slot over 10 ms in steps of one render block: oscillator Level, Detune,
    and Pulse Width; amp Gain and Velocity Sensitivity; filter Cutoff (evenly in pitch),
    Resonance, Env Amount, and Key Tracking on Synth, FM, Pluck, and Drum; FM Index, Vel to Index,
    Mod Shape, and Mod Mix; Pluck Decay and Brightness; Sampler Cutoff (in pitch) and Resonance;
  - bus and Global FX, frame by frame over 10 ms: Mix, Depth, Feedback, Spread, Drive, Clip,
    Reverb Decay and Damp, Filter LFO/Wah Center (in pitch) and Q, Duck and Gate Threshold and Amount,
    Filter Follow Center (in pitch), Amount and Q, Vocoder Shift and Noise,
    Compressor Threshold, Ratio, and Makeup, EQ band gains, Mid Freq (in pitch) and Mid Q, and the
    Vinyl amounts.
- Everything else switches at once: envelope times and sustain, waveforms, octaves, filter and FX
  types, FM Ratio and Fine, values a voice reads only when it starts (Pluck pick, dispersion, and
  body; drum per-sound values; Sampler Tune, Gain, Velocity, Env Amount, Key Tracking, and
  envelope stages before Release; instrument Vibrato Delay, and Phase unless the Vibrato is in
  Note mode with Phase Lock on, where a Phase edit moves the sounding notes' wobble and eases
  them onto it as a Rate Note change does; instrument Glide and Unison), FX Rates, Attack and
  Release, Glitch Chance and Slice, every Mode and note menu row, Phase Lock and bus LFO Phase (a
  locked LFO or Vibrato then eases onto its new place on the beat, see Phase Lock), Bitcrusher Bits
  and Downsample, and instrument Vibrato Enabled, Depth and Rate (each voice moves its vibrato pitch
  once per render block anyway).
- Bus Delay and Dub Throw Time, in ms or as a note (a bus Delay up to 6 s, a 1/1 at 40 BPM),
  glides to a new value like tape on a 50 ms curve whenever it changes live: a menu edit, a tempo change in note mode, Aux, a
  Fader, or modulation. A patch or config load lands on its Time at once. Either way the echoes
  already in the line keep playing.
- Patch and config loads, slot rebuilds, and instrument type changes land on their values without
  a glide.

## Save and Load

- Ordinary System preferences, including Auto Save and Backups, are saved when a changed editor is
  exited with Main or Back. Unchanged or reverted edits do not save, turning does not write on every
  step, and System edits never dirty the musical patch. If a System write is pending when another
  edit completes, only the latest completed snapshot is kept for the follow-up; overlapping edits do
  not each guarantee a physical write. A `MIDI Out` or `MIDI In` port pick saves System the same way
  once the host reports the new port, and so do the sample browser's `Set Favorite` and
  `Remove Favorite`.
- `System > Saves > Save System` is an optional explicit flush; `Load System` loads local
  device settings without stopping music or silently rebooting. Perf. Mode, the one
  restart-sensitive setting, saves through the confirmed Apply flow
  ([system.md](menu-tree/system.md#restart-sensitive-settings)), which writes only System settings,
  keeps unsaved music, and offers `Restart now` to restart only the app. USB Audio, HDMI Audio,
  MIDI To and USB To save like other System preferences and apply live, also after Load System or a
  backup restore ([system.md](menu-tree/system.md#live-device-settings)).
- Reboot and Shutdown refuse alike: `Still saving. Try again in a few seconds.` while a System write or
  follow-up is pending, `Save or apply System settings first` while System is dirty, `Still saving your
  patch...` / `Still saving the preset...` while those writes run. An unsaved patch stops neither: the
  recovery save keeps it. With Auto Save on, an autosave still waiting is written to the default patch as well; with it off, the
  confirmation says `Unsaved changes stay in Maintenance > Saved Copies > Recovery Copy.` On the desktop simulator Reboot relaunches the app and
  Shutdown quits it. An allowed Reboot or Shutdown keeps Patch-only recovery. A `Save Default` or preset save
  started while another patch or preset write is still running is refused with the same toast.
- `Auto Save` and `Backups` under `System > Saves` govern the default patch in
  `default.patch.json`. Auto Save is off by default. When on, eligible musical edits emit deferred
  saves; fast audio-facing edits update state and audio immediately and coalesce payload generation
  for about 150 ms, so storage writes the latest settled value. Changing the Auto Save preference
  itself saves to System after a changed editor exit; switching it on with unsaved patch edits also
  marks the patch for an autosave write, and switching it off writes nothing.
- Patch autosave, rolling backups, and recovery saves are patch-only. Backups are on by default: the
  first eligible dirty edit or Auto Save preset load may trigger one immediately, later backups are
  at least five minutes apart, and hosts keep the latest 20 rolling patch backups.
- `System > Maintenance > Saved Copies` lists the recovery copy and the rolling backups, each backup labeled by its save time and loaded by its file identity (see
  [System](menu-tree/system.md#saved-copies)); loading one asks `Confirm Load`, replaces the whole
  patch like a preset load and never touches System. It works the same on both boards and the
  desktop simulator.
- `Save Default` writes the default patch. Confirmed `Load Default` and named-preset loads stop/reset
  playback and panic/clear held notes while keeping local System settings and ports. With Auto
  Save on, a loaded named preset or `Factory Patch` also becomes the saved default patch, so a
  restart comes back to it. After saving a named preset (Save As, Presets `Save`), Auto Save still writes the patch to the
  default patch. With Auto Save off, a preset save counts as saving the patch.
- A confirmed load waits for the current patch's save when a patch write is pending or an Auto
  Save-eligible patch edit is dirty: it shows `Saving, then loading`, saves (or lets the pending write
  finish), then loads. A failed save drops the load with `Not saved, so not loaded. Check the SD card.`. With Auto Save
  off and no pending write, the confirmation may discard unsaved patch edits on purpose. With Auto
  Save on, `Load Default` asks `Load saved patch? Auto Save is on, so there's nothing older to go back
  to.`, since its save first makes the saved patch the current one. After a
  load the menu stays on the menu row it was loaded from. A named preset whose file is gone shows
  `Not found: <name>` and leaves the current patch and its name untouched.
- `Save As` or `Rename` onto the name of another existing preset confirms with
  `Overwrite preset <name>?` (Rename: `Overwrite preset <target> with <source>?`). The store
  refuses to replace an existing preset unless that overwrite was confirmed.
  Names match exactly, so on the boards `foo` and `Foo` are two presets. The desktop's store
  cannot hold both, so there a `Save As` or `Rename` onto a name that differs from another
  preset's only in letter case is refused (Save As shows `CAN'T SAVE` with
  `<name> was not saved. A preset with that name exists.`).
- `Rename` moves the stored preset file to the new name in one step, so it keeps its own music and
  the loaded patch is neither saved nor changed. The toast reads `Renamed to <name>`. The current
  preset name follows only when the renamed preset was the loaded one, and clears when the rename
  replaced the loaded preset's name. `Apply` with no preset picked, such as an Aux click bound to
  it after the rename finished, saves and renames nothing. Renaming a preset to its own name
  writes nothing either.
- Patches, named presets, `.oct` musical exports, the local default patch, rolling backups, and
  recovery all keep any safe relative WAV sample path (no absolute paths, `..`, or backslashes),
  even when the media is missing. On another device the patch loads cleanly where the same files
  exist; elsewhere the affected slots show `N/A-<filename>` and can be remapped. The bundled library
  is the plain `samples/` folder; there is no sample manifest.
- Samples on the OLED SD card (SD2, paths under `sd-card/`): a pulled card keeps playing what's
  already loaded; the rest comes back when the card does. When the boards see a card mount
  (checked about once a second), each instrument with an `N/A-` card sample reloads through its
  normal off-thread load. Slots whose file is there lose `N/A-` and play, and the `Samples missing`
  popup closes once no slot is missing any more, as it also does after a patch load that plays
  none of the missing files. Slots still missing stay `N/A-` and do not reopen a
  dismissed popup. Pulling the card or starting a transfer reloads nothing; only a later reload of
  that instrument (an edit, a patch load) turns its card slots `N/A-` until the card returns. The
  desktop has no SD2.
- A card the pre-mount check repaired opens the `SD card repaired` popup once per repair, at boot
  or while running (a remount after a transfer that left it dirty), and not again after an app
  restart. It uses the help popup: Main
  press or Back closes it, and Main turn scrolls it. Under the startup splash it waits for the
  splash to end, and the boot still shows its `Help: Sh+Fn+Main` toast. The `Samples missing` popup
  outranks it: a repair reported while that popup is open, or a repair popup that newly missing
  samples replace, shows once `Samples missing` closes, whether pressed away or closed because
  the card samples loaded.
- A behavior field in a loaded patch or preset that holds the wrong kind of value (a
  word where a number goes, a fraction for a whole number) or an option its menu row does not
  offer loads at its default, and the rest of the patch loads as saved. Such a lenient load turns Auto Save off and opens the `Loaded
  leniently` help popup, which lists each field as `L1 life: Step` (layer, behavior,
  settings menu row, or the saved name of a field no menu row shows), those of behaviors a layer
  remembers but does not play among them, and says the file stays as it was
  until the player saves, and that Auto Save is off now and can be turned on again in `System >
  Saves`. `Save Default`, a preset save, or turning Auto Save back on writes the
  defaults over those fields; nothing else is refused. The popup ranks below `Samples missing`
  like `SD card repaired`.
- The first audio underrun or missed render block after a patch load (or after a CPU Guard or
  Perf. Mode change, from the menu or from a System load) opens the `Audio Overload` help popup,
  once, not on every miss. For about 2 s after such a load or change no miss opens it, since the
  change itself can make the first audio after it late; the first miss after that does. CPU
  Guard still cuts at once for every miss, and a start-up gets the same quiet period when it loads a saved patch (a board's default patch loads like any other), so only a start without a patch load has none. Such a load
  or change also closes an `Audio Overload` popup still up, as it was about what played before.
  Main turn scrolls it, Main press or Back closes it, and playback and the grid keep going. With
  CPU Guard
  on Weak or Medium the body reads `CPU limit reached, so the quietest notes were cut. Try
  fewer effects or notes at once, or System > Audio > CPU Guard > Strong to cut earlier.`; on
  Strong `CPU limit reached, so the quietest notes were cut. Try fewer effects or notes at once,
  or lower Max Voices in Shape > I1-I8.`; on Max 32, Max 64 or Off `CPU limit reached. System >
  Audio > CPU Guard > Medium or Strong cuts the quietest notes to keep the sound clean.`
  ([System audio](menu-tree/system.md#audio) has the reaction rules.)
- Named presets are portable patch files. Loading one applies musical patch state only and keeps
  local settings such as brightness, MIDI ports/sync, USB, HDMI, recording settings, audio buffer,
  Auto Save/Backups, and sample favorites. Aux bindings travel with the patch, whatever they target.
- Patch-persistent state and transient state per section are listed in
  [build.md](menu-tree/build.md#layer-runtime-behavior) and [play.md](menu-tree/play.md#persistence).

### Save files and ownership

| File | Owner | Raspberry | Orange |
| --- | --- | --- | --- |
| `system.json` | System settings | `/home/pi/presets/system.json` | `/var/lib/octessera/presets/system.json` |
| `default.patch.json` | Default musical patch | `/home/pi/presets/` | `/var/lib/octessera/presets/` |

- `default.patch.json` holds a document of kind `octessera.patch`, schema version 2; `system.json`
  holds the System document.
- Both hosts write each file atomically on their platform worker, off the runtime thread, and
  answer with an identified completion that updates the save baseline. A host refuses a load that
  arrives while its own default write is pending.
- The desktop host also keeps `audio-output.json`, the `System > Audio > Audio Out` pick of this
  computer; it is no System setting, and the boards have neither the menu row nor the file
  ([system.md](menu-tree/system.md#audio)).
- Desktop seeds both files into an empty store folder at first launch and refuses any other
  incomplete or unrecognised store rather than guessing.
- `crates/playback-runtime` owns classification, validation, and save/load intent; the desktop and
  Pi adapters own paths and atomic writes. The two writes are independent, not a two-file
  transaction.
- Shipped defaults come from `config/defaults/`.
- A patch load (a named preset, the default patch, Factory Patch, Empty Patch, or the patches of
  a Restore or transfer bundle) stops playback as Stop does, with a MIDI panic, ends every held
  Play FX, tile, XY latch, mute and Transpose, drops a menu edit still waiting to apply, the
  assign mode and the sample browser, replaces the whole patch with the loaded one, and
  never changes System settings: nothing of the patch that was playing survives or keeps
  sounding. A patch that carries a System setting is refused with
  `a patch can't carry the System setting <key>`, and one that leaves out a setting with
  `the patch leaves out <path>`; a host refuses such a preset before it loads. System settings
  change only through System itself: its own edits, `Load System`, `Factory System`, and the
  preferences a Restore brings back.

Some ownership decisions do not follow the menu headings:

| Control or data | Owner | Note |
| --- | --- | --- |
| Build worlds, saved grids and Looper events; Link mappings, scale, probability, tempo and swing; Shape instruments, mixer and FX; persistent Play FX and XY | Musical patch | Held notes, transport phase and live gestures are never saved. |
| System output route, global MIDI ports, sync, Send MIDI, Notes In, MIDI To, USB To, audio buffer/optimization, CPU Guard (`voiceStealingMode`), master volume, display/HDMI, Auto Save/Backups policy, recording limits | System settings | Device paths and ports stay local. A MIDI instrument's channel and note settings still travel with the patch. |
| Link → Mappings → Aux Mappings, including Shift | Musical patch | Every binding travels with the patch. None targets a System setting or action; a saved one that did loads cleared. |
| Shape sample-browser favorites | System settings | Bookmarks are local; assigned sample IDs are musical. |
| Active layer, behavior and Play-page selection | Musical patch | The saved initial focus, not live transport state. |

Save/Load, Panic, reboot, recording, and setup are actions, not saved fields.

## Config Persistence (ConfigPayload)

- Native `ConfigPayload` is produced and consumed by `crates/playback-runtime/src/native_runner.rs`.
- It stores the active behavior, per-layer behavior/config/state, Link settings, mapping,
  instruments, mixer, FX, Play settings, MIDI settings, UI settings, and persistence flags.
- Restore accepts current payloads and the older saved shapes of 0.9.8 and later, sanitizes external
  compatibility data, then applies only native-owned runtime/core fields.
- Behavior state is restored when saved and compatible; a behavior change initializes the new
  behavior's state through the native behavior engine.
- A restore puts every layer's behavior and scan line on their first step, so a loaded config starts from a
  deterministic position.

## Brightness

- OLED Bright sets the SSD1351 master contrast current (command `C7h`, 16 steps) instead of
  scaling pixels, so dimming keeps full color depth and costs a few command bytes, not a frame
  write. Its values `1..16` (default 12) are the panel's 16 levels, one per detent: value `v`
  sends step `v - 1`, so 16 sends `0Fh`, the panel init value.
- OLED frames, recordings included, stay at full intensity. Raspberry and Orange send the step
  from the render worker once the runtime owns the panel, whenever the step changes, and again
  after an ownership restore. The boot logo shows at full panel current until then. The desktop
  simulator multiplies the displayed image by `v / 16` to match.
- Grid Bright scales matrix LED RGB intensity; Button Bright scales NeoKey LED intensity.
- On the device, Grid Bright above 20 can cause flicker. The full range
  stays available; an edit that takes it from 20 or below to above 20 toasts `May flicker`,
  once per crossing. Boot, a load and the desktop simulator never show the toast.
- The Dim Timer applies an extra dim while the OLED stays on: grid LEDs at `brightness × 0.08`,
  never below `0.04` unless Grid Bright is 0, NeoKeys the same in basis points. The desktop
  simulator draws the grid with exactly the boards' scaling and no lift of faint colors, so what
  it shows at a given Grid Bright is what the hardware shows.
- Device input and each setup-portal phase change wake the OLED, clear the dim, and restart both
  timers. A repeated status with the same phase does not. Other runtime and transport messages
  never wake it.
- While any tile, NeoKey button or encoder button is held, neither OLED Sleep nor the Dim Timer
  runs: the player is evidently still playing. Encoder releases reach the runtime as
  `encoder_release` (both boards, and the simulator's Enter, aux-click keys and dial button) only
  for this. The release restarts both timers like any input. A hold that nothing changes for ten
  minutes stops counting, so a release lost on the bus can't keep the OLED lit for good.
- A press or turn that wakes the OLED is consumed as wake input. A grid tile or button release
  that wakes it (only possible after that ten-minute limit) is still handled, so a Play FX,
  fader or XY tile stops on release.
- A grid tile released while a confirmation dialog is open is still handled, so a held Keys note,
  Play FX, fader or XY tile ends; the dialog stays open and ignores other grid input.
- Once `OLED Sleep` turns `display.off` on, Pi replaces semantic grid and NeoKey output with a 10 Hz
  sparse dim-star animation of independently pulsing stars: at most three grid stars, a new one tried
  every 0.75-2 s, and one NeoKey star tried every 2.5-5 s, each glowing for 2-4 s on a squared-sine
  envelope that lingers near dark so the lowest LED steps pass slowly. It ignores `ledsDimmed`,
  stays within the sleep dim scale, and keeps a zero-brightness blackout dark. The desktop
  simulator has no star animation: its grid and NeoKeys go on showing the live frame at the Dim
  Timer level, so a sleeping simulator can still be watched.

## Native Behavior Contract

Native behaviors are `NativeBehavior` variants, each registered by one row of the `native_behaviors!`
table in `crates/platform-core/src/behaviors/native_behavior.rs` plus its Build menu slot in
`catalog.rs`; its state type implements `BehaviorWorld`. Each behavior provides:

- a stable behavior id
- initial state from config
- input and tick transitions
- a render model for the grid
- serialization/deserialization of saved state
- optional config menu items; a behavior that lists none gets no Settings entry, so one whose
  actions turn saved settings must list menu rows for them
- optional pages, for a behavior that plays one page of a larger canvas: `Page X`, `Page Y` and
  `Prepare` then work the same for each. Only the Sequencer has them: the pattern behaviors work out
  each `Cycle` from the step they are on and have no pages to pick or draw ahead
- an optional answer to an action it ran: a toast, and the setting the action turned, if any. A
  bound click toasts its own label over the answer unless a setting turned, and the runtime keeps
  that setting with the layer's settings
- optional immediate input-transition interpretation
- an optional grid interaction mode such as paint or momentary

Input events:

- `DeviceInput` carries `grid_press` and `grid_release`. Behaviors that ignore `grid_release` do
  nothing with it.
  The Sequencer edits a tile at its press alone: off, Med, High, Low and off again in `Levels`
  `low/med/high`, on and off in `on/off`. `keys` uses press→activate and release→deactivate; `looper` uses the same live
  semantics and can overdub step-quantized press/release events into its loop. Grid presses and
  keyboard notes record by one rule. While playing, an event goes to the nearest step: in the first
  half of a step, that step (it already sounded live, so it plays from the next pass); in the
  second half, the next step, which skips that event once on this pass so it does not hit twice;
  where the loop jumps first (a new rate, a restart or sync on the Launch page, a resync, an accepted
  MIDI Start), a press goes to the step it jumps to with its
  release, and the skip with them, while a release alone stays with its press. Stop forgets the skip,
  so the next Play plays the event.
  Step 1 sounds at Play, as on every layer. Stopped or paused, it goes to the step the
  loop waits on, which single-stepping moves. A
  release that would share its press's step goes one step later, so a short note survives. A release
  whose press was not recorded, as of a key down since before punching in, is not kept. On replay
  a recorded press strikes its tile again (`activate`) even when it is still lit, so taps on
  consecutive steps or at Length 1 play every hit; a press sounds for its whole step, and a release
  after it on the same step ends it at the next step. Only the
  tiles are saved; the skip mark is runtime state. Its Length setting is
  only the loop window (1-64 steps): lowering it keeps the recorded steps past the window, which
  neither play nor record, and raising it brings them back; a Length turn keeps the loop's place
  (wrapped into the window), held pads and sounding loop notes. Clear Loop erases all of them and
  keeps the loop's place, so the next recording stays on the bar. A pad or keyboard key going
  down on a replayed tile Clear Loop just darkened ends that tile's Link note at once, before the
  key's own note sounds.
  A pad or keyboard key let up on a tile whose loop note still sounds, its recorded release passed
  while the key held the tile lit, darkens the tile, and the next step plays the tile's Off, so
  the loop's note ends.
- With immediate input-transition interpretation, `platform-core` runs grid changes from input
  through the same Link/mapping pipeline as a tick and produces immediate musical events. `keys` and
  `looper` use this for finger-drumming response.

### Trigger types

Link plays three trigger kinds: `activate` (`Tile On`), `stable` (`Stays On`) and `deactivate`
(`Tile Off`), below also On, Hold and Off. They come from one of two sources, and everything after the source (probability, mapping, Delay Stamps,
Note Mode) is the same for both. No switch gates either source; only the menu rows decide.

| Kind | Direct source (scan mode `none`) | Scan source (scan mode `scanning`) |
|---|---|---|
| `activate` | Tile becomes active (birth, shape hits tile, etc.) | Line reaches a lit tile after a dark one |
| `stable` | Tile stays active (alive, inside shape interior, etc.) | Line reaches a lit tile after a lit one |
| `deactivate` | Tile becomes inactive (death, shape leaves tile, etc.) | Line reaches a dark tile after a lit one |

Behaviors still mark tiles with `TileTriggerType` (`scanned` only colors the LEDs). Direct: Link
fires `stable` at each behavior step for every tile lit before and after the step that fired no
On or Off event; the play behaviors (`none`, `keys`, `looper`, `sequencer`) and the games
(`pong`, `blockout`) shape their own events and fire no `stable` triggers. Scan: each tile under
the scan line is compared with the tile under the line one step before at the same position along
it (a lane: the grid row of a column scan's section, the column of a row scan's), across the lap wrap
too; dark to dark fires nothing, and Hold fires for every behavior. A scanning layer's grid
changes play nothing on their own. A Sequencer page turn is read the same way: a run lit at the
end of one page and the start of the next goes on as one run.
A press plays live, at once, on the layer's `Tile On Inst` while Tile On is `note on`, else it
plays nothing: Keys at `immediate` quantize and the
Looper always, Keys at `step` while the transport is stopped or paused (a tap still waiting for
a step when Stop comes is dropped, so none sounds at the next Play, while a resync or an
accepted MIDI Start plays it on its first step), a grid sequencer or generative world with `Note Preview` (default on) on, a game
never, nor a press on a page that does not play (`Prepare`). Its key goes down at the press and up when the finger lets go, playing, paused or
stopped, whatever the tile shows. A finger-up goes only to the layer that took the press, so its
Looper or Keys lets the tile up and an overdub records the release, and never to a layer that
did not. A layer switch (Fn layer select or entering a layer's menu group), opening or switching a
Play page, or entering a grid assignment (trigger probability, sample, drum, MIDI Drum, Play FX or
fader tile maps) lets every held tile up at once on the layers that took it, as if the fingers
lifted, and the finger-up after it does nothing. A modal, a held Shift or Fn, or Shift param
mod leaves held tiles to their finger-ups, as do a Play FX, XY or fader tile held on a Play
page across a page switch. A live key keeps the
layer's pitch mapping, Play Transpose, velocity and modulation and plays the Arp and its tile's
Delay Stamp Retrig over the rest of the step after the press while it is down, skipping the
Stays On and Tile Off menu rows and their Insts, the stamp's Delay and Trigger Prob (a closed trigger gate too; only a Tile On
that plays no note keeps it silent). The key-up drops its Retrig copies still to come,
lets its key go from the Arp pool and repeats nothing. Whatever else a press changes, a tile it darkened among them, and with Note
Preview off or a silent Tile On (anything but `note on`) the press itself, a direct layer's next step plays as each changed tile's change
since before the press, so a tile that ends where it started plays no On or Off unless the step itself strikes it, as a
Looper step's recorded press does; a scanning layer plays only its line. A
step's or press's modulation lands after its notes, on every layer alike, and one that starts no
note moves no X/Y or Intensity Slot. Picking a behavior
sets Scan Mode and Note Preview as the behavior answers; see
[Link > Events and scanning](menu-tree/link.md#events-and-scanning).
On, Hold and Off and every live press carry their tile's intensity, 0..127, as its behavior shows
it when the event is made (96 where the behavior gives none), so no trigger kind carries an accent
of its own: the tile's intensity gives it one. A Hold repeat reads
the tile again at each step; an Arp turn and a Delay or Retrig copy keep the intensity of the
event they come from, and the Looper replays each press at the intensity it was played with. See [Link > Intensity](menu-tree/link.md#intensity).

Velocity: every note gets its velocity in one chain on every path, a step, a live press, a Delay
or Retrig copy and each Arp turn alike:

1. the event's intensity, scaled by the layer's Intensity `Amount` and moved by its `Offset`
   (`clamp(round(intensity x Amount / 100) + Offset, 0, 127)`) once, as the Note Mapping makes the
   event; at 0 the event starts no note and, as a MIDI note-on at velocity 0, ends its own tile's
   note on the layer when that tile has one sounding, else plays nothing. Every later step plays
   at least 1, so none of them makes or removes a 0;
2. the Intensity `Velocity` lane maps that level to the velocity (on, 0 to 127, by default, so the
   default intensity plays the base velocity 96; off, every event plays at 96);
3. an X or Y `Velocity` lane, where one is on, replaces it: the velocity from step 2 scales the
   lane's value against the base (lane x velocity / 96, at most 127), so at the base velocity the
   lane plays its value;
4. a Sampler or Drum pad level scales it (level x velocity / 127), a Base tile or any tile with
   the slot's Vel Levels off using its Base Vel as the level; a MIDI Inst. sends its
   `Velocity` and a MIDI Drum its tile's velocity in proportion to the base (Velocity x
   velocity / 96, at most 127, so from Velocity 96 up a tile at intensity 127 already sends 127), so
   the base velocity sends exactly that Velocity;
5. the `Vel Curve` and then the `Vel Scale` of the instrument that plays it shape it last.

An Arp turn runs the chain anew from its tile at each turn, from the level its event took, so
Intensity lanes, X/Y lanes, pad levels, Vel Scale, Vel Curve and Play Transpose edited while a key is
held play from the next turn.
A Notes In key's own velocity is the intensity of its press, on every slot, and goes through every
step above like a tile's; a finger's press has the intensity its behavior gives the tile. A key that a
layer's Intensity takes to 0 is a live press at 0, which plays
its tile's note-off only while that tile has a note sounding on the Tile On Inst, on a scanning layer
too, so it never ends another tile's note or a held key of the same pitch, and no later step plays
the press. There it takes the tile's key out of the layer's Arp and drops its waiting
Retrig copies, as a finger-up does; a note the tile's steps play on another instrument goes on to its
own note-off. With the default Intensity and no lane, pad level or Vel
Scale/Vel Curve, a MIDI slot sends its Velocity for a tile at 96.

Keys (instruments in either Note Mode):

- Sources only press and release keys. A layer (direct or scanning), Keys, Notes In, the Looper
  and an Arp send a note-on, which presses its instrument's key for the note as played, before
  Play Transpose, and a note-off, which releases that key. Once the event is sent, no tile, lane
  or layer is tied to the note. A source keeps only what it needs to make its events: the direct
  layer's previous grid, the scan's previous line and mono lane notes, the Arp's pools of keys
  down, and which fingers, keyboard keys and pedal hold each layer's tiles down.
- What a note-on sounds as is worked out when it sounds, not when its tile lights: an edit reaches
  the tile's own note on that step, a note waiting for its Delay, its Retrig copies and every Arp
  turn still to come.
- On Drum and Sampler slots a key is its pitch on one sound (the Sampler sample slot or Drum
  kit voice its pad has when the note-on sounds). Pads with different sounds are
  different keys and never cut each other; the same sound again strikes its key again. A note-off
  from a tile releases its pitch on what that tile's pad has; an empty pad releases nothing. Assigning a pad
  another sound, or clearing it, ends the keys held on its old one at once, and a finger or Notes In
  key still down on it has nothing left to let go; presses still waiting
  for a Delay play what the pad has when they land, nothing on an empty one.
- Each instrument keeps one table of its held keys with what each sounds as (internal voice, MIDI
  channel and note, or Sampler and Drum pad). A key on a `oneshot` instrument, a pitched Arp
  turn or one of a `hold` Sampler's pad, which play their Gate of the Arp Speed, and a Link MIDI Drum
  hit are never held down; a
  release that lands takes its own turn out of that layer's Arp pool, the tile's or, on a scan, that
  of the lane it comes from, and nobody else's; a live press keeps its own. On a One-Shot
  whose `Note Off` is `cut` it ends every sound that turn struck that still rings, on every pad it came
  to, but not one another struck on the same pad since. For keys never held down the table only
  remembers what they sound, so a note-off (with `Note Off` at `cut`) or a drain can still end
  that sound whenever it comes; a Link MIDI Drum hit at Gate `Off` sends no note-off of its own,
  so only a drain, Stop or Panic ends it. A note-off it ignores
  leaves the key there, so a later drain still ends a long sample whose tile already let go. A
  full table makes room by forgetting its oldest such key, whose sound plays on, before it lets
  go of a key held down. A press waiting for its Delay is held down if its instrument is `hold`
  when it lands. A key held down always ends at its note-off.
- A note-on for a held key strikes it again: a `hold` instrument ends the note and sounds it anew
  (on MIDI out a note-off, then the note-on), a `oneshot` instrument sounds it once more over the
  ringing one.
- A note-off releases every held key of its pitch on its instrument, from any source, so the
  first note-off ends it; only an Arp pool keeps every tile's and lane's key of one pitch
  apart. A note-off with no held key sends nothing, to the engine, MIDI out or a
  Send MIDI copy. With the instrument's `Note Off` at `cut` a note-off cuts a One-Shot note
  whenever it comes while the note sounds, its Send MIDI copy too; that note then sends no second note-off, and an earlier scheduled end never
  cuts a note struck again. A One-Shot strike of a key still held from before a Note Mode change
  ends that held sound first.
- Play Transpose changes only how later presses sound. A held key keeps sounding as it started,
  and the note-off of the note as played ends exactly that key, whatever the transpose is now.
- Two keys that sound alike share one voice: with C4 held, an A#3 pressed under +2 also sounds
  C4 and strikes it again, and so do two keys clamped to 127. The first note-off of either ends
  the sound, and the other key is then no longer held. MIDI out and Send MIDI copies follow the
  same rule, one note per channel and pitch. A MIDI Inst strike on a key a held internal note's
  Send MIDI copy sounds ends that copy first, with a note-off, and takes the key over, so the
  internal note's release sends no second note-off.
  A live strike never goes out before a sequenced note-on of its channel and pitch still waiting
  for its time, whether that is a Send MIDI copy or a MIDI Inst note, so it takes the key over
  after it and its own end never silences a later held note. Nor does a sequenced strike or
  release, a stall's catch-up included, go out before the other one's strike sent ahead of it on
  that channel and pitch, so whatever ends the key always comes after the note it ends.
- Nothing releases a key implicitly: a key no note-off reaches keeps sounding. The default On =
  `note on` and Off = `note off` covers the usual case. An Off mapped to `none` or to another
  instrument, a note-off the layer's Trigger Prob. drops with `Always Note Off` off, or Tile
  Stays On playing a `hold` instrument with no note-off on that pitch, leaves the
  note sounding, and a key in a running Arp striking on any instrument, until a release, a mapping
  change or a drain ends it; Stays On on a `hold`
  instrument strikes its note again at every step.
- A change to how a layer maps tiles to pitches (Root, Scale, 1st Note, Low/High Note, X/Y Steps,
  Range, or a modulation of one) that moves its pitches releases every key held on the instruments
  its note-on menu rows play, whoever pressed it, at the layer's next step or event,
  before the layer steps, so a scan's lit run sounds again at the new pitch on that same step. A change that moves
  nothing, such as a modulation landing on the same Root or a Root change on the chromatic set,
  releases nothing. On a layer whose Arp is on and that maps through its Scale before and after,
  the move releases what sounds but keeps the Arp going: its pools and the tiles fingers and
  Notes In keys hold stay down, each tile's key moving to the pitch its tile plays now (with its
  finger's release and its mono lane's last note), so the next turns play the new scale and the
  tile's Off, finger-up or key-up still lets it go. Another layer's
  live key held without an Arp on those instruments keeps sounding.
- Drains: a behavior change and any change to where a layer's presses and releases go (Tile On,
  Stays On, Tile Off or one of their Insts, which only the menu sets and no binding takes; Scan Mode on or off, Scan Axis,
  Sections, Mapping while Sections is above 1, Lanes, the Arp turning on or off and the trigger gate closing, from the menu or a
  binding) release every key on the
  instruments the layer's note-on menu rows played before the change, empty its Arp
  pools, drop its queued presses and forget its live keys, mono lanes and scan line. A drain from an edit lands at once; a drain
  that an X/Y binding makes from a step or press, on its own layer or another, lands at the
  drained layer's next step or event (on the next clock pulse if that layer is paused but still has
  notes sounding), so the notes of the step or press that moved the setting
  end too. A Scan Dir change moves only the scan line and is no drain. A behavior pick also sets Scan Dir forward. Panic, a patch load (the patch that
  already plays included) and Stop release every key, drop every queued note and forget every
  live key, so a finger still down ends nothing when it lets go; Pause, Play from Stopped, an
  external Start and a resync do the same but keep the live keys still down. Pausing the part that plays the layer's notes (the scan line while it scans, otherwise the behavior), Pause Layer,
  Restart Layer, Restart Behavior and a setting that restarts the world end only the notes their own layer played, and keep
  live keys too, but on a layer that scans, a world that starts over ends none, as the scan line plays on over it (Launch's Restart Layer, and Build's while stopped,
  start the line over too and do end them); a pitch two layers share on one instrument is the last one's to strike it, on one step the loudest one's. A note-off still
  waiting for its tile's Delay Stamp lands with the drain, and a drain ends every sound, whatever the
  instrument's Note Off says, except that one keeping the live keys sends plain note-offs, so a
  One-Shot whose Note Off is `ignore` plays out. Changing an instrument's type, resetting it or changing its MIDI
  route, from the menu or a binding alike, releases its keys, from any source, and drains every
  layer whose note-on menu rows play it, so no queued press sounds the old instrument and
  a scan strikes its lit tiles again on the new one; from a step's modulation the keys end with
  those drains, at the layers' next step or event; muting a MIDI slot in Play Mix releases its MIDI keys. Panic,
  a patch load and Stop empty every Arp pool; Pause and Play from Stopped keep the live keys in theirs.
- Within one layer step every release of a key plays before any press of it, whatever layer,
  source or Delay produced them, and the layers sound in layer order, whichever layer is
  selected. After scheduling, presses of one key, or of one sound, that land on one step merge
  into the loudest, whole and in its place (with its tile's lane values), and the first of equals
  in layer order wins. Hits of one Drum or Sampler pad merge when they play one sound at one
  pitch, but on a Drum two layers hitting one pad both sound; two pads with one sound both
  sound, unless they are one key of a `hold` Sampler (one note, one sample), held or an Arp turn's as on
  a Synth, and MIDI Drum
  pads merge when they send one note. Note-ons and note-offs are plain
  events: each plays on its own when its tile's Delay Stamp is up, no note-off is aimed at an
  earlier note-on, and any note-off of a key ends whatever holds that key, whoever struck it. A
  note-off that nothing holds is a harmless no-op. A tile plays like a key: while it is down its
  Retrig copies play and its key is in its instrument's Arp pool, and its Off (on a scan, its
  lane's Off), when it lands after its own Delay, drops what the tile still has waiting in the
  step on the instrument the Off goes to, a delayed On and its Retrig copies, as a key-up cuts a
  live key's copies, and takes its key out of that instrument's pool; with the Arp on, a finger on
  that tile keeps its own key there and its own copies. An Off routed to another
  instrument leaves the On's instrument playing as if no Off came. The Arp decides only which
  keys play and how (Mode, Speed, Timing, Octaves, Gate).
- Every event a tile plays (On, Hold, Off) takes the Delay and Retrig of the Delay Stamp on its
  tile (on a scan, the tile under the line, so an Off follows the dark tile); a tile with no
  stamp plays at once. Delay and Retrig stay inside the layer's step
  (the scan step on a scanning layer). `Delay` is a
  fraction of the swung step: `0`, `1/8`, `1/6`, `1/4`, `1/3`, `3/8`, `1/2`, `5/8`, `2/3`, `3/4`,
  `5/6` or `7/8`. `Retrig` N (0..8, `Off` at 0) splits the rest of the step after the Delay into
  N+1 even hits, the event and N copies, each with the event's rolled probability and velocity.
  On the internal clock each hit sounds at its exact time, following tempo and swing; on an
  external clock, whose next pulse time is unknown, each plays on the first clock pulse at or
  after its exact time, as swing does there, but never on the next step's pulse: a hit that would
  snap onto it plays on the last pulse before the step instead, slightly early and in order,
  together with whatever else lands there (one hit per key, as at any one time). Under heavy
  swing two layers' step times can fall on one external clock, so a note one layer strikes and
  another layer's step releases on the shared key (same slot and pitch) starts and ends at that
  clock; on the internal clock it sounds until the later step time. A read of
  several clock pulses at once, as a late catch-up or a batched external clock read brings,
  plays each pulse in turn as it would alone. On the internal clock each hit sounds in its own
  tick at its place among the step times, and one on a step's time with that step, whichever
  layer it comes from. A hit that snaps onto the pulse its
  event plays on, as swing can crowd several warped pulses into one, sounds with the event as one
  hit, its release before any press there, so it never ends a note that starts on that pulse.
  When no clock pulse falls between the pulse an event plays on and the next step's, as on a
  1-pulse step, the event plays at once with no Delay and no Retrig copies. An event a press
  routes between steps takes the rest of the step from the press's own place, its hits evenly
  split from there. A hit that
  falls in the pulse already sent is never queued to land late: the event's own hit there, after
  its Delay, plays at once, and a copy there sounds with it as one hit, so it goes; later copies
  keep their places.
  Everything a tile plays lands before the layer's next step, so an earlier tile never plays after a
  later one; what is still waiting when a Step Rate or Scan Unit change brings the next step sooner
  goes at that step, its releases played and its presses dropped. While the transport is not
  playing, or before an external clock's first pulse after Start, an event plays at once with no
  copies. A live key (Keys at immediate Quantize, Note Preview, the Looper, a Notes In key) takes no
  Delay; its press plays at once and the Retrig of its tile's stamp splits the rest of the step from
  the press, its copies in the pulse already sent dropped, until its key-up or the layer's next
  step.
- On a Sampler a note-off ends the samples of its pitch, whatever tile picked them; on a `hold`
  Sampler a second tile on a held pitch strikes the key again with its own sample. Every One-Shot
  instrument's `Note Off` (default `ignore`, hidden in Note Mode `hold`) decides whether a note-off
  from any source ends its note early: `cut` ends it (the sample stops, the Drum hit fades through
  the kit's 30 ms release, a pitched note ends), `ignore` lets it play out. A Drum tile's
  release ends only its own pad's hit. A Send MIDI copy of a hit keeps its fixed 100 ms note and
  note-off either way. An Arp passes a Drum's or `oneshot` Sampler's tile release on, so it still ends.
- A One-Shot Drum or Sampler plays its sample in full. A One-Shot Synth, FM, Plucked or MIDI Inst.
  holds each note for its `Gate`, as if its key were held that long: the amp envelope runs attack,
  decay and sustain, then its release at the end of the Gate (MIDI out sends the note-off then).
  `Gate Mode` `ms` (default) uses `Gate`, 10..2000 ms, default 150; `note` uses `Gate Note`,
  `1/32T`..`1/1`, default `1/16`, taken from the tempo (under external sync the incoming clock's measured tempo) when the note
  lands, as the slot is then: a note still waiting for its tile's Delay Stamp when the slot turns
  `oneshot` takes the Gate, and one waiting when it turns `hold` holds until its release. The
  three menu rows show only in Note Mode `oneshot`, with only the menu row their mode uses. A MIDI Drum
  has its own three Gate menu rows, alike in every way. `Off` (0, one step below 10 ms) is offered
  only where notes end on their own: on Synth, FM and Plucked, whose voice fades or is stolen, and
  on the MIDI Drum, whose hit is the drum box's own. A MIDI Inst. Gate starts at 10 ms, since its
  note would hang until Panic, and a saved `Off` there (a slot switched from Synth, say) plays
  10 ms. A pitched Arp turn, or one of a `hold` Sampler's pad, plays its Gate of the Arp Speed. A live press plays a One-Shot slot the same way, its release a note-off that ends
  the note early only with `Note Off` at `cut`.
- `Glide` (Synth, FM, Plucked, Sampler; `instruments.N.glide`, Time 0..2000 ms, default 0 = off,
  Mode `always` | `legato`, default `always`) slides each new note's pitch in from the slot's
  previous chord, linearly in semitones over Time. The engine groups the chords: notes of the slot
  that start on the same audio frame are one chord, so a step's chord, an Arp turn, a Delay copy, a
  Looper replay, a live press and a Notes In key all glide alike, each from whatever the slot
  played last. A chord's notes take the previous chord's notes in pitch order, lowest from lowest;
  notes past the previous chord's count, and a single note, slide from the nearest previous
  pitch. A hand-played Notes In chord reaches the engine a few ms apart, so its notes glide one
  after another, each from the note before. Two rare timings split or merge chords the same
  way: a step whose notes reach the audio thread late, across two blocks, plays as two chords,
  and notes of different pulses pushed to the end of a Stop's cut start on one frame and glide
  as one chord. `legato` glides only a chord that starts while another note of the slot is still
  held (Hold mode or a Gate still open; a note-off on the new chord's own frame counts as
  released); `always` glides from the previous chord even after it ended. The slot remembers its
  chords while Time is 0 too, so turning Glide on slides from the last notes played. Stop, Panic,
  a patch load and a change of the slot's Type forget the previous chord. A Sampler glides by its
  hits' tile pitch. `Unison` (Synth, FM, Plucked; `instruments.N.unison`, Voices 1..4, default 1
  = off, Detune 0..50 c, default 12) sounds each note as Voices copies spaced evenly over Detune
  cents, centered on the note, each at `1/sqrt(Voices)` of the note's level so the stack plays
  about as loud as one note. Synth and FM copies start at their own oscillator phases, picked for
  Detune 0, where the copies never drift apart: 3 or 4 copies of a sine, saw, square, triangle
  or default FM note stay within 1 dB of one note with none of the first 8 harmonics more than
  3 dB down; 2 copies start nearly together and play up to 3 dB louder, since any pair of phases
  that keeps a sine within 1 dB cuts its second harmonic by more than 8 dB. Plucked
  copies from their own pluck noise (the same on every render). All copies sit at the slot's pan:
  bus effects are mono, so a Chorus adds no width: only Delay's Spread widens, and Auto Pan moves the sound. The copies are voices of the slot's Max Voices
  and of CPU Guard's budget: at 4 Voices two notes fill a slot at the default 8 Max Voices, and a
  bigger chord steals older notes as any note does. A steal takes all of a note's copies together, and a note
  sounds all its copies or none (with CPU Guard off, a note that cannot fit every copy is
  dropped). Vibrato, Glide and Bend move every copy. Glide Time 0 and Voices 1 leave the slot
  sounding exactly as without them.
- `Max Voices` (Synth, FM, Plucked, Drum, Sampler; `instruments.N.maxVoices`, 1..64, default 8,
  saved with the patch) is the most voices the slot sounds at once, Unison copies included, in
  every CPU Guard mode: 8 plays a grid row of tiles, 64 the whole grid, 1 plays mono. A note past it
  fades the slot's quietest voice (all of a note's copies together); lowering it, from the menu or
  a binding (a stepped target), fades the excess at once. A note's Unison copies always fit: the
  limit is never below the copies of the note being placed or of the largest note still sounding,
  so 1 stays mono, each new note with all its copies taking over from the last. It is the
  first of two layers of limits: a voice then also has to fit CPU Guard's device budget (System > Audio), and the
  engine's 256-voice pools are the last limit. Choosing CPU Guard `Off` opens `Confirm Off`
  first ([System confirmations](menu-tree/system.md#confirmations)).
- The runtime still passes a note-off to the engine and MIDI out only while its note sounds on
  that lane (held, or inside its Gate), so a note-off after a One-Shot note ended on its own sends
  nothing either. A re-strike
  of a sounding MIDI note sends that note-off first, then the new note-on.
- In `Scanning > Lanes: poly` (the default) each scanned tile plays its own mapped pitch, and an
  Off releases the key of the dark tile the line reaches; with X or Y Steps along the scan lane
  notes stack and may keep sounding, as intended. In `mono` each lane remembers the pitch and tile
  of its last note per instrument: a note-on from the lane ends that note first and replaces it,
  and the lane's note-off ends that note on its own sample pad. See [Link > Scanning](menu-tree/link.md#events-and-scanning) for what
  each scan setting change releases; a CC, Aux or Fader change acts exactly as the menu edit.
- An Off acts only on its own Tile Off Inst, so a Stays Inst note ends when Tile Off Inst
  names the same instrument.
- A layer's Arp keeps one pool per instrument of the keys down right now (its tiles from On to
  Off, and the tiles fingers and Notes In keys hold) and plays them one turn at a time in Mode order every
  Arp Speed, Synced on the layer's warped clock or Free from the first key, at the clock's tempo
  while stopped or paused (the same tempo as everything timed in notes: the measured master
  under external sync, else the set BPM with any BPM LFO), where a tempo change plays the rest of
  the waiting turn at the new tempo under the `Retiming` rule, as the warped clock does. Pause
  ends the tiles' keys like a note-off, so only live and Notes In keys arpeggiate through it: a
  pool held through Pause plays its next turn when it was due rather than at once, and after
  Resume a Speed after its last paused turn, Synced at its next turn counted from Play at or after that. Keys joining or leaving keep the pattern's place, a joining key playing in the current pass when its place is still ahead, else in the next pass (on Up, Down, Bounce and Octave Spread ahead of the note played last in the pattern's direction, even when that note's key has left since, that note pressed again not being ahead of itself, and on Bounce once it played its top only on the way down; after a Mode or Octaves change, until the next turn, and on Outside In, Rotating and Random when its place in the new pattern comes after the note due next or right before it with only other new keys between; on Strum, which plays keys in the order they went down, always; a pass that just played its last note takes a joining key the same way, so a key that sorts past the note played follows it at once and one behind it waits for the next pass, which starts from the beginning); an empty
  pool starts it again. A key that no Off reaches stays in the pool until Stop, a drain, a patch load, Restart
  Layer of its layer (while it scans only the one on the Launch page, or Build's while stopped) or a Reset of its instrument, as a held note that no Off reaches sounds
  on. Every tile down, or on a scan every lane, is a turn of its own, by note and then by what holds
  it, whatever its pad has on it. An edit
  that does not drain the layer plays from the next turn: see
  [Link > Arp](menu-tree/link.md#arp).
- So on a scanning layer whose pitch stays put along the lane, lit steps in a row play one long
  note from On to Off, and the next lap plays the same notes again. Instruments of either Note Mode play only what the mappings say:
  any kind mapped to `note on` sounds, so a `oneshot` instrument sounds every lit step only with
  Hold mapped to `note on`, each hit lasting its instrument's `Gate`, or its whole sample on a Drum
  or Sampler.
