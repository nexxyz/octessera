# Link Menu Tree

Part of the authoritative menu/control spec; see [`../menu-tree-spec.md`](../menu-tree-spec.md) for
the index and notation. Link turns what a layer's world does into notes: which events reach which
instrument, when, at what pitch, and how the grid position bends other parameters.

## Tree

```
Link
├── L1: <label> (group)                           ← one group per layer; entering it makes that layer active
│   ├── Scanning (group)
│   │   ├── Scan Mode: [none | scanning]          ← the menu rows below show only while scanning
│   │   ├── Scan Axis: [rows | columns]           ← columns: a column moving left to right; rows: a grid row moving bottom to top
│   │   ├── Scan Unit: [1/32T | 1/32 | 1/16T | 1/16 | 1/8T | 1/8 | 1/4T | 1/4 | 1/2T | 1/2 | 1/1T | 1/1]  default 1/8
│   │   ├── Scan Dir: [forward | reverse | ping-pong]  default forward; stored as `ping_pong`
│   │   ├── Sections: [1 | 2 | 4 | 8]
│   │   ├── Mapping: [continue | repeat]          ← while Sections is above 1; default continue
│   │   └── Lanes: [poly | mono]                  default poly
│   ├── Events (group)
│   │   ├── Note Preview: [on | off]              default on; a behavior pick sets it from the behavior's play style
│   │   ├── Tile On Inst / Tile On                ← activate; also what presses and MIDI keys play
│   │   ├── Stays Inst / Stays On                 ← stable
│   │   └── Tile Off Inst / Tile Off              ← deactivate
│   │       (Inst: [none | I1: <name> .. I8: <name>]; the other: [none | note on | note off], hidden while its own Inst is none)
│   ├── Trigger Prob. (group)
│   │   ├── Mode: [0% | custom | 100%]           default 100%; stored as zero, custom, full
│   │   ├── Low Prob: [0..100] step 1             ← while Mode is custom; default 25
│   │   ├── High Prob: [0..100] step 1            ← while Mode is custom; default 75
│   │   ├── Always Note Off: [on | off]           default on: note-offs pass probability and the Trigger Gate; off, they roll like any other trigger, on every instrument, so a Hold note or an Arp key can play on
│   │   └── Assign (action)
│   ├── Delay Stamps (group)
│   │   ├── Stamp 1  d<delay> r<retrig> (group)  ← the menu row shows the stamp's values
│   │   │   ├── Delay: [0 | 1/8 | 1/6 | 1/4 | 1/3 | 3/8 | 1/2 | 5/8 | 2/3 | 3/4 | 5/6 | 7/8]  default 0; of the swung step
│   │   │   └── Retrig: [0..8] step 1             default 0 (Off); splits the rest of the step into even hits
│   │   ├── Stamp 2 .. Stamp 4 (group)
│   │   └── Assign (action)
│   ├── Note Mapping (group)
│   │   ├── Mode: [Scale | Stamp]                 default Scale; stored as scale, stamp; not bindable; Scale shows Scale..Out of Range, Stamp Tile Note..Assign, then Scale and Root while a Custom Arp reads them (Degrees layer key both, note key Scale)
│   │   ├── Scale: <compact> (picker, bindable enum) default Major Pentatonic; Main opens the foldered selector
│   │   │   ├── Scales (group)                    ← `..` first, then: Chromatic | Major | Natural Minor | Harmonic Minor | Dorian | Mixolydian
│   │   │   ├── Chord Tones (group)               ← `..` first, then: Major Triad | Minor Triad | Diminished Triad | Sus 2 | Sus 4 | Major 7 | Dominant 7 | Minor 7 | Major 9 | Dominant 9
│   │   │   ├── Pentatonic (group)                ← `..` first, then: Major Pentatonic | Minor Pentatonic | Suspended Penta | Hirajoshi-like | In Sen-like | Iwato-like
│   │   │   └── Symmetric (group)                 ← `..` first, then: Whole Tone | Octatonic H-W | Octatonic W-H
│   │   ├── Root: [C | C# | D | D# | E | F | F# | G | G# | A | A# | B]  default D
│   │   ├── 1st Note: [0..127] step 1             default 60
│   │   ├── X Steps: [Off, -16..16] step 1        default Off (0); notes of the set per tile to the right
│   │   ├── Y Steps: [Off, -16..16] step 1        default 1; notes of the set per tile up
│   │   ├── Low Note: [0..127] step 1             default 36; shown as note name + MIDI number, e.g. C2 (36)
│   │   ├── High Note: [0..127] step 1            default 74
│   │   ├── Out of Range: [clamp | wrap]          default clamp
│   │   ├── Tile Note: [0..127] step 1            default 60, shown as C4 (60); not bindable
│   │   └── Assign (action)
│   ├── X Axis (group)
│   │   ├── Velocity (group)                      ← default From 1, To 127
│   │   ├── Filter Cutoff (group)                 ← default From 20, To 127
│   │   ├── Filter Res (group)                    ← default From 10, To 90
│   │   ├── Bend (group)                          ← default From 32, To 96 (64 is no bend)
│   │   │   (each lane: Enabled [on | off] default off; while enabled: From [0..127], To [0..127], Grid Offs [-7..7], Curve [linear | curve])
│   │   ├── Slot 1: <target | (none)> (picker)    ← parameter picker with Range Min/Range Max for numeric bindings
│   │   ├── Slot 1 Invert: [on | off]             ← while Slot 1 has a target
│   │   ├── Slot 2: <target | (none)> (picker)
│   │   └── Slot 2 Invert: [on | off]             ← while Slot 2 has a target
│   ├── Y Axis (group)                            ← same structure; picker targets param:N:y:slot, config keys y.*
│   ├── Intensity (group)                         ← config keys intensity.*
│   │   ├── Amount: [0..200] step 1 %             default 100; scales each event's intensity
│   │   ├── Offset: [-127..127] step 1            default 0; added after Amount
│   │   ├── Velocity (group)                      ← default on, From 0, To 127
│   │   ├── Filter Cutoff (group)                 ← default From 20, To 127
│   │   ├── Filter Res (group)                    ← default From 10, To 90
│   │   ├── Bend (group)                          ← default From 32, To 96 (64 is no bend)
│   │   │   (each lane: Enabled [on | off], default off but Velocity's; while enabled: From [0..127], To [0..127], Curve [linear | curve])
│   │   ├── Slot 1: <target | (none)> (picker)    ← picker target param:N:intensity:slot
│   │   ├── Slot 1 Invert: [on | off]             ← while Slot 1 has a target
│   │   ├── Slot 2: <target | (none)> (picker)
│   │   └── Slot 2 Invert: [on | off]             ← while Slot 2 has a target
│   ├── Pitch Wheel (group)                       ← the keyboard on this layer's channel; config keys pitchWheel.*
│   │   ├── Velocity (group)                      ← default From 1, To 127
│   │   ├── Filter Cutoff (group)                 ← default From 20, To 127
│   │   ├── Filter Res (group)                    ← default From 10, To 90
│   │   ├── Bend (group)                          ← default on, From 0, To 127 (64 is no bend)
│   │   │   (each lane: Enabled [on | off], default off but Bend's; while enabled: From [0..127], To [0..127], Curve [linear | curve])
│   │   ├── Slot 1: <target | (none)> (picker)    ← picker target param:N:pitchWheel:slot
│   │   ├── Slot 1 Invert: [on | off]             ← while Slot 1 has a target
│   │   ├── Slot 2: <target | (none)> (picker)
│   │   └── Slot 2 Invert: [on | off]             ← while Slot 2 has a target
│   ├── Mod Wheel (group)                         ← same structure for CC 1; every lane default off, Bend From 32, To 96; config keys modWheel.*
│   ├── Pressure (group)                          ← same as Mod Wheel for channel pressure; config keys pressure.*
│   ├── Arp (group)
│   │   ├── Mode: [none | direct | up | down | bounce | outside in | rotating | random | octave spread | chord strike | strum | custom]  default none; stored with `_`
│   │   ├── Speed: [1/64 | 1/32T | 1/32 | 1/16T | 1/16 | 1/8T | 1/8 | 1/4T | 1/4 | 1/2T | 1/2 | 1/1T | 1/1]  ← this and the arp menu rows below hide while Mode is none; default 1/16
│   │   ├── Timing: [synced | free]               default synced
│   │   ├── Gate: [1..100] step 1               default 80
│   │   ├── Octaves: [0..3] step 1                ← while Mode is not custom; default 0
│   │   └── Pattern (group)                       ← while Mode is custom
│   │       ├── Assign (action)                   ← the pattern on the grid (see Arp)
│   │       ├── Degrees: [chromatic | layer key | note key]  default layer key; stored `layer_key`, `note_key`
│   │       ├── Direction: [forward | backward | ping-pong]  default forward; stored as `ping_pong`
│   │       └── Length: [1..8] step 1             default 8
│   └── Seeded: [on | off]                        default off
├── L2: <label> (group)
├── ...                                           ← layerCount groups in total
├── BPM: [40..240] step 1  default 120; under external sync `120bpm (98)`, with the incoming tempo
├── Swing A: [1..7] step 1  default 4
├── Swing B: [1..7] step 1  default 4
└── Mappings (group)                              ← patch-wide, not one layer's
    ├── Aux Mappings (group)
    │   ├── Aux 1 (group)
    │   │   ├── Turn: <target | (none)> (picker)     ← parameter picker; no Range Min/Range Max menu rows
    │   │   ├── Click: <action | (none)> (picker)    ← click action picker
    │   │   ├── S+Turn: <target | (none)> (picker)   ← shifted bank
    │   │   └── S+Click: <action | (none)> (picker)  ← shifted bank
    │   ├── Aux 2 (group)
    │   └── Aux 3 (group)
    ├── LFOs (group)                                  ← exactly eight global slots
    │   ├── LFO1 (group)
    │   │   ├── Target: <target | (none)> (picker)    ← numeric, live-safe targets only
    │   │   ├── Enabled: [on | off]                   default off
    │   │   ├── Period: [1/32T | 1/32 | 1/16T | 1/16 | 1/8T | 1/8 | 1/4T | 1/4 | 1/2T | 1/2 | 1/1T | 1/1 | 2/1T | 2/1 | 4/1T | 4/1 | 8/1T | 8/1]  ← while Enabled; default 1/1
    │   │   └── Depth: [0..100] step 1              ← while Enabled; default 100
    │   └── LFO2 .. LFO8 (group)
    └── MIDI CC In (group)                            ← exactly eight slots, saved with the patch
        ├── CC1 (group)
        │   ├── CC: [0..122, PB, AT] step 1           default 1 (CC2 listens to 2, .. CC8 to 8); 120, 121 and 123..127 are skipped
        │   ├── Channel: [any | 1 .. 16]              default any
        │   ├── Learn !                               ← next incoming CC sets CC and Channel
        │   ├── Target: <target | (none)> (picker)    ← parameter picker with Range Min/Range Max
        │   └── Invert: [on | off]                    ← while Target is set; default off
        └── CC2 .. CC8 (group)
```

The flat `Scale` IDs used for binding and modulation are, in order: `chromatic`, `major`,
`natural_minor`, `harmonic_minor`, `dorian`, `mixolydian`, `major_triad`, `minor_triad`,
`diminished_triad`, `suspended_second`, `suspended_fourth`, `major_seventh`, `dominant_seventh`,
`minor_seventh`, `major_ninth`, `dominant_ninth`, `major_pentatonic`, `minor_pentatonic`,
`suspended_pentatonic`, `hirajoshi_like`, `in_sen_like`, `iwato_like`, `whole_tone`,
`octatonic_half_whole`, `octatonic_whole_half`.

## Transport and timing

- Swing is the global ratio `Swing A : Swing B` of each beat's on-beat eighth to its offbeat
  eighth. Equal values (`4:4`, also `2:2`, `3:3`) are straight. `5:3` puts the offbeat at 5/8 of
  the beat, `4:5` at 4/9. Layer steps and scans run on this warped clock, and a step that falls
  between two 24 PPQN pulses is sent with the earlier pulse plus its exact offset, so the engine
  and MIDI sender place it on time rather than on the pulse grid. Under external sync the next
  pulse time is unknown, so a swung step lands on the nearest incoming MIDI clock pulse at or after
  its exact time. External MIDI clock out stays straight; the beat and bar boundaries never move.
- While `Sync` is `external` and a clock comes in, the BPM menu row shows the tempo it brings in
  brackets after the set one, `120bpm (98)`: the measured tempo as a whole BPM, from the first
  timed beat on. It changes only when the whole BPM does and goes 250 ms after the last clock. The
  number replaces the menu row's bar while it shows.
- BPM and Swing are modulation targets (layer X/Y, Play XY, MIDI CC In, LFOs, Faders); see
  [Modulation](../menu-and-controls-spec.md#modulation).
- A swing change, from the menu, the Tempo page or a modulation source, takes effect at the next
  beat: the running beat finishes on the ratio it started with, so a change in the middle of a
  beat never doubles or drops a step.
- Musical timing selectors use the 24 PPQN vocabulary `1/32T`, `1/32`, `1/16T`, `1/16`, `1/8T`,
  `1/8`, `1/4T`, `1/4`, `1/2T`, `1/2`, `1/1T`, `1/1`. Straight `1/64` is left out because it would
  be 1.5 pulses at 24 PPQN; triplet values are exact. Invalid labels show the canonical `1/8`
  (12-pulse) default in selectors; delay metadata still normalizes invalid labels to the nearest
  note derived from `timeMs`.

## Events and scanning

- The layer's own steps, direct or scanned, always play through the Tile On, Stays On and
  Tile Off menu rows (On, Hold and Off below); no switch gates them, only the menu rows decide. A
  Hold event fires at each behavior step for a tile that stays lit; play and game behaviors send none while the grid plays, but a scanning layer
  fires Hold for every behavior. How note-ons press and note-offs release an instrument's keys
  is defined under [Trigger types](../menu-and-controls-spec.md#trigger-types). On, Hold and Off
  and every live press carry the tile's intensity, which the behavior gives each tile (96 where
  it gives none), and the layer's [Intensity](#intensity) turns it into velocity.
- A layer plays its instruments on two avenues. The event avenue is the layer's own steps
  through the Tile On, Stays On and Tile Off menu rows above. The live avenue is a press played at once: Keys at
  `immediate` quantize and the Looper play every press live, and with `Note Preview` on so does
  every grid sequencer and generative world (never a game). A live press puts its tile's key
  down on `Tile On Inst` while Tile On is `note on`, else it plays and modulates nothing, and its finger-up lets it up, playing or not, paused or stopped. It keeps
  the layer's Note Mapping, Play Transpose, velocity and X/Y modulation and a Sampler's or Drum's
  tile pads, and plays the Arp and its tile's Delay Stamp Retrig while the key is down; it skips
  the Stays On and Tile Off menu rows and their Insts, the stamp's Delay and Trigger Prob, a closed trigger gate included:
  only a Tile On that plays no note keeps a press silent. While the transport plays, the press sounds at
  once and its Retrig splits the rest of the layer's step from the press into even hits, the
  press and its copies, a copy that falls in the pulse already sent dropped; its key-up drops the
  copies still to come, lets its key go from the Arp pool and plays no Retrig of its own. A layer switch, a Play
  page or a grid assignment taking the grid lets a held tile's key up at once, and its finger-up
  then does nothing. A behavior may also play a
  tile live from its own step, down and up as it says, the same way; no shipped one does.
- `Note Preview` (`layers.N.link.notePreview`, saved with the patch, default on): on, a press on
  a grid sequencer or a generative world plays its tile live; whatever else the press changes on
  the grid (a Twinkle star it put out, say), and a tile the press darkened, plays at the next
  step on a direct layer, so a sounding tile pressed dark still ends through the Off menu row. Off, a
  press only changes the grid, and on a direct layer its next step plays what the press changed,
  so a press that turns a sounding tile off still ends its note. A behavior action (Clear Loop,
  Restart Layer) plays what it changed at the next step either way.
- Picking a behavior, from the menu or a binding, sets Scan Mode, Scan Dir and Note Preview from
  the behavior's play style: a grid sequencer (Sequencer, Euclid, Polyrhythm, Breaks, Clave,
  Groove, Contour, Cadence) scans with Scan Axis `columns`, the line moving left to right, Note
  Preview on (only a grid sequencer's pick sets Scan Axis); Keys, Looper and None, and the games
  Pong and Blockout, play directly with Note Preview off;
  every other behavior plays directly with Note Preview on. Scan Dir starts forward. A layer saved
  without Note Preview loads with what its behavior's pick would set. Scan Mode, Scan Axis, Scan
  Dir and Note Preview stay as edited until the next pick; a patch load, the Factory Patch
  included, keeps the saved values. The pick drains the layer like any change below.
- A scanning layer plays the same Tile On, Stays On and Tile Off menu rows, from its scan line instead of its grid's
  changes. Each tile under the scan line is compared with the tile under the line one step before
  at the same position along it, its lane (a grid row of a column scan's section, a column of a row
  scan's): dark to lit fires On, lit to lit Hold, lit to dark Off, dark to dark nothing. The
  comparison carries on across the lap wrap. A scan line with sections just walks through every
  section in turn, triggering events as the tile mapping defines them. With only On mapped a run
  of lit tiles sounds once; mapping Hold to `note on` as well sounds every lit step. A
  Sequencer page turn is read the same way: a run lit at the end of one page and the start of the
  next goes on as one run.
- `Mapping` (`layers.N.link.scanMapping`, saved with the patch, default `continue`, shown while
  scanning with Sections above 1) decides which tile's mapping a tile of a later section plays
  with. `continue`: its own. `repeat`: its matching tile's in the first section, the bottom one for
  `columns`, the left one for `rows`, as if that tile had fired: X/Y Steps, note stamps, Trigger
  Prob. tiles, Delay Stamps (Delay and Retrig), the X/Y Axis lanes and slots, and the pad a Drum,
  Sampler or MIDI Drum plays. The tile itself decides whether it is lit and its intensity, and the
  grid, the Assign pages included, shows and paints the real tiles. A press by hand on a scanning
  layer plays the same mapping. With four sections and tiles 1 to 8 along them, `continue` plays
  1 2, 3 4, 5 6, 7 8 and `repeat` 1 2 four times. A patch saved up to 0.10.0 had `X Restart` and `Y
  Restart` in Note Mapping, which only started the pitch over; it loads with the switch of its saved
  Scan Axis (Y for `columns`, X for `rows`) as the Mapping, On as `repeat`, so its stamps and pads
  repeat now too. A binding to that switch turns the Mapping; one to the other switch, which did
  nothing, goes.
- `Scan Dir` (`layers.N.link.scanDirection`, saved with the patch, default `forward`): `forward`
  runs the line through the first section, then the next; `reverse` runs the same steps backwards;
  `ping-pong` runs each section out and back before the next one: columns 1 to 8, then 8 to 1, so
  both ends play twice and a section takes 16 steps, twice as many as one way, which keeps it in
  time with a layer that runs one way. The second play of an end is a step like any other: a tile
  lit there was lit one step before, so it fires Stays On, as two lit tiles in a row do. With Stays
  On at `none` a Hold note sounds on through both steps; at `note on` the note sounds again.
- How a change comes in while playing: a new `Step Rate`, `Scan Mode`, `Scan Axis`, `Scan Unit`, `Scan Dir`,
  `Sections` or `Mapping`, from a menu row, an Aux, CC, fader or XY binding or a layer's X, Y or
  Intensity slot, takes effect at once and is heard from the next step, in time: the part it moves goes
  where it would be had it always run that way from its own start. For example, at Scan Unit 1/8 a `Scan
  Dir` turned to `reverse` on beat 2 goes on at the column a reversed line would play there. A setting turned
  back changes nothing, and an offset from a restart on Play's [Launch](play.md#launch) page stays.
  Only what is pressed for the moment waits for that page's `Launch At`: its tiles, those of the
  [Rate](play.md#rate) page, and a Sequencer page picked by hand from anywhere, `Prepare` going off with
  `Advance` `Off` included.
  - `Step Rate` and `Scan Unit` are two clocks, each with its own start: Play, or where a restart on the Launch
    page put it, moved along by its pauses. Step Rate alone moves the behavior: its world, a loop, a
    `Cycle`, an `Interval` and `Advance`. Scan Unit alone moves the line, which reads the tiles as they
    stand and compares them with those it read one step before.
    So a Life at Step Rate 1/1 under a scan at 1/8 plays one generation through the eight columns of a bar.
    Where both step at one time the behavior goes first, and the line reads the new tiles. Notes, with
    their Delay, Retrig and drains, go by the line's steps on a scanning layer, else by the behavior's; that
    is the layer's next step wherever something waits for it.
  - Every step of a part lands on a multiple of its step length from its start.
  - What a behavior counts of its own steps, the Looper's position, a pattern's `Cycle`, the
    Sequencer's `Advance` and the `Interval` of a world that spawns, keeps time as a scan line does. No scan setting
    moves it. A new `Step Rate` puts the count where it would be had the layer always had it: a loop of 32 steps, set
    from 1/8 to 1/16 at the end of its first bar, goes on from step 17. The world's tiles stay. With `Advance` on, the
    Sequencer goes to the page due; with it `Off` the page is the player's pick, which no
    speed turns. A page picked with `Advance` on plays until the next turn.
  - `Restart Layer` in Build and a behavior picked while playing act at once and join in time, so a loop or
    a pattern plays on from where it is in the bar and fresh Raindrops drop with it. A pick sets its own Scan
    Mode and Scan Dir (a grid sequencer also Scan Axis), and a page that waited goes with the behavior it was picked on.
  - Scan Mode switched on starts the line where it would be had it run since the start its clock keeps,
    and a press on the Launch page that waits for a part the layer no longer has comes to nothing.
  - On a paused layer an edit takes effect as if it had come when the layer stopped.
  - Stopped, every change acts at once and Play starts all of it from the top. How far a part is out of time is
    never saved.
- `Lanes` (`layers.N.link.scanLanes`, saved with the patch, default `poly`). In `poly` every
  scanned tile plays its own mapped pitch: an Off releases the key of the tile it fires on, so
  with X or Y Steps along the lane notes stack and may keep sounding, as intended. In `mono` each
  lane remembers the pitch and tile of the last note it played on each instrument, its only
  memory: a note-on from the lane first sends a note-off for that note, so the new note replaces
  it, and a note-off from the lane ends that note and its sample pad, not the pitch of the tile
  it fires on. A Hold instrument usually wants `mono`, because a poly Off carries the dark tile's
  pitch, which on a row scan with default Y Steps is not the held note's. A menu row of `none` does
  nothing either way. Direct layers are unchanged.
- A change to where the layer's presses and releases go, from the menu or a CC, Aux or Fader
  binding alike, drains the instruments the layer's note-on menu rows played before the
  change: Tile On, Stays On, Tile Off or one of their Insts (menu only; no binding takes them), Scan Mode on or off, Scan Axis, Sections, Mapping (while Sections is above 1), Lanes, the
  Arp turned on or off (Mode leaving or entering `none`) and the trigger gate closing. A drain
  releases every key on those instruments, drops the layer's queued presses (their releases still
  land), empties its Arp pools, forgets its live keys, so a finger let up later ends
  nothing struck since, and clears the mono lanes and the line's memory, so the next step
  compares with dark tiles. A drain that an X/Y binding makes from a step or press, on its
  own layer or another, lands at the drained layer's next step or event, so that step's notes end
  too. Scan Dir moves only the line and keeps every note;
  Scan Unit only changes the tempo. Every other edit, of the Arp included, keeps the notes and the
  Arp's pools going.
- `X Steps` and `Y Steps` (`layers.N.link.pitch.xSteps`, `.ySteps`, saved with the patch, default
  0 and 1) count notes of the set (scale degrees) per tile, not semitones; negative steps go down,
  and `Off` (0) leaves that axis out of the pitch. A patch saved
  before 0.9.0 kept these under each axis as Pitch Steps with an `Enabled` switch; it loads with
  them here, an axis whose switch was off at 0, and a binding on that switch with no target.
- Note Mapping `Mode` (`layers.N.link.pitch.mode`, saved with the patch, default `scale`): `scale`
  maps each tile through the menu rows above; `stamp` plays each tile's note stamp. Each mode shows only
  its own menu rows, and the layer keeps both sets of values. A stamp is a note 0..127;
  how hard it plays comes from the tile's [Intensity](#intensity), as in `scale`. A patch saved
  before 0.10.0 loads without the Tile Level and Vel Levels its stamps had, and a binding on a Vel
  Level with no target. A stamped tile's On, Hold and Off play its note exactly: Scale,
  Root, Low/High/1st Note, Out of Range and X/Y Steps do not apply; Play Transpose still
  moves the sound, and X/Y velocity, filter and Bend lanes still apply. An unstamped tile's events carry
  no pitch and go before routing: no note-on or note-off, nothing joins the Arp pool, no Delay
  Stamp copies; the behavior still sees the tile. A scan plays the stamp of the tile under the
  line, so a poly lane's Off releases the dark tile's own stamped note, and nothing when it is
  unstamped; a mono lane's Off still ends the lane's last note, from an unstamped dark tile too.
  Hint for poly lanes: stamp each lane whole with one note (Shift or Shift+Fn on Assign does a
  grid row or column at once); gaps or other notes inside a lane can leave a Hold or MIDI note
  sounding until the lane plays that note again, while mono lanes always end the lane's last
  note. Live presses play their tile's stamp, and nothing on an unstamped tile. A Notes In key
  presses the stamped tile whose note is nearest to its own.
  A stamp or clear that changes a tile's note, and a Mode switch, release the keys the layer's
  note-on instruments hold at its next step or press, as a scale change does.
- `Assign` (`Tile Note` is what it stamps, saved as `layers.N.link.pitch.tileStamp`)
  works like a Sampler's Assign: the toast reads `L<n>: press tiles to stamp`; a press stamps its
  tile, Shift + press its grid row and Shift+Fn + press its column, and a press whose tiles all hold
  exactly that stamp clears them. Toasts read `C4 (60)`, `row C4 (60)`, `col D#2 (39)`,
  `Cleared`, `Cleared row` or `Cleared col`. Back leaves. The 64 tile stamps save as
  `layers.N.link.pitch.noteStamps`, `null` for an unstamped tile; a patch saved before 0.9.0 loads
  in `scale` mode with no stamps.
- Delay Stamps: each layer has four stamps, each a Delay and a Retrig, and every tile carries one of
  them or none. Every event a tile plays (On, Hold and Off alike) takes its tile's stamp; an event
  that comes from no tile plays at once. Live play (Keys at immediate Quantize, the Looper, Note
  Preview and MIDI Notes In) never waits for a stamp's Delay: it plays at
  once and ratchets by its tile's stamp Retrig while the tile is held. On a scan an event takes the stamp of the tile under the line: the
  lit tile for On and Hold, the dark tile for Off; in mono lanes the lane's note-off waits for the
  dark tile's stamp, and the note-off a new note-on sends waits with that note-on.
- A patch saved by 0.8.15 loads with its On event's Delay and Retrig as stamp 1, painted on every
  tile when it delays or repeats at all; its Hold and Off Delay and Retrig are dropped, so a patch
  whose Off had a different Delay now uses the On's.
- Delay and Retrig stay inside the layer's step, which on a scanning layer is its scan step
  (`Scan Unit`). Delay is a fraction of the swung step (`layers.N.link.delayStamps.<n>.delay`,
  default `0`); Retrig N splits the rest of the step after the Delay into N+1 even hits: on a
  1/16 scan an On with Delay `1/2` and Retrig 1 sounds half and three quarters of a scan step
  after the line reaches the tile. Everything lands before the layer's next step; what still
  waits when a Step Rate or Scan Unit change brings that step sooner goes there, its releases
  played and its presses dropped. Trigger probability is rolled once before scheduling; copies
  never re-roll. While the transport is not playing, or before an external clock's first pulse
  after Start, an event plays at once with no copies. A stamp's Delay moves when a tile's key
  joins the Arp pool, and with the Arp on its Retrig gates the key in the pool (see Arp).
- Delay Stamps `Assign` paints the stamps as Trigger Prob. `Assign` paints probability: each
  press cycles the tile `none -> 1 -> 2 -> 3 -> 4 -> none`, Shift + press gives its grid row and Shift+Fn + press its
  column the pressed tile's next stamp, and Back leaves. A press toasts `Stamp 2`, `row Stamp 2` or
  `col Stamp 2`, and a clear `Cleared`, `Cleared row` or `Cleared col`. Changing a stamp or a tile's stamp only
  times later events; queued ones keep their time.
- A stamp's group menu row shows its values as `Stamp N  d<delay> r<retrig>`, the `r` part left out at
  Retrig 0 (`Stamp 1  d0`), and follows bindings: a bound stamp's label shows the value the
  binding sets, while its Delay and Retrig menu rows keep their base value like other bound menu rows.
- Within one layer step every release of a key plays before any press of it, whatever layer,
  source or Delay produced them, and the layers' events sound in layer order, whichever layer is
  selected: a tile going dark never silences a note another tile starts on the same step. After
  Delay/Retrig scheduling, the note-ons that sound on one step play one hit per instrument and
  key, or per sound (MIDI channel and note on MIDI out): the loudest wins whole and in its place,
  with its velocity, length, tile and its tile's lane values, and the first of equals in layer
  order wins a tie. A second note-off of the key finds nothing left to end. Every On and Off plays
  on its own once its Delay is up
  and no Off is aimed at an earlier On: any Off of a key ends whatever holds it. A tile plays like
  a key: its Off (a scan lane's Off on a scan), when it lands, drops the tile's delayed On and
  Retrig copies still waiting in the step on the Off's instrument and takes its key out of that
  instrument's Arp pool; an Off
  routed to another instrument leaves the On's instrument playing. A Retrig repeats held notes too,
  and repeats a note-off as well. On an external clock every hit plays on the first clock pulse
  at or after its time, except that one due in the last pulse before the next step plays on that
  last pulse, never on the step's own; one that snaps onto its event's own pulse sounds with it
  as one hit, its release before any press there; with no clock pulse between an event and the
  next step it plays at once with no Delay or copies.
- An Off acts only on its own Tile Off Inst: set it to the instrument Stays Inst or Tile On
  Inst plays to end those notes.
- Scanning lanes are defined in
  [Sectioned scanning](../menu-and-controls-spec.md#sectioned-scanning).

## Note mapping

- `Scale` is the bindable parent at `layers.N.link.pitch.scale`. Main enters its four folders on the
  one holding the active set; Main on a folder opens a `..`-first leaf list on the active set, and
  Back or Main on `..` goes up one level. The parent renders `Scale: <compact> >` with the set's compact name, so the menu row fits the OLED in
  both fonts.
- A set constrains the concrete notes in `Low Note..High Note` that match the set and `Root`. Sets
  do not emit simultaneous chords or choose inversions. Hirajoshi-like, In Sen-like, and Iwato-like
  are common Western 12-TET approximations of scales with varying forms.
  A range holding no note of the set plays the `Low Note` as it is.
- Mapping picks the set note nearest `1st Note` (lower note wins ties) and applies X/Y pitch steps
  before clamp/wrap. `wrap` wraps within that concrete note list, so wrapped notes stay in the set.
  Play Transpose applies downstream, to the sound only: the key is the note as mapped.
- A mapping change that moves the layer's pitches releases the keys held on the instruments its
  note-on menu rows play, at its next step or event, before the layer steps, so a scan's lit run sounds
  again at the new pitch on that step; a press or a Notes In key on the layer before that step
  takes the release first, so the step leaves the key down; see
  [Trigger types](../menu-and-controls-spec.md#trigger-types).

## X/Y axes

- `Slot 1` and `Slot 2` assign per-layer X/Y modulation targets through the shared parameter picker
  ([Parameter target pickers](../menu-and-controls-spec.md#parameter-target-pickers)). The same
  assignment is available from the grid with Shift held (see
  [Overlays and priority](../menu-and-controls-spec.md#overlays-and-priority)).
- A tile moves them when it starts a note, on a step, a scan and a live press alike: an event that
  starts none, such as one at [Intensity](#intensity) 0 or on a tile unstamped in Stamp mode,
  leaves them where they are.
- `Slot 1 Invert` and `Slot 2 Invert` are mapping targets for every other source; a mapped Invert
  takes effect at the slot's next tile.
- Lane behavior (pitch steps, velocity, CC74/CC71, curves, Grid Offs) is defined under
  [Modulation](../menu-and-controls-spec.md#modulation).

## Intensity

- Every event a layer makes (a step's On, Hold or Off, a scan crossing, a live press) carries its
  tile's intensity, 0..127, as the behavior shows it at that moment; a behavior that
  [gives its tiles none](build.md#tile-intensities) plays them all at 96. A Hold repeat
  reads the tile again at each step, an Arp turn
  and a Delay or Retrig copy keep the intensity of the event they come from, and a Notes In key
  presses its tile with its own velocity as the intensity, which the Looper that records it replays.
- `Amount` (`layers.N.link.intensity.amountPct`) and `Offset` (`.offset`) turn it into the
  layer's level, `clamp(round(intensity x Amount / 100) + Offset, 0, 127)`, once, when the layer's
  Note Mapping makes the event, before any lane reads it; the event keeps that level, its Arp
  turns and Delay or Retrig copies included. Both are mapping targets (not for an LFO), so an Aux, a fader or a CC
  knob can push a whole layer's accents live.
- A level of 0 works as a MIDI note-on at velocity 0 does: the event starts no note, and ends
  its own tile's note on that layer when that tile has one sounding, otherwise it plays nothing.
  So the note-off half is heard only where a tile strikes again while its note still sounds: a
  Hold repeat, a scan crossing a tile whose note still rings, a re-tapped tile. A silent tile
  never joins the Arp, and its release goes before the step's presses, so another tile's press of
  the same pitch still plays. A live press at 0 holds no key and, on a scanning layer too, plays
  its tile's note-off only while that tile has a note sounding on the Tile On Inst (dropping its
  waiting copies and Arp key there), so it never ends another tile's
  note or a finger's key of the same pitch, and no later step plays it.
  Note-offs pass as they always do, and every later stage plays at least 1.
- The `Velocity`, `Filter Cutoff`, `Filter Res` and `Bend` lanes map the level 0..127 onto
  `From`..`To` with a `Curve`, as an X/Y lane maps a tile's position, with no `Grid Offs`. The
  `Velocity` lane, on from 0 to 127 in every layer and in patches saved before it, gives the
  note its velocity, so a tile at 96 plays at the base velocity as before; off, every event plays
  at 96. An X/Y Velocity lane is scaled by it (see
  [Trigger types](../menu-and-controls-spec.md#trigger-types)). `Filter Cutoff`, `Filter Res`
  and `Bend` join the X and Y lanes of their kind: a tile sends the average of the lanes on,
  with the note-on only.
- `Slot 1` and `Slot 2` drive any mappable parameter from the level, as the X/Y Slots drive one
  from the tile's position (0 at the bottom of the target's range, 127 at the top, `Invert`
  flips it). Where the X/Y Slots follow the step's last event, the Intensity Slots follow its
  loudest, so an accented step wins; they have no grid overlay. Like the X/Y Slots
  they move only when a note starts, on a step or a live press. The keys of a chord on
  a MIDI keyboard come one by one, so its last one sets the Slot.

## Wheels

- `Pitch Wheel`, `Mod Wheel` (CC 1) and `Pressure` (channel pressure) of a keyboard on MIDI channel n
  move layer Ln, with `Notes In` on; poly pressure is ignored. Each has the lanes and Slots an axis
  has, with no `Grid Offs` and no grid overlay, on the value lanes' one rule: a lane says what a
  source moves, on every instrument the layer's events play a note on.
- The middle of a wheel plays the middle of `From` and `To` (rounded up, 64 of 0..127 and of 32..96),
  the lower half of its way runs from `From` to there and the upper half on to `To`. So 0..127 plays
  every position as it came, all 14 bits of a pitch bend included, and a pitch wheel let go bends
  nothing on any range around 64. `curve` starts slowly from where the wheel rests: `Pitch Wheel`
  squares its distance from the middle, both ways alike, so the middle stays the middle and a wheel let
  go bends nothing; `Mod Wheel` and `Pressure` square their position from the bottom.
- `Bend` acts at once, sounding notes included, and adds: to the bend a tile's X, Y and Intensity
  lanes hold, or the slot's own (`Bend` menu row, strip), and to other layers' wheels on the same
  instrument, up to the full Bend Range either way. For example, X bends a tile up by a quarter and
  the wheel by a half: the note sounds three quarters up. A MIDI Drum or an Off slot gets none.
- `Filter Cutoff` and `Filter Res` act at once too and join the average of the lanes on, with the X, Y
  and intensity of the tile the layer played last. Switching such a lane on or off, or turning its
  `From`, `To` or `Curve`, while the wheel is up is heard at once too, as on `Bend`. Every later note-on, Arp turn and Delay or Retrig copy
  carries that average with its own tile's place.
- `Velocity` counts from the next note-on, averages with X's and Y's, and Intensity > Velocity scales
  it as it does theirs.
- `Slot 1` and `Slot 2` follow the wheel as a CC In slot follows its CC, the same quarter-option
  step on an option or on/off target included.
- A wheel that has not moved yet leaves its lanes out. It rests, as if it had never moved, on Reset
  All Controllers (CC 121) on its channel, Notes In or MIDI Active off, another or a lost MIDI In,
  Panic and a patch load: bend and filter go back as when a lane switches off, a filter another lane
  still moves goes to that lane's value, and a Slot's target keeps the value it has. A lost MIDI In
  is an unplugged one or one whose Active Sensing ran out.
- Letting the wheel go is not that rest: once touched, it counts from where it springs to or lies.
  A `Pitch Wheel` let go adds the middle of `From` and `To` to the average of `Velocity`,
  `Filter Cutoff` and `Filter Res`, a `Mod Wheel` or `Pressure` at the bottom adds `From`. For
  example, `Mod Wheel > Velocity` alone from 0 plays the quietest notes once the wheel is back down. Stop and Pause leave the wheels where
  they are. A wheel's position is
  never saved, and moving one marks no change in the patch unless a Slot moves a setting.
- MIDI gear hears a wheel only as the pitch bend, CC 74 and CC 71 its lanes send, never as CC 1 or
  pressure. `Learn` takes a wheel's message first; a CC In slot on `PB`, `AT` or CC 1 hears it
  beside these lanes.

## LFOs

- `Link > Mappings > LFOs > LFO1..LFO8` is the global bank stored as `runtimeConfig.linkLfos`, exactly eight slots,
  independent of the active layer.
- Targets are additive, numeric, and live-safe; exclusive controls and every LFO configuration key
  are excluded. Instrument targets are Volume and Pan, the Synth oscillator levels, detunes and
  pulse widths, Gain, Cutoff and Res; FM Fine, Index, Vel to Index, Mod Shape, Mod Mix, Gain,
  Cutoff and Res; Plucked Gain, Decay, Brightness, Cutoff and Res; Drum Gain, Cutoff and Res; and
  Sampler Gain, Cutoff and Res.
  Those three are the Sampler menu rows the engine changes as a single live value: Cutoff and Res
  glide on sounding hits, and Gain is read when a hit starts, so each hit takes the LFO's value
  at that moment. Every internal slot's Vibrato Depth and Rate are LFO targets too; its Delay,
  Phase and Rate Note take whole steps, Rate Mode is a choice and Phase Lock a switch, and XY,
  faders, Aux and CC reach all its menu rows. Glide Time and Unison
  Detune are LFO targets as well; Unison Voices takes whole steps and Glide Mode is a choice, so
  XY, faders, Aux and CC reach them. Sampler Tune is a whole-semitone setting, so XY, layer axes
  and CC move it but LFOs do not. The envelopes, the filter envelope, Env Amount, Key Tracking and Vel Sens are not
  LFO targets either: XY, faders, Aux and CC add to them. Drum voice menu rows, Pick Pos, Pick Depth and
  the velocity levels take whole steps, one source at a time.
  `BPM`, `Swing A` and `Swing B` are LFO targets too: the LFO moves the tempo the clock runs at, and
  with it everything timed in notes, and the swing each next beat takes, while the menu rows and the save keep the set value
  ([Modulation](../menu-and-controls-spec.md#modulation)).
- `Depth` swings the target around its current value: at 100% the wave reaches half the
  target's range each way, clamped to the range. Claims are validated as described under
  [Modulation](../menu-and-controls-spec.md#modulation).
- Periods run from `1/32T` to `8/1` (eight bars, 768 pulses); `2/1T`, `4/1T` and `8/1T` are 128,
  256 and 512 pulses. Changing an LFO's period scales its phase to the new length, so the wave keeps
  its position in the cycle instead of jumping.
- `Enabled`, `Period` and `Depth` are mapping targets for Aux turns, Faders, MIDI CC In, XY and
  layer X/Y (never another LFO); the LFO takes a mapped change at its next step, and a mapped
  Enabled stays off while the LFO has no Target; switching it on from the menu row or the Play LFO
  page changes nothing and toasts `LFO1: No binding`.
- LFOs shorter than `1/8` would only get a few clock pulses per wave (`1/32T` is two, so a sine
  sampled on them is always zero). With the internal clock they also move between pulses, on a
  quarter-pulse grid, whenever the runtime wakes between two pulses (about every 8 ms on the
  boards, so two or three extra steps per pulse at 120 BPM). `1/32T` and `1/32` then swing
  instead of standing still, though a fast wave stays coarse. Under external MIDI clock they move
  once per incoming pulse.
- An LFO's phase keeps running while it is off, so switching it back on (from the menu or the LFO
  play page) picks the wave up where a never-switched-off LFO would be, in phrase with the music.
  While off it contributes nothing.
- Phase and live contributions are transient and never serialized. Playback-runtime sums live LFO
  deltas once per affected endpoint, clamps the result to the target's canonical range, and emits
  transient audio commands without changing the persistent config.

## MIDI CC In

- `Link > Mappings > MIDI CC In > CC1..CC8` is stored with the patch as `runtimeConfig.midiCcMappings`, exactly
  eight slots of `{ "cc": 0..129, "channel": 0..16, "target": <binding | null> }`. Channel `0` is
  `any`; the target binding carries `userMin`/`userMax` (Range Min/Max) and `invert`.
- Each slot is a modulation source after the LFOs. A Control Change whose number matches, on the
  slot's channel or any channel for `any`, sets the source to its share of the target's range
  (`1 - share` when inverted): `0` is the bottom, `64` exactly the middle, so a bipolar target
  reaches 0, and `127` the top. On an option or on/off target the CC keeps its option until it
  goes a quarter option past the middle to the next, so a knob resting on a boundary does not
  flicker. `CC` 128 (shown `PB`) listens to pitch bend and 129 (`AT`) to channel pressure: pitch
  bend reads its 14 bits with `8192` the exact middle, pressure is 7 bits like a CC, and the mod
  wheel stays an ordinary CC 1. Learn takes PB and AT too (`CC1: learned PB ch 1`). A wheel
  of a Notes In keyboard still moves its layer's [Wheels](#wheels) lanes as well. The value holds until the next CC; changing Range
  or Invert from the menu reshapes the held value at once, a new Target waits for the next CC. A
  slot's `Invert` is a mapping target for Aux turns, Faders, XY, layer X/Y and the other CC
  slots; mapped, it takes effect at the slot's next CC. Claims are
  validated as described under [Modulation](../menu-and-controls-spec.md#modulation).
- CC only applies while `System > MIDI > MIDI Active` is on, from the port `MIDI In` (or the computer, with `MIDI To` at Computer)
  connects. A loaded patch starts with no CC input: targets keep their saved values until a CC
  arrives.
- `Learn` takes the number and channel of the next incoming CC (`CC1: learned CC 74 ch 1`). Back or
  10 s without a CC cancels it (`Learn canceled`); with MIDI Active off it only shows
  `Learn: MIDI is off`.
- CC 120 (All Sound Off), 121 (Reset All Controllers), 123 (All Notes Off) and 124-127 (the
  channel mode changes Omni off/on, Mono and Poly) are never sources: Learn ignores them and the
  `CC` menu row steps over them in the direction it turns, turning back at 127. 120 and 123-127 let
  the Notes In keys on their channel up. 121 lets go of every slot listening on its channel (`any`
  slots hear every channel); their targets keep the values the slots set, like after unbinding
  them, and other channels' slots keep holding.
- Hosts pass Control Change (`0xB0`-`0xBF`) next to clock, Start, Continue, Stop, Active Sensing
  and notes; other messages stay out. A drain handles clock and transport bytes as they come and applies only the
  latest value per channel and CC number, but CCs that arrived before a note (or All Notes Off)
  are applied before it, so a knob turned just before a key shapes that key.

## Arp

- Stored as `layers.N.link.arp` with `mode`, `speed`, `timing`, `gatePct`, `octaveSpread`, and
  Custom's `customSteps`, `degrees`, `direction` and `length`.
- One Arp per layer and instrument, between the layer and its instruments like a hardware
  arpeggiator: while Mode is not `none`, the layer's note-ons and note-offs reach its instruments
  through it, and it plays the keys that are down right now one turn at a time, in Mode order,
  every `Speed`. It hears only its own layer: each tile from its On to its Off, as they land after
  their Delays, each live press while a finger, a MIDI key or the sustain pedal holds
  its tile. A key's note-off, from any source, takes it out of its
  instrument's pool at once; an Off routed to another instrument leaves this one's pool alone.
  Keys a step presses together join in the order the layer plays them. A pool has no cap: a dense
  world gives a long sweep, so tame it with the Speed or the behavior.
- A turn belongs to what holds it: a tile, lit or under a finger, or on a scan the lane, as the line
  reads one tile a lane. So every tile down is a turn of its own, on every instrument, also when
  several tiles play one note: with X Steps at 0 a grid row plays one note, so three tiles on C and one on E play `C C C E` in
  `up`. Each lets go of its own turn only. The
  layer's events and whatever holds that tile down, a finger or a MIDI key, hold one turn together:
  the last to press plays, and the turn stays until both let go. A `mono` scan lane is one turn, as it plays one note at a time.
  Keys go round by the note they were pressed as, whatever Play Transpose did since, those of one
  note by tile or lane, bottom left first.
- The Arp never asks what an instrument has on a pad: two pads with one sample are two turns, and a
  pad with nothing on it takes its turn in silence.
- Off a scan the lit tiles of the layer are in the pool. On a scan the column (or grid row) under the
  line is the pool for as long as its tiles are down, so a Speed faster than the Scan Unit
  arpeggiates the column inside its step, and the line moving on empties it. A lane
  holds one turn a note: along a run of lit tiles on one note it stays, on the pad of the tile under
  the line, in `poly` as in `mono`. Two lanes on one note are two turns, and a lane's Off ends its own
  only. In `poly` with X or Y Steps along the lane its notes stack, as without the Arp. A finger on a
  tile of the scan holds a turn of its own beside the lane's.
- A note that goes from one tile to another at one instant, one tile's Off and the other's On landing
  together, keeps its place: the new tile's key takes over the old one's, so with Octaves 1 `up` still
  plays C C+12 C C+12 as a scan line, or a ball, moves along a grid row of C.
- `Speed` is a note value, `1/64` to `1/1` with the triplets `1/32T`, `1/16T`, `1/8T`, `1/4T`,
  `1/2T` and `1/1T`, default `1/16`; faster than the layer's steps (its Step Rate, or its Scan Unit on a scan) it plays several turns a step.
  `Timing` `synced` (default) plays turns on the Speed's grid from Play, on the layer's warped
  clock, so swung like the layer; `free` starts the grid with the first key into an empty pool,
  which plays at once. On an external clock a turn plays on the first clock pulse at or after
  its time. Stopped or paused, both play the keys held at the clock's tempo (the measured master
  under external sync, else the set BPM with any BPM LFO) from the first key
  (the host wakes the runner for each turn); a pool held through Pause plays its next turn as
  far from Pause as it was due, not at once, and after Resume a Speed after the last paused
  turn, `synced` on its grid's next step at or after that. Pause ends the tiles' keys like a
  note-off, so only live and Notes In keys arpeggiate through it. Play puts a pool still held back on the warped
  clock, `synced` from the downbeat; while an external Start waits for its first clock pulse no
  turn plays, so a key held through it plays on the downbeat alone. A Speed or Timing edit
  plays the new Speed's next turn when that comes sooner than the one waiting.
- A key joining or leaving keeps the pattern's place: the next turn plays the note that was due
  next. If that note's key left, it plays the next note of the pass still down, `bounce` staying
  on its way up or down. When `bounce`'s top or bottom note leaves just as it is due, it turns at
  the new top or bottom, so no note plays twice in a row (`B C B A`, not `B C C B`; `C B C D`, not
  `C B B C`).
- A key that joins plays in the current pass when its place is still ahead, before the note due
  next if it sorts before that one; otherwise it waits for the next pass. In `up`, `down`, `bounce`
  and `octave spread`, "ahead" means it sorts past the note played last, the way the pattern is
  going, even if that note's key has left since. So in `up`, a key pressed just after `C`'s turn
  that sorts between `C` and the `E` due next plays before `E`. With `C E G` held in `up`, `E`
  just played, `E` let go and `D` pressed, together or one after the other, `G` plays next and `D`
  waits for the next pass. The note played last is not ahead of itself: `E` let go and pressed
  again before the next turn still gives `G` next. Once `bounce` has played its top it is on its
  way down for the rest of the pass, so a key joining above waits for the next pass, whether the
  top's key stays or leaves. A Mode or Octaves change ranks the notes another way, so until the
  next turn a joining key plays as in the modes without a way.
- `outside in`, `rotating` and `random` have no such way: there a new key plays in the pass when
  its place in the new pattern comes after the note due next, or right before it with only other
  new keys between. `strum` plays keys in the order they went down, so a new key comes last and
  plays in the pass.
- A pass that just played its last note lets a new key in the same way. In `up`, a single `C`
  playing and `E` pressed a moment later gives `C E`, not `C C E`, while a key below the note
  played waits and the next pass starts from the beginning.
- The pattern starts again from its first note, and `free` its grid, only when a key goes into a
  pool that was empty before: keys leaving and joining at one instant, as a scan line moving on or
  a tile handing its pitch to another, keep the place and the grid. A pass ends after its last
  turn and the next one starts afresh: `rotating` one place further along, `random` in a new order
  with every key once a pass.
- Modes over the pool: `up` and `down` by pitch, `bounce` up and back, `outside in`, `rotating`,
  `random`, `octave spread`, `strum` (one key a turn, in joining order, with its Octaves copies),
  `direct` and `chord strike` (the whole pool every turn, in joining or pitch order), and `custom`
  (the layer's own pattern, below).
- `custom` plays one step of its pattern a turn. The pattern has eight steps
  (`customSteps`, each `null` or `{ "degree": 1..8, "variant": "note" | "octave" | "flat" |
  "flat_octave" }`, default degrees 1 to 8 as they are, a rising run); `Length` (`length`, 1..8,
  default 8) plays the first steps, `forward` 1 to Length, `backward` Length to 1, `ping-pong`
  (`direction` `ping_pong`) 1 to Length and back without playing either end twice (`1 2 3 4 3 2 1
  2 ...`). A step plays its degree counted up from the lowest key down in the pool, as `Degrees`
  (`degrees`) counts: `layer key` (default, `layer_key`) walks the notes of the layer's `Scale`
  in its `Root` from that key, degree 1 being the key itself or, for a key off the scale, the next
  scale note up (C major, E down: E F G A ...); `note key` (`note_key`) builds the layer's
  `Scale` on the key down (E F# G# A ...); `chromatic` counts semitones (E F F# G ...). Degrees
  go on through the octaves. The step plays its note as it is, 12 semitones up, one semitone
  down, or one down and 12 up; an empty step rests, its turn passing silently. Notes stay within
  0..127. The scale and root are read at each turn, so a scale change plays from the next step (the keys held stay down, see below); the root follows the lowest key as keys join and leave, and keys
  joining or leaving keep the step the pattern is at (it starts again from step 1 only from an
  empty pool, as the other modes do). Octaves does not apply and its menu row is hidden. On a
  Drum, Sampler or MIDI Drum each step that is not a rest plays the lowest pad, a Drum or Sampler pad
  with `Follow Pitch` on at the step's pitch, any other as it is. Speed, Timing,
  Gate, Retrig windows and every other rule here apply as for the other modes.
- `Pattern > Assign` shows the pattern on the grid until Back: column 1..8 is step 1..8, grid row 1
  (bottom) to 8 degree 1 to 8. A press on a step's tile steps it `note`, `octave`, `flat`,
  `flat_octave`, rest; a press on another grid row of its column puts the step there as `note`, so a
  step holds one note. Shift + press sets all eight steps to the pressed tile's next state, on
  the pressed grid row (a step that was a rest or on another grid row starts on that grid row as `note` with the
  others); Shift+Fn's column is the pressed tile alone. Colors: green note, blue +octave, yellow -1
  semitone, magenta both, dark rest; steps past Length a third as bright. While the layer's Custom
  Arp has keys down, the column of the step it played last gets a dim white lift and its note
  turns white.
- Octaves (`octaveSpread`) adds each key's copies 12, 24 and 36 semitones up, those that stay at
  or below note 127, before the mode orders the pool, as a classic arpeggiator's range: with Octaves 1 `up` plays C E G C+12 E+12
  G+12 and `down` G+12 E+12 C+12 G E C; `octave spread` keeps each key with its octaves (C C+12
  E E+12 G G+12). Every instrument gets them: a Drum or Sampler pad with `Follow Pitch` on
  plays its copies that much higher, and any other pad plays each copy as it is,
  so the copies are more turns of the same sound. Copies of one pad that come out as one sound at
  one time, as in `direct`, `chord strike` and `strum`, are heard once.
- Every turn is pressed for `gatePct` percent of one Speed at the tempo, as swing stretches or
  squeezes that turn, never shorter than 10 ms. A pitched instrument and a pad of a Sampler in Note
  Mode `hold` play that length: a turn of a key whose last turn still sounds strikes it again over
  that one, so the key's Off goes no further than the pool. A Drum or a `oneshot` Sampler plays its
  sound out, however short the turn, and a MIDI Drum plays its own Gate; there the key's release goes on
  and, with Note Off at `cut`, ends what its pad still sounds, whatever sample the pad has by then.
- With the Arp on a Retrig strikes nothing of its own: each of an event's hits but the last, the
  event and its copies by its tile's Delay Stamp, puts its key in the pool for `gatePct` percent of the time from that hit
  to the next, a rhythmic gate on the pool inside the span the hits cover that matters at Speeds
  faster than the hits; the last hit keeps the key until its Off, so a key held down never drops
  out. When a Step Rate, Scan Unit or swing change brings the next step before the hits still to
  come, they go and the key stays in the pool, or comes back, until its Off; coming back into an
  empty pool starts it as any key joining one does. A live key's stamp Retrig does the same inside
  the step of its press. A Delay moves when a key joins.
- Each turn strikes its key from a tile anew, as its instrument plays the tile then: a pad's Tune
  and Level, a MIDI Drum's note, the tile's intensity, Play Transpose, its Vel Scale and Vel Curve,
  and the layer's X/Y Velocity, filter and Bend lanes at its tile, its
  filter controls and lane bend going out right before it and before each of its Octaves copies. A pad
  with nothing on it at that turn, such as a MIDI Drum pad cleared, makes no sound, and neither do its
  lanes. A pad that got another sample plays it from the next turn.
  Every edit that does
  not drain the layer (Speed, Timing, Gate, Octaves, Mode between modes, the lanes, from the menu
  or any binding) plays from the next turn.
- A pitch move (Root, Scale, 1st Note, Low/High Note, X/Y Steps, Range or a modulation of one,
  from the menu, a CC or any binding) while the Arp is on and the layer maps through its Scale
  keeps it arpeggiating: at the layer's next step or event the notes sounding on its instruments
  end, but its pools and the tiles fingers and Notes In keys hold stay down. Each tile's key
  takes the pitch its tile plays now, so from that step the turns play as if the keys had gone
  down in the new scale, and the tile's Off, finger-up or key-up still lets it go. In Stamp mode, or switching
  between Scale and Stamp, the move drains the layer as below.
- Turning the Arp on or off drains the layer, and so does changing an instrument's type or MIDI
  route. Panic, a patch load, a drain of the layer (its trigger gate closing, a behavior change,
  a scan change, a Stamp mapping change that moves its keys) empty the pools, and Reset
  Instrument takes that instrument's keys out of every pool; Clone Instrument leaves them alone.
  Stop empties them too; Pause, Play from Stopped, Pause Layer and Restart Layer keep only
  the live keys' places in them. Assigning a pad another sample or sound leaves its keys down: the
  sample ringing on it ends at once, and its next turn plays the new one.
- Clamps: `speed`, `timing`, `degrees` and `direction` one of their values, `gatePct` 1..100,
  `octaveSpread` 0..3, `length` 1..8, a step's `degree` 1..8. `degrees`, `direction` and `length` are
  mapping targets; `Pattern > Assign` is a click action (`Arp Pattern` in the click pickers,
  `L1 Arp Assign`..). A patch saved before Custom loads the default pattern.

## Aux Mappings

- Each `Aux N` group holds four pickers, labeled with the current binding's target name as its
  toast shows it (for example `Turn: L1 High Prob`, `Click: Assign FX`): `Turn`, `Click`, `S+Turn`, and `S+Click` (the
  last two write the shifted bank). Toasts keep the compact `Trn-1` and `Clk-1` forms; the
  mappings popup shows the encoder's cap icon once beside its `Trn` and `Clk` lines, each with
  its target (`Trn I1 Cutoff: 151`).
- `Turn` pickers are the shared parameter picker without `Range Min`/`Range Max`.
- `Click` pickers list `(none)`, `Current` when bound, a `Behavior` group with the active layer's
  behavior actions and its `Restart Layer` (when it has a behavior), each bound on that layer, a `Sample Assign` group with one menu row per instrument,
  `Drum Assign` (each instrument's voices `I1 V1 Assign`..) and `MIDI Drum Assign`
  (`I1 MIDI Assign`..), an
  `Actions` group with `Assign FX`, `Drum Preview` (each instrument's voices
  `I1 V1 Preview`..`I1 V8 Preview`), `CC Learn` (`CC1 Learn`..`CC8 Learn`), `Trigger Prob.`
  (`L1 Prob. Assign`..), `Delay Stamps` (`L1 Delay Assign`..), `Note Mapping`
  (`L1 Note Assign`..) and `Arp Pattern`
  (`L1 Arp Assign`..), then a `Launch` group with a group each for `Pause Layer`, `Pause Behavior`,
  `Pause Scan`, `Restart Layer`, `Restart Behavior`, `Restart Scan`, `Sync Layer`, `Sync Behavior` and
  `Sync Scan`, listing `L1`..`L8`, and a `Recording` group with
  `Rec Audio`, `Rec A+V` and `Stop`. These run from a click as from their menu rows, wherever the
  menu is: a Drum Preview or Drum Assign on an instrument that is no Drum kit, or a MIDI Drum Assign on one that is no MIDI Drum, only toasts `not active`. A behavior action is bound to the layer it
  was picked on and keeps running there after you select another layer; its picker keeps that
  action's Build name (`Click: Restart Layer`).
- Binding rules, auto-map, and toasts are defined under
  [Aux Encoder Binding](../menu-and-controls-spec.md#aux-encoder-binding).
