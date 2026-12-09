# Sound and Link: from tiles to sound

A behavior only moves tiles around. Three more stops turn that motion into
music:

1. **Link** decides which tile changes count as notes, which instrument they
   go to, what pitch they get, and what else the grid position steers.
2. **Shape** decides what those notes sound like: the instrument, its
   settings, and where its audio goes.
3. **FX buses and Global FX** color the sound on its way out.

Every row in these menus has its own context help on the instrument (hold
*Shift* + *Fn* and click *Main*). This page is the map; the help is the street
view. MIDI gear has its own page: [MIDI](midi.md).

![Tile-to-audio flowchart](print/tile-to-audio-flow.svg)

## Link: what counts as a note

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
  plays its usual length (see [Note Mode](#shape-what-it-sounds-like)).
- Your fingers skip the Events rows, Delay Stamp waits and trigger
  probability, and a closed trigger gate never stops them. They do get the
  layer's notes and pitch steps, Play's Transpose, X/Y moves, the Arp and the
  Retrig of the tile's Delay Stamp.

Which presses play live? Keys and the Looper always do. For everything else,
**Note Preview** decides: on, a press plays its tile at once; off, a press
just changes the grid and the layer's next step plays the result. The games
never play presses live. Picking a behavior sets Note Preview and the Scanning
rows to suit it; change them afterwards and they stay put until you pick
another behavior.

### Scanning: a playhead over the grid

Under **Scanning**, set **Scan Mode** to `scanning` and the layer gets a line
that sweeps the grid at the **Scan Unit** rate, from `1/32T` up to `1/1`.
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
from `Scale` to `Stamp`, pick a **Tile Note** and a **Tile Level**, open
**Assign** and press tiles to stamp that note on them (stamping works
[the same everywhere](controls-cheat-sheet.md#assignment-modes)). Only stamped
tiles sing; the behavior keeps bubbling over the whole grid, but the rest stay
quiet. Lay a bass riff exactly where a `bounce` ball lands, or a few drum
notes on a melodic synth. Switching back to `Scale` finds your old settings
where you left them. On a scanning layer with `poly` Lanes, stamp each lane
whole with one note, or a held note can ring on.

### X and Y: position steers the sound

**X Axis** and **Y Axis** turn where a tile sits into how it sounds. Each lane
has its own **Enabled** switch.

- **Velocity**, **Filter Cutoff** and **Filter Res** map position onto a
  **From** to **To** range, with a **Curve** and a small **Grid Offs** nudge.
- **Slot 1** and **Slot 2** can drive any mappable parameter (an FX mix, a
  synth's detune, a bus volume), each with its own **Invert** row.

A `boids` flock drifting right can open a filter while a `wave` on another
layer makes the delay bloom.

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

Patches from 0.8.15 and older load with their On event's old Delay and Retrig
in stamp 1, painted on every tile.

### Trigger probability: not every time

**Trigger Prob. > Mode** decides which triggers get through:

- `100%` lets them all through and `0%` blocks the layer.
- `custom` uses a per-tile map you paint with **Assign**. Each press cycles a
  tile through zero, low, high and full.
- **Low Prob** and **High Prob** set what "low" and "high" mean, in percent.
- **Prob Note Off** decides whether note-offs roll the dice too. It starts
  off, so a held note always gets its release. Turn it on if you like notes
  that sometimes forget to stop.

Play's **Trigger Gate** page sets the same mode from the grid, and the patch
saves whatever it was left on.

### Arp: notes in a line instead of a lump

**Arp > Mode** takes the keys a layer holds down and plays them one at a time:
`up`, `down`, `bounce`, `outside in`, `rotating`, `random`, `octave spread` or
`strum`. `direct` and `chord strike` strike the whole bunch together on every
turn instead; `none` switches the Arp off.

- It plays whatever is down right now: lit tiles from their On to their Off,
  fingers while you hold them, MIDI keys while pressed. Add or lift a finger
  and the pattern changes on the fly. A scanning layer hands the Arp the
  column under the line.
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

### Tempo, swing and LFOs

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
  set. Under an external MIDI clock the other device keeps the pace (see
  [MIDI clock](midi.md#clock)).
- **Mappings > LFOs** has eight sine LFOs. Pick a **Target** (the list only
  offers parameters that are safe to wobble while playing), switch it
  **Enabled**, and set a **Period** (up to eight bars) and a **Depth**. An
  LFO adds its wobble on top of whatever else steers that parameter.
- Each layer's **Seeded** row makes trigger probability and random arp orders
  repeatable; see [Seeds](behaviors-and-play.md#seeds-surprises-you-can-keep).

## Shape: what it sounds like

Shape opens with the eight instrument slots, `I1` to `I8`, above **FX Buses**
and **Global FX**. Link's **Inst** numbers point at them.

| Type | What it is | Where to start |
|---|---|---|
| `Synth` | Two oscillators into a filter, with amp and filter envelopes | **Osc 1** > Wave and Octave, then **Filter** > Cutoff and **Filter Env** |
| `FM` | A sine carrier and modulator: bells, keys, glassy tones | **Tone** > Ratio and Index, then **Index Env** > Decay |
| `Plucked` | A modeled ringing string | **String** > Decay, Brightness and Pick Pos |
| `Drum` | An eight-voice kit; tiles are stamped with voices | pick a **Kit**, set the **Tile** rows, then **Assign** |
| `Sampler` | Eight WAV slots; tiles are stamped with samples | pick a **Sample Slot**, **Edit** > Browse for a sample, set the **Tile** rows, then **Assign** |
| `MIDI Inst.` | Sends notes to external gear instead of making sound | see [MIDI](midi.md#play-outboard-gear) |
| `MIDI Drum` | Turns stamped tiles into MIDI drum notes for external gear | see [MIDI](midi.md#midi-drum-tiles-are-stamps-too) |

- **Presets and kits.** Synth, FM and Plucked have a **Preset** list; Drum and
  Sampler have a **Kit** list. Loading asks first and only changes that slot.
- **Note Mode.** `oneshot` gives each trigger a finite note: Drum and Sampler
  tiles play their sample through, and Synth, FM, Plucked and MIDI Inst. slots
  hold each note for their **Gate** (150 ms to start with, or a note length
  with **Gate Mode** `note`). `hold` keeps a note sounding until a note off
  for its pitch arrives. **Note Off** decides whether a note off may end a
  one-shot note early: `ignore` (the default) lets it play out, `cut` stops it.
  Drum hits are always one-shot. Want staccato blips on one layer and long
  tones on another? Give them a slot each.
- **Envelopes.** Attack, Decay, Sustain and Release do what they say. A
  sampler starts out flat and fully open, so a sample plays exactly as
  recorded until you shape it, and its Filter Env only moves once **Env
  Amount** is off zero. Give it a slow attack for swells, or a short decay and
  low sustain to chop a loop into stabs.
- **Start and loops.** Each sample slot has **Start**, **Loop**, **Loop
  Start** and **Loop End**, in percent of the sample, in **Edit** under its
  Browse row. **Start** skips a sleepy attack. **Loop** only works in `hold`:
  `forward` runs round and round, `ping-pong` bounces back and forth, for as
  long as the note is held. **Loop Fade** (10 ms out of the box) blends a
  forward loop's end into its start so a rough loop point won't click; for a
  loop that must last exactly its length, set it to 0 and pick clean points.

### Factory sounds

Every list starts with the plain default (Init, or Default for Drum), and the
rest are starting points I liked enough to keep. Load one, then turn knobs
until it's yours. Drum kits never change a voice's Sound, so V1 stays the kick
and your stamps keep their jobs.

**Synth**

| Preset | What it is |
|---|---|
| Init | The honest blank page: a saw and a square through a gentle lowpass. |
| Round Bass | Warm, rubbery low end that sits under anything. |
| Acid Bass | One saw, one squelchy resonant filter, no apologies. |
| Saw Lead | Two detuned saws that actually sing a line. |
| Soft Pad | A soft cushion that blooms after short notes. |
| Bright Pluck | Sparkly, short and generous with the delay. |
| Brass Stab | Fat detuned saws with a brassy filter blip. |
| Organ | Two drawbars and a draught: clicky stabs, or held chords. |
| Hollow PWM | Nasal, hollow and a little woody. |
| Chip Blip | Square-wave game sounds. Also the cheapest synth here. |
| Zap | Resonant laser bloops for accents and nonsense. |

**FM**

| Preset | What it is |
|---|---|
| Init | A neutral 2:1 FM starting point. |
| Soft Keys | A mellow electric piano, rounded off. |
| Tine EP | The electric piano that barks when you play it hard. |
| Thump Bass | Punchy, woody FM bass with a growl up top. |
| Swell Bass | A bass whose harmonics creep in after each note starts. |
| Reed Lead | A woody, clarinet-ish line. |
| Warm Pad | A slow-beating FM haze. |
| Mallet | A marimba-ish knock with a quick bloom. |
| Bell | Big, bright and churchy. |
| Glass | Small, high and fragile. |
| Clang | Detuned metal: gongs, pipes, the odd bin lid. |

**Plucked**

| Preset | What it is |
|---|---|
| Init | A plain ringing string. |
| Nylon | A warm classical guitar. |
| Steel | A bright, long-ringing steel string. |
| Muted | A palm-muted chug. |
| Harp | Clean, long and gentle, with lots of room for arps. |
| Koto | A twangy near-bridge pluck made for pentatonics. |
| Kalimba | Tines and a wooden box. |
| Pizz | A string section plucking politely. |
| Pluck Bass | An upright-ish thump. |
| Sitar Buzz | Wiry, buzzy, sympathetic jangle. |
| Droplet | A water plink, not really a string at all. |

**Drum kits**

| Preset | What it is |
|---|---|
| Default | A balanced all-rounder. |
| Tight | Dry and short. |
| Heavy | Big, boomy and tuned down. |
| Boom | A long sub kick and a snappy top, with 808 energy. |
| Lo-Fi | Dusty and dark, slightly flat. |
| Electro | A zappy kick and laser toms. |
| Brush | Jazz brushes, a ride on V4 and a cross-stick on V8. |
| Hand Perc | Congas, bongos, a shaker and a clave. |
| Minimal | Ticks, blips and a polite thud. |
| Toy Box | Everything pitched up and a bit too cheerful. |

### Drum and Sampler tiles are stamps

Drum and Sampler tiles play what's stamped onto them, not Link's pitch.

1. Pick the voice (Drum **Voice**) or sample (**Sample Slot**).
2. Set **Tile Tune** (-24 to 24 semitones), **Tile Fine** (-100 to 100 cents)
   and **Tile Level** (Base, High, Medium or Low).
3. Click **Assign** and press tiles. Each press copies those values onto the
   tile, like a rubber stamp. *Shift* stamps the whole row, *Shift* + *Fn* the
   whole column. **Back** finishes.

Want a chromatic row? Stamp each tile with the next Tile Tune. Want a ghost
note? Stamp it Low. High, Medium and Low tiles play at the **Level > Vel
Levels** velocities (on a Sampler, switch Vel Levels on first); Base tiles
play at the normal velocity. To change a tile, stamp it again; pressing a tile
that already matches exactly clears it. Everything else (Tune, Gain, Filter)
stays slot-wide, and loading a kit swaps the sounds but keeps your stamps.

- **Follow Transp.** lets Play's Transpose page shift these tiles too. Off by
  default.
- **Follow Pitch** makes the tiles play Link's note, measured from C4. Tile
  Tune then says how far to nudge the sample so it sounds like a C4: stamp a
  bass hit with `-5` and it follows Link's melody from the G below. Drums can
  do it too, for tuned toms that wander with the tune.

### Mixer

Each internal instrument's **Mixer** has **Route** (`direct` to the main mix,
or `B1` to `B4`), **Volume** and **Pan**. A slot routed to a bus takes its pan
from the bus. Play Mix and Play Pan edit the same values.

## FX buses: shared effect chains

`Shape > FX Buses` has four buses. Each runs **Slot 1 → Slot 2 → Slot 3** in
order, then its own **Volume** and **Pan**, into the main mix. Send
instruments there with their **Route**.

| Type | Does | Type | Does |
|---|---|---|---|
| `Delay` | Echoes, in ms or synced to a note length | `Reverb` | Space and tails |
| `Chorus` | Doubling shimmer | `Flanger` | Swooshing comb filter |
| `Vibrato` | Pitch wobble | `Tremolo` | Volume pulsing |
| `Auto Pan` | Moves the bus around the stereo field | `Filter LFO` | Self-moving filter |
| `Wah` | Vocal filter sweep | `Glitch` | Stutters |
| `Vinyl` | Lo-fi warmth, crackle and warp | `Bitcrusher` | Grit |
| `EQ` | Three-band tone shaping (±12 dB) | `Compressor` | Evens out levels |
| `Saturator` | Soft clipping and warmth | `Distortion` | Hard clipping |
| `Duck` | Turns this bus down when another instrument or bus is loud | `None` | Passes sound through |

**Duck** is the pumping trick. Put a pad on Bus 1 with `Duck` sourced from
your kick instrument, and the pad breathes in time.

Choosing a Type loads sensible starting values, so it's safe to try things.
All twelve slots can be busy at once, but see the
[performance table](performance-and-live.md#practical-performance) before you
ask a Raspberry to run them all.

## Global FX: the finishing touch

`Shape > Global FX` has two slots on the whole mix: `Vinyl`, `EQ`,
`Compressor`, `Saturator`, `Distortion` or `Bitcrusher`. A touch of
`Saturator` or `Compressor` glues the layers together. `Distortion` and
`Bitcrusher` here affect everything, so go gently.

Time, frequency and decay rows take finer steps where small changes matter;
see [curved steps](controls-reference.md#stop-pause-and-curved-steps).

## A patch to try

1. **Layer 1:** `sequencer` → Inst 1 set to `Drum`. Stamp a kick, snare and
   hat onto a few tiles.
2. **Layer 2:** `boids` → Inst 2 set to `Synth`, Route `B1`. Note
   Mapping Scale `Minor Pentatonic`; X Axis **Filter Cutoff** enabled.
3. **Bus 1:** Slot 1 `Delay` synced to a note, Slot 2 `Duck` sourced from
   `I1`.
4. **Link > Mappings > LFOs > LFO1:** target Bus 1's delay mix, Enabled,
   Period `1/1`, Depth around 30%.
5. Press **Play**, then open the **XY** Play page and steer it by hand.

The drums anchor the beat, the flock wanders and opens the filter, the delay
ducks out of the kick's way, and the LFO keeps the echoes from sitting still.
