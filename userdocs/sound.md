# Changing the sound

Your worlds decide what gets played. This page is about what it sounds like:
picking an instrument, bending it to your taste, and sending it through
effects. All of it lives in the **Shape** menu.

## Try it now

1. Press *Play* so you can hear what you're doing.
2. Open `Shape`. The top eight menu rows are your instruments, `I1` to `I8`.
   Go into `I1`, then `Synth > Preset`, and load **Round Bass**. It asks
   first, then Layer 1's melody comes back rounder and warmer.
3. Back out one level, open **Filter** and turn **Cutoff**. Down is darker, up
   is brighter.
4. Like it? [Save it](saving.md). Don't? Load another preset.

Lost in a menu? Hold *Shift* + *Fn* and click *Main* for help on whatever is
highlighted. It works on every menu row, so this page can stick to what's
worth knowing.

## From tile to sound

![Where Shape sits on the way from tile to sound: the Shape area, highlighted in blue](print/flow-simple-shape.svg)

1. A layer's world changes some tiles.
2. **Link** decides which changes become notes, at what pitch, and which
   instrument plays them. The shipped patch has this set up already; [Link:
   going deeper](link.md) has the details.
3. **The instrument** plays the notes.
4. **FX buses and Global FX** color the sound on its way out.

Steps 3 and 4 are Shape, and the rest of this page.

## Pick an instrument

Each of the eight slots holds one instrument. Set its **Type** first:

| Type | Good for | Where to start |
|---|---|---|
| `Synth` | Basses, leads, pads: two oscillators into a filter | **Osc 1** > Wave and Octave, then **Filter** > Cutoff |
| `FM` | Bells, electric pianos, glassy tones | **Tone** > Ratio and Index, then **Index Env** > Decay |
| `Plucked` | Guitars, harps, kalimbas: a modeled string | **String** > Decay, Brightness and Pick Pos |
| `Drum` | Beats, from a kit of eight synthesized voices | Pick a **Kit**, then [stamp tiles](#drum-and-sampler-tiles-are-stamps) |
| `Sampler` | Up to eight [WAV samples](samples.md): beats, loops, voices | Pick a **Kit**, then [stamp tiles](#drum-and-sampler-tiles-are-stamps) |
| `MIDI Inst.` | Playing a synth on the other end of a cable | [MIDI](midi.md#play-outboard-gear) |
| `MIDI Drum` | Playing a drum machine on the other end of a cable | [MIDI](midi.md#midi-drum-tiles-are-stamps-too) |

You can switch types without fear: each slot remembers the settings of every
type you've used in it. Turn a Synth into an FM and back, and your Synth is as
you left it. Knobs, faders and LFOs you tied to the Synth wait for its return
too.

To start over, **Load Defaults** at the end of a type's page resets its settings
but keeps your samples and stamped tiles. **Slot Actions** has **Clone**, which
copies the instrument to the first empty slot, and **Reset**, which empties the
slot. All three ask first.

### Factory sounds

Starting points I liked enough to keep. Synth, FM and Plucked call them
**Preset**, Drum and Sampler call them **Kit**. Load one, then turn knobs until
it's yours.

Loading replaces the sound, filter and envelopes of that one slot. Its
loudness (**Gain** and the mixer), its route and your stamped tiles stay. A Drum
kit also puts every voice back in its usual place, so V1 is the kick again.

**Synth**

| Preset | What it is |
|---|---|
| Init | The honest blank page: a saw and a square through a gentle lowpass. |
| Round Bass | Warm, rubbery low end that sits under anything. |
| Acid Bass | One saw, one squelchy resonant filter, no apologies. |
| Saw Lead | Two detuned saws that actually sing a line. |
| Soft Pad | A soft cushion that blooms after short notes. |
| Bright Pluck | Sparkly and short, with a bright filter and a quick fade. |
| Brass Stab | Fat detuned saws with a brassy filter blip. |
| Organ | Two drawbars and a draft: clicky stabs, or held chords. |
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
| Clang | Detuned metal: gongs, pipes, the odd trash can lid. |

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

| Kit | What it is |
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

**Sampler kits** fill all eight sample slots: kick, snare, closed and open hat,
low and high tom, clap, and one extra.

| Kit | The extra in slot 8 |
|---|---|
| SDB Kit | An FM percussion hit. |
| Synth Kit | An 8-bit percussion hit. |
| Dist Kit | A cowbell. |

## Drum and Sampler tiles are stamps

On a Synth, a tile's position picks the note. On a Drum or Sampler you decide
what each tile plays, by stamping a sound onto it.

1. Pick a sound: **Voice** on a Drum, **Sample Slot** on a Sampler.
2. If you like, change its pitch with **Pad Tune** (-24 to 24 semitones) and
   **Pad Fine** (-100 to 100 cents), and its loudness with **Pad Level**.
3. Click **Assign** and press tiles. Each press stamps all of that onto the
   tile. *Shift* stamps the whole grid row, *Shift* + *Fn* the whole grid
   column.
4. *Back* finishes.

To change a tile, stamp it again. To clear it, press it once more with the same
stamp. A tile without a stamp stays silent.

**Accents and ghost notes.** A tile's Pad Level is `Base`, `High`, `Medium` or
`Low`. How hard each one hits is set under **Level**: **Base Vel** for Base
tiles, **Vel Levels** for the other three. Switch **Vel Levels** off and every
tile plays like a Base tile until you switch it back on.

No **Pad Level** in the menu? Switch on **Level > Vel Levels > Enabled**. The
factory patch's Sampler has it off.

**Melodies.** Stamp neighboring tiles with rising Pad Tune values and you have a
scale of cowbells. Or let the layer pick the pitch:

- **Follow Pitch** makes tiles play the note Link picks, so a sample can carry
  the tune. If the sample itself isn't a C, correct it with Pad Tune: Link's
  notes are measured from C4.
- **Follow Transp.** lets Play's Transpose page shift these tiles along with
  everything else. Off to start, because transposed kicks are an acquired
  taste.

## Shape each note

### Note length, envelopes and loops

**Note Mode** decides when a note ends:

- `oneshot` gives every note a set length. Synth, FM, Plucked and MIDI Inst.
  use **Gate**: 150 ms to start, or a note length that follows the tempo with
  **Gate Mode** on `note`. Samples play to their end.
- `hold` keeps the note going until its tile switches off or you let go. Use it
  for pads and drones.

Drums are always one-shot. Two more settings for one-shot notes:

- **Note Off:** `ignore` (the default) lets a note play out, `cut` ends it when
  its tile switches off.
- **Gate `Off`** lets a Synth, FM or Plucked note ring with no end of its own.
  Save it for sounds that fade by themselves, like a string.

**Envelopes** shape the note over time: Attack, Decay, Sustain and Release.
**Amp Env** moves the loudness, **Filter Env** the brightness (it needs the
filter's **Env Amount** off zero). A slow attack gives you swells; a short decay
with low sustain chops a loop into stabs. Samples start out untouched, exactly
as recorded.

**Loops** turn a sample into a sustained sound. Set the Sampler's Note Mode to
`hold` (loops do nothing in `oneshot`), then in the sample's **Edit** page:

- **Loop:** `forward` runs round and round, `Ping-Pong` goes back and forth.
- **Loop Start** and **Loop End** mark the part to repeat, in percent of the
  sample.
- **Loop Fade** smooths the seam of a forward loop (10 ms to start). Set it to
  `Off` if the loop has to be exactly its length.

**Start** on the same page skips a sleepy beginning, loop or no loop.

### Vel Scale and Vel Curve

These two tame a jumpy instrument without touching the pattern that plays it.
Both sit in the instrument's **Level** group; on a MIDI Inst. or MIDI Drum
they're on its own page.

- **Vel Scale** turns all velocities up or down, 0 to 200%.
- **Vel Curve:** `soft` evens out accents, `hard` widens the gap between quiet
  and loud, `linear` leaves them alone.

They have the last word on every note, whether it came from a layer, a finger
or a keyboard. To make single tiles louder instead, see
[Intensity](link.md#intensity-how-hard-a-tile-plays).

### Vibrato

A gentle pitch wobble brings long notes to life, the way a singer does it.
Every instrument except the two MIDI types has it. Switch on **Enabled**, then:

| Setting | What it does |
|---|---|
| **Depth** | How far the pitch swings, 0 to 100 cents (20 to start). 100 is a semitone, and a bit seasick. |
| **Rate Mode** | `Hz` for a free speed, `note` to follow the tempo. |
| **Rate** / **Rate Note** | How fast it wobbles: 0.5 to 12 Hz (5.5 to start), or one wobble per note value (1/16 to start). |
| **Phase Lock** | In `note` mode: on, all notes wobble together on the beat; off, each note starts its own. |
| **Delay** | Starts each note straight and fades the wobble in, over up to 2 seconds. Lovely on pads. |
| **Phase** | Where in the wobble a note starts: 0 is the middle heading up, 90 the top, 270 the bottom. With Phase Lock on, it's where the wobble is on the beat. |

In `note` mode the speed still stays between 0.5 and 12 Hz. If the tempo asks
for more or less, the wobble runs at its limit, off the beat.

There's also a **Vibrato** effect for the [FX
buses](#fx-buses-shared-effect-chains). That one wobbles everything on the bus
together; this one belongs to each note.

### Glide

Glide slides from one note into the next, for liquid basses and singing leads.
Synth, FM, Plucked and Sampler have it.

- **Time** is how long a slide takes, up to 2 seconds. It starts `Off`.
- **Mode** `always` slides into every new note. `legato` only slides when the
  notes overlap, so it needs Note Mode `hold` or a long Gate.

Chords slide too, each note to its neighbor in the next chord. Playing them on a
keyboard, though, your fingers never land at quite the same instant, so the
notes glide one after another.

### Unison

Unison stacks slightly detuned copies of every note: the old trick for big, wide
leads and pads. Synth, FM and Plucked have it.

- **Voices** is the number of copies, 1 to 4. At 1 it's off.
- **Detune** is how far apart they sit, 0 to 50 cents (12 to start).

Every copy uses up a voice. With 4 copies, two notes already fill the usual
limit of 8, so raise **Max Voices** if notes go missing. To thicken a Sampler, put
a Chorus on its bus.

### Max Voices

**Max Voices** is how many notes a slot can sound at once, 1 to 64 (8 to
start). When it's full, a new note fades out the quietest one. Turn it up if
chords or long tails lose notes. Set it to 1 for a bass or lead that plays one
note at a time.

All instruments share the board's muscle, so with a lot going on **CPU Guard**
may fade notes earlier; see
[Performance and live shows](performance-and-live.md#practical-performance).

## Mixer

Balance your instruments here, and decide which ones go through effects. Each
internal instrument has a **Mixer** with:

- **Volume** and **Pan**. The [Mix and Pan pages](play.md) set the same values
  from the grid.
- **Route:** `direct` goes straight to the main mix, `B1` to `B4` through that
  FX bus. On a bus the instrument takes the bus's pan, and gets its own back
  when you return to `direct`.

## FX buses: shared effect chains

A bus is a chain of up to three effects that any number of instruments can
share. There are four, under `Shape > FX Buses`.

1. Set an effect's **Type** in one of the bus's slots. It loads with sensible
   settings.
2. Set the instrument's **Mixer** > **Route** to that bus.
3. Turn the effect's **Mix** to taste, if it has one.

Sound runs through **Slot 1**, **Slot 2** and **Slot 3** in order, then the
bus's own **Volume** and **Pan**. All of the instrument goes through the bus;
there are no separate send levels.

| For | Effects |
|---|---|
| Space and echo | `Delay` (free or on the beat), `Reverb` |
| Movement | `Chorus` (shimmer), `Flanger` (swoosh), `Vibrato` (pitch), `Tremolo` (volume), `Auto Pan` (side to side), `Filter LFO` (brightness), `Wah` (vocal sweep) |
| Tone and level | `EQ` (three bands, ±12 dB), `Compressor` (evens out levels) |
| Grit | `Saturator` (soft warmth), `Distortion` (hard clipping), `Bitcrusher` (digital crunch), `Vinyl` (crackle and warp) |
| Surprises | `Glitch` (stutters) |
| Following another sound | `Duck`, `Gate`, `Filter Follow`, `Vocoder` (see [below](#let-one-sound-steer-another)) |

Like the instruments, an effect slot remembers each effect's settings when you
switch, and every effect ends with **Load Defaults**. You can fill all twelve slots,
but have a look at the
[performance table](performance-and-live.md#practical-performance) before you
ask a Raspberry to run them all.

### Keep effects on the beat

Echoes, wobbles and stutters can follow your tempo. Look for **Time Mode**
(Delay), **Rate Mode** (the Movement effects), **Slice Mode** (Glitch) or
**Release Mode** (Duck, Gate and Filter Follow), and set it to `note`. You then
pick a note value instead of a time or speed.

The Movement effects also get **Phase Lock**, on to start, which pins the wave
to the beat: a 1/4 Tremolo dips exactly on every beat. **Phase** moves the wave
around. At 270, the default, the beat gets the quietest, darkest or leftmost
point; at 90 it gets the opposite, so the Tremolo swells on the beat instead.
Switch Phase Lock off and the wobble keeps its speed but drifts.

Two things that may puzzle you:

- Each effect has a speed range. A note value outside it runs at the limit, off
  the beat.
- A knob, fader or LFO tied to the `Hz` or `ms` setting does nothing while
  `note` mode is on.

### Let one sound steer another

These four effects listen to a second sound, the **Source**. With **Source Tap**
on `Pre` they hear it even when it's muted in Play Mix, so a silent kick can
keep pumping. On `Post`, a muted source counts as silence: Duck stops dipping,
Gate stays shut and Vocoder has no words.

**Duck** makes room for the kick. Put a pad on Bus 1, add a `Duck` with your
kick instrument as Source, and the pad dips on every kick. That's the pumping
you know from dance music.

**Gate** does the opposite: the bus stays shut until the source gets loud. Hold
a big lazy pad, use your hats as Source, and the pad plays the hat pattern. If
it never lets go, turn **Threshold** up; if hats go missing, turn it down. A
**Release** of 30 ms chops, 300 ms breathes.

**Filter Follow** opens or closes a filter as the source gets louder. Try a saw
pad with your kick as Source, **Amount** 70 and **Center** around 500 Hz: every
kick makes it bark open. With Amount at -70 and Center at 3 kHz, the kick pushes
the pad under water instead. More **Q** makes it squelch.

**Vocoder** is the robot voice: the bus brings the notes, the source brings the
words.

1. Put a bright saw Synth playing chords on Bus 1, with a `Vocoder` in a slot.
2. Load a sample from the `Vocal` folder into a Sampler and make that the
   Source.
3. Leave **Source Tap** on `Pre` and mute the Sampler in Play Mix. Your chords
   do the talking.

**Shift** makes the voice smaller or larger without changing the notes, and
**Noise** makes S and T easier to hear. Silence? It needs both sounds playing.
No words handy? A drum loop turns the chords into a rhythm machine.

## Global FX: the finishing touch

`Shape > Global FX` has two effect slots for the whole mix: `Vinyl`, `EQ`,
`Compressor`, `Saturator`, `Distortion` or `Bitcrusher`. A touch of `Saturator`
or `Compressor` glues the layers together. `Distortion` and `Bitcrusher` hit
everything at once here, so go gently.

## A patch to try

The ideas from this page in one small patch: a beat, a melody
that wanders, and echoes that stay out of the kick's way.

1. **The beat.** Save what you have, then start clean with
   `System > Maintenance > Reset > Empty Patch`. Set Layer 1 to `sequencer` and
   Inst 1 to `Drum`. Stamp a kick, snare and hat onto a few tiles, press *Back*,
   then press those tiles to light them: stamps pick the sound, lit tiles play
   it.
2. **The melody.** Set Layer 2 to `boids` and Inst 2 to `Synth`, with Route
   `B1`. In Layer 2's Link settings, pick the Note Mapping Scale
   `Minor Pentatonic` and switch on **Filter Cutoff** under X Axis, so the flock
   opens the filter as it flies across.
3. **The echoes.** On Bus 1, set Slot 1 to `Delay` with a note length and Slot 2
   to `Duck` with `I1` as Source.
4. **The drift.** In `Link > Mappings > LFOs > LFO1`, target Bus 1's delay mix
   and switch on **Enabled**. **Period** and **Depth** appear: set them to `1/1`
   and around 30%. Now the echoes never sit still.
5. Press *Play*, and nudge it from there.

[Link: going deeper](link.md) explains Note Mapping, the X Axis and the LFOs.

## The whole path, in detail

The full trip from a tile to your ears, including where bends and the Play pages
reach in. You don't need it to make music, but it helps when something sounds
different from what you expected.

![Detailed tile-to-audio flowchart: Build, Link, Shape and Play, with the bend path, CC In and the Play page inserts](print/tile-to-audio-flow.svg)
