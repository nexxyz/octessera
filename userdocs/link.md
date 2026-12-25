# Link: going deeper

Link sits between the worlds and the sound. It decides which tile changes
count as notes, which instrument they go to, what pitch they get, and what
else the grid position steers. The shipped patch comes with Link set up, so
this page is for when you want to change how a layer plays rather than what
it sounds like; [Changing the sound](sound.md) covers the instruments and
effects.

Every row here has its own context help on the instrument (hold *Shift* +
*Fn* and click *Main*). MIDI gear has its own page: [MIDI](midi.md).

![Where Link sits on the way from tile to sound: the Link area, highlighted in magenta](print/flow-simple-link.svg)

## What counts as a note

Each layer has its own Link page (`Link > L1` to `L8`). A layer can make notes
in two ways, and you can use both at once.

### Events: tiles changing state

Under **Events**, three moments in a tile's life can each trigger something:

| Event | When it fires | Usual job |
|---|---|---|
| **On** | A tile turns on | `note on` |
| **Hold** | A tile stays on through a step | Often `none`; `note on` for droning, insistent layers |
| **Off** | A tile turns off | `note off`, so held notes stop |

Each event has an **Inst** (instrument slot 1 to 8) and a **Trig** (`none`,
`note on` or `note off`). Set a Trig to `none` to quiet that event. The play
behaviors (`keys`, `looper`, `sequencer`) and the games make their own events,
so Hold stays quiet on them unless the layer scans.

Think of every instrument as having a keyboard. A note on presses a key and a
note off lets it up, whoever sends it: another layer, Keys, a MIDI keyboard or
the Looper. Nothing lets a key up behind your back, so a note that never gets
its note off keeps going. The default pair, On to `note on` and Off to
`note off`, covers the everyday case. Send Hold to a `hold` instrument with
nothing sending a note off, and it drones on. Sometimes that's exactly the
point.

Change **Root**, **Scale**, **1st Note** or the pitch steps while notes hang,
and the layer lets them go at its next step, so nothing is stranded on a pitch
the grid no longer plays.

### Playing by hand

A press you play live goes straight to the layer's **Live Inst**, like a key
on a keyboard. It sounds the moment you press, whether the transport is
playing, paused or stopped. **Live Inst** starts on the layer's own slot
(Layer 1 plays I1, and so on); set it to `none` and your presses only change
the grid.

- On a `hold` slot the note lasts as long as your finger. A `oneshot` slot
  plays its usual length (see [Note Mode](sound.md#note-length-envelopes-and-loops)).
- Your fingers skip the Events rows, Delay Stamp waits and trigger
  probability, and a closed trigger gate never stops them. They do get the
  layer's notes and pitch steps, Play's Transpose, X/Y moves, the Arp and the
  Retrig of the tile's Delay Stamp.

Which presses play live? Keys at Quantize `immediate`, and the Looper, always
play live; Keys at `step` waits for the next step instead, except while the
transport is stopped or paused, when there's no step to wait for and it plays
at once. For everything
else, **Note Preview** decides: on, a press plays its tile at once; off, a
press just changes the grid and the layer's next step plays the result. The
games never play presses live. Picking a behavior sets Note Preview and the
Scanning rows to suit it; change them afterwards and they stay put until you
pick another behavior.

### Scanning: a playhead over the grid

Under **Scanning**, set **Scan Mode** to `scanning` and the layer gets a line
that sweeps the grid at the **Scan Unit** rate, from `1/32T` up to `1/1`. The
behavior's world steps at that rate too, in place of its Build Step Rate, so a
slow scan is a slow world.
**Scan Axis** `columns` moves a column left to right, `rows` moves a row
bottom to top, and **Scan Dir** flips the direction. Each spot along the line
is a lane.

**Sections** (1, 2, 4 or 8) cuts the grid into strips that the line walks
through in turn. With `columns` and 2 sections it sweeps the bottom half, then
the top half, so the 8x8 grid plays like 16 steps by 4 tiles.

A scan uses the same **Events** rows. Each tile the line reaches is compared
with the tile in the same spot one step before:

| Before | Now | Fires |
|---|---|---|
| dark | lit | On |
| lit | lit | Hold |
| lit | dark | Off |
| dark | dark | nothing |

So with just **On Trig** at `note on`, a run of lit tiles sounds once, at its
start. Set **Hold Trig** to `note on` too and every lit step sounds, which is
what a drum line usually wants. On a `hold` instrument, On starts a note and
Off ends it, so a run plays like a piano-roll bar, as long as the pitch stays
the same along the line. If it doesn't (a row scan with Y Steps, say), switch
**Lanes** to `mono`, or the notes keep ringing.

**Lanes** picks how each lane plays. `poly`, the default, lets every tile play
its own note, so notes can pile up into a wash. `mono` makes each lane a
little monosynth: each new note replaces the last, so a lit row becomes a
melody and a few lit rows become moving chords. On a `hold` instrument,
`mono` is usually what you want.

While a layer scans, only the line plays; grid changes on their own make no
sound (your presses still do, with Note Preview on). Scanning suits slow,
sculptural worlds like `dla`, `coral` and `vines`: their shape becomes a
sequence instead of a trickle of birth events.

### Note Mapping: which pitches

**Note Mapping** keeps a layer in key:

- **Scale** picks the note set: Scales (Chromatic, Major, Natural Minor,
  Harmonic Minor, Dorian, Mixolydian), Chord Tones (triads, sus, sevenths,
  ninths), Pentatonic (including Hirajoshi-, In Sen- and Iwato-like sets) and
  Symmetric (Whole Tone, two Octatonics).
- **Root** sets the key, and **1st Note** is where pitch counting begins.
- **X Steps** and **Y Steps** move the pitch by that many notes of the set per
  tile to the right or up (-16 to 16). `Off` leaves that direction out.
  **X Restart** and **Y Restart** make each scan section count from its own
  edge, so all sections play in the same register.
- **Low Note** and **High Note** fence the range, and **Out of Range** either
  stops at the edge (`clamp`) or folds back round (`wrap`).

Chord Tones sets are lovely on busy layers. Everything that sounds belongs to
one chord, so even chaos sounds like it meant it.

Want a tile to play one particular note, scale or no scale? Switch **Mode**
from `Scale` to `Stamp`, pick a **Tile Note**, open **Assign**
and press tiles to stamp that note on them (stamping works
[the same everywhere](controls-cheat-sheet.md#assignment-modes)). Only stamped
tiles sing; the behavior keeps bubbling over the whole grid, but the rest stay
quiet. Lay a bass riff exactly where a `bounce` ball lands, or a few drum
notes on a melodic synth. Switching back to `Scale` finds your old settings
where you left them. (Looking for Tile Level and Vel Levels? They moved out;
[some tiles louder than others](#some-tiles-louder-than-others) shows their
nicer replacement.) On a scanning layer with `poly` Lanes, stamp each lane
whole with one note, or a held note can ring on.

### X and Y: position steers the sound

**X Axis** and **Y Axis** turn where a tile sits into how it sounds.

- **Velocity**, **Filter Cutoff**, **Filter Res** and **Bend** map position onto a
  **From** to **To** range, with a **Curve** and a small **Grid Offs** nudge.
  Each of the four has its own **Enabled** switch. With both axes on, a tile
  sends the average of the two. These values go out with a note starting, not
  with it ending, and switching a lane off, or moving the layer to another
  instrument, gives the sound back its own value. **Bend** swings an
  internal instrument's pitch by up to its **Bend Range**; 64 is no bend. At a Bend Range of 0
  nothing bends, and external gear getting a copy of the slot stays straight too. A MIDI Inst.
  gets the full bend on its channel, and the gear's own bend range decides how far that goes.
- **Slot 1** and **Slot 2** can drive any mappable parameter (an FX mix, a
  synth's detune, a bus volume), each with its own **Invert** row. A quick way
  to fill them: highlight a mappable row, hold *Shift* and press one of the lit
  lane tiles (the bottom two rows are X Slot 1 and 2, the left two columns Y
  Slot 1 and 2). Pressing the same lane again inverts it, once more clears it.
  Only a tile that starts a note moves them; a silent one leaves them alone.

A `boids` flock drifting right can open a filter while a `wave` on another
layer makes the delay bloom.

### Intensity: how hard a tile plays

Every tile a behavior lights also has an **intensity**, from 0 to 127: how
hard it means it. Link reads it whenever it makes an event (a step, a scan
crossing, a Hold repeat, your finger on a tile) and hands it to the layer's
**Intensity** group. Some worlds have
[a strength of their own](behaviors.md#what-makes-a-world-play-louder), such as
speed or size, and lean on it. The others play every tile at 96. A MIDI
keyboard on Notes In brings its own intensity: how hard you hit the key, and the
Looper remembers it.

- **Amount** scales the intensity (100% leaves it alone, 200% doubles the
  accents) and **Offset** adds to it afterwards. Both are mappable, so an Aux
  encoder or a fader can push a whole layer harder or rein it in while it plays.
- **Velocity**, **Filter Cutoff**, **Filter Res** and **Bend** work like the X
  and Y lanes, with **From**, **To** and **Curve**, just driven by intensity
  instead of position (so no Grid Offs). **Velocity** comes switched on, from
  0 to 127: the intensity *is* the velocity. Switch on **Filter Cutoff** and
  the hard tiles get brighter too, or keyboard velocity opens the filter.
- **Slot 1** and **Slot 2** let intensity drive any mappable parameter, each
  with its own **Invert**, like the X and Y Slots. They follow the loudest tile
  of each step, so the accent gets the filter sweep. A key on your MIDI keyboard
  moves them too, by how hard you hit it; play a chord and the last key to land wins.

Turn Offset far enough down and a tile's intensity hits 0. That works the way
MIDI does it: a note-on at velocity 0 is a note-off, so the tile plays nothing,
and if its own note is still ringing (a Hold repeat, say) it ends that one. Handy for thinning a layer out with one
knob.

#### Some tiles louder than others

Want accents and ghost notes? Give the tiles different intensities where the
pattern lives, and Link does the rest without any setting up:

- **You decide, tile by tile:** on a `sequencer` layer set
  `Build > Lx > Levels` to `low/med/high`, then hold a tile and turn *Main*.
  Low lights green, Med yellow, High magenta, and the **Low**, **Med** and
  **High** rows say how hard each one hits. More in
  [Behaviors](behaviors.md#full-behavior-catalog).
- **The world decides:** in some worlds a fast ball or a big splash simply hits
  harder, and you just listen. See
  [What makes a world play louder](behaviors.md#what-makes-a-world-play-louder).
- **Your fingers decide:** a MIDI keyboard on Notes In plays as hard as you do.
- **All at once, live:** put the layer's **Amount** or **Offset** on an Aux
  encoder and lean on it when the chorus comes.

A Drum or Sampler also keeps its own **Pad Level**, so the hats can sit below
the kick whatever the layer is up to; see
[Drum and Sampler tiles are stamps](sound.md#drum-and-sampler-tiles-are-stamps).

### Delay Stamps: a little echo, tile by tile

**Delay Stamps** are four rubber stamps for time. Each holds a **Delay** and a
**Retrig**:

- **Delay** nudges an event later inside the layer's step: `1/8` through
  `7/8`, with triplet-friendly `1/6`, `1/3`, `2/3` and `5/6` in between. It
  follows the swing.
- **Retrig** (Off, or 1 to 8) chops the rest of the step into even repeats:
  Retrig 1 plays the event twice, Retrig 3 four times. A slow layer stepping
  in eighths can still sprinkle a hihat between its steps.

Press **Assign**, then press tiles: each press steps a tile from no stamp
through stamps 1 to 4 (blue, magenta, yellow, green); see
[stamping](controls-cheat-sheet.md#assignment-modes) for rows, columns and
getting out. The stamp rows show their values, like `Stamp 2  d1/4 r3`.

Everything a painted tile plays, its On, its Hold and its Off, waits for its
stamp and repeats with it, and it all lands before the layer's next step.
Unpainted tiles play right away. So one corner of a `life` colony can stutter
in triplets while the rest plays straight. Repeats keep their velocity and
never roll the probability dice again. When a tile's Off lands, any repeats
it still had waiting are dropped.

What you play live never waits. While you hold it, the tile's Retrig chops the
rest of that step into repeats; let go and the rest are dropped.

Patches saved by 0.8.15, before the stamps existed, load with their On event's
old Delay and Retrig in stamp 1, painted on every tile, if that event waited or
repeated at all. The Hold and Off events' old Delay and Retrig are dropped.

### Trigger probability: not every time

**Trigger Prob. > Mode** decides which triggers get through:

- `100%` lets them all through and `0%` blocks the layer.
- `custom` uses a per-tile map you paint with **Assign**. Each press cycles a
  tile through zero, low, high and full.
- **Low Prob** and **High Prob** set what "low" and "high" mean, in percent.
- **Always Note Off** lets note-offs skip the dice. It starts on, so every
  note gets its release. Turn it off and note-offs take their chances like
  everything else: some notes ring on past their tile, and on an instrument in
  Hold they can keep sounding for good. Lovely for slow pile-ups, less so when
  you've had enough. Then press Stop (*Shift* + *Play*), or set this layer's
  **Mode** to `0%` for a moment, and they let go.

Play's **Trigger Gate** page sets the same mode from the grid, and the patch
saves whatever it was left on.

## Arp: notes in a line instead of a lump

**Arp > Mode** takes the keys a layer holds down and plays them one at a time:
`up`, `down`, `bounce`, `outside in`, `rotating`, `random`, `octave spread` or
`strum`. `direct` and `chord strike` strike the whole bunch together on every
turn instead; `none` switches the Arp off. `custom` plays a little melody of
your own over whatever you hold (see below).

- It plays whatever is down right now: lit tiles from their On to their Off,
  fingers while you hold them, MIDI keys while pressed. Add or lift a finger
  and the pattern changes on the fly. A scanning layer hands the Arp the
  column under the line.
- A key you add mid-pattern doesn't make the Arp start over. In `up`,
  `down`, `bounce` and `octave spread` it plays in this pass if it sorts
  ahead of the note just played, the way the pattern is going; otherwise it
  waits for the next pass. A pass that has just played its last note lets
  it in too, so a lone `C` with `E` added a moment later gives `C E`, not
  `C C E`. `outside in`, `rotating` and `random` have no "way" to go: a new
  key plays in this pass when its spot comes after the note due next (or
  right before it, with only other newcomers in between).
  `strum` plays keys in the order they went down, so a newcomer simply
  goes last.
- **Speed** is a note value from `1/64` to `1/1` (factory `1/16`).
  **Timing** `synced` keeps to the beat grid; `free` starts the moment the
  first key goes down, which feels nice for playing by hand.
- **Gate** sets how long each note sounds, as a share of the Speed. Drum and
  Sampler pads keep their own length.
- **Octaves** stacks copies one, two or three octaves up. Drum and Sampler
  pads and MIDI Drum notes get no copies: a kick an octave up is still a kick.
- The Arp still plays what you hold while stopped or paused, and a synced Arp
  falls into the beat once you press Play.
- A key that never gets an Off stays down until you press Stop. Lovely as a
  drone, startling by accident.

### Custom: draw your own arpeggio

With **Mode** on `custom`, **Arp > Pattern > Assign** turns the grid into an
eight-step pattern editor. Each column is a step, each row a note counted up
from the lowest key you hold: the bottom row is that key itself, the next row
the next note up, and so on.

- Tap a tile to put the step on that note (green). Tap it again for an octave
  up (blue), a semitone down (yellow), both (magenta), and once more to make
  the step a rest. Tapping another row in the column moves the step there.
- *Shift* + tap sets all eight steps to that tile's next state in one go,
  handy for starting over.
- **Degrees** says what "the next note up" means. `layer key` (the default)
  stays in the layer's scale and key, so the melody always fits the rest of
  the layer; a key off the scale starts on the next scale note up. `note key`
  builds the layer's scale on whatever key you hold, so every key gets the same
  shape, in or out of key. `chromatic` simply counts semitones.
- **Direction** plays the steps `forward`, `backward` or `ping-pong`, and
  **Length** plays only the first one to eight of them; the steps past it stay
  put, dimmed.
- Hold one key and you get the melody; play a lower key and the whole thing
  moves down with it. Change the scale and the next step follows.
- While it plays, the step it just played lights up white. *Back* leaves.

## Tempo, swing and LFOs

These live in **Link** below the eight layers; the LFOs sit in **Mappings**
alongside the Aux and MIDI CC In slots.

- **BPM** (`Link > BPM`) sets the tempo, 40 to 240. The shipped patch runs at
  120. For a quicker grab, the **Tempo** Play page (hold *Fn*, fourth tile up
  in the right-hand column) has tempo tiles, Tap and nudges.
- **Swing A** and **Swing B** set how long each beat's first eighth lasts
  against its second. `4` and `4` is straight, `5:3` is a lazy shuffle, `3:5`
  rushes the offbeat. A new ratio kicks in at the next beat.
- BPM and both Swing rows can be steered like any other parameter: a CC knob
  or the XY pad moves them, an LFO makes the music breathe around the BPM you
  set. Everything that keeps time in notes breathes along: note-mode effects
  and Vibrato, Gates, the Arp and the tempo-synced Play FX while you hold them. Under an external MIDI clock the other device keeps the pace (see
  [MIDI clock](midi.md#clock)).
- **Vel Scale** and **Vel Curve** sit right below them and have the last word
  on how hard every note plays, whatever layer, finger, Arp turn or keyboard
  key it comes from, MIDI slots included: Vel Scale multiplies (100% leaves it
  alone), and the curve tames accents (*soft*) or widens the gap between quiet
  and loud (*hard*). Vel Scale is another nice one for a CC knob.
- **Mappings > LFOs** has eight sine LFOs. Pick a **Target** (the list only
  offers parameters that are safe to wobble while playing), switch it
  **Enabled**, and set a **Period** (up to eight bars) and a **Depth**. An
  LFO adds its wobble on top of whatever else steers that parameter.
- Each layer's **Seeded** row makes trigger probability and random arp orders
  repeatable; see [Seeds](behaviors.md#seeds-surprises-you-can-keep).
