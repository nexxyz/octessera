# Changing the sound

A behavior only moves tiles around. Three more stops turn that motion into
music:

1. **Link** decides which tile changes count as notes, which instrument they
   go to, what pitch they get, and what else the grid position steers.
2. **Shape** decides what those notes sound like: the instrument, its
   settings, and where its audio goes.
3. **FX buses and Global FX** color the sound on its way out.

This page is about the last two: the sound itself. The shipped patch already
has Link set up, so you can change its sounds without touching Link. When
you want to change which tiles play and how, [Link: going deeper](link.md)
has the details.

Every row in these menus has its own context help on the instrument (hold
*Shift* + *Fn* and click *Main*). This page is the map; the help is the street
view. MIDI gear has its own page: [MIDI](midi.md).

![Where Shape sits on the way from tile to sound: the Shape area, highlighted in blue](print/flow-simple-shape.svg)

The [whole path, in detail](#the-whole-path-in-detail) is further down.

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

**Presets and kits.** Synth, FM and Plucked have a **Preset** list; Drum and
Sampler have a **Kit** list. Loading asks first and only changes that slot:
it swaps the sound, filter and envelopes but leaves that type's Gain alone,
so a quiet Synth stays quiet when you try another Synth preset. Each type
keeps its own Gain, though: load a Sampler kit onto a Synth slot and it plays
at the Gain the slot last had as a Sampler (100%, the recorded level, if it
never was one). Mixer Volume stays put either way.

### Factory sounds

The Synth, FM, Plucked and Drum lists start with a plain default (Init, or
Default for Drum), and the rest are starting points I liked enough to keep.
The Sampler kits are all full kits, with no plain default. Load one, then turn knobs
until it's yours. A Drum kit puts every voice back on its usual Sound (V1 is
the kick again, even if you'd swapped it), so your stamps keep their jobs.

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

**Sampler kits**

Each fills all eight slots: kick, snare, closed and open hat, low and high
tom, clap, and one extra.

| Kit | The extra in slot 8 |
|---|---|
| SDB Kit | An FM percussion hit. |
| Synth Kit | An 8-bit percussion hit. |
| Dist Kit | A cowbell. |

### Vel Scale and Vel Curve: the last word on velocity

Every instrument has its own pair, in its **Level** group (a MIDI slot shows
them among its own rows). They act last, after Link's
[Intensity](link.md#intensity-how-hard-a-tile-plays) and the tile levels, on
every note the instrument plays, whether a layer, a finger, an Arp turn or a
keyboard key sent it. **Vel Scale** multiplies: 100% leaves the velocity
alone. **Vel Curve** tames accents (*soft*) or widens the gap between quiet
and loud (*hard*). So you can calm down a jumpy bass and leave the drums as
wild as they are. Vel Scale is also a nice one for a CC knob.

### Mixer

Each internal instrument's **Mixer** has **Route** (`direct` to the main mix,
or `B1` to `B4`), **Volume** and **Pan**. A slot routed to a bus takes its pan
from the bus: buses take their instruments in mono, so a bused slot's Pan row
steps aside and Play Pan moves the bus's pan instead. The slot keeps its own pan
for when Route goes back to `direct`. Play Mix and Play Pan edit the same values.

### Vibrato

Every internal instrument (Synth, FM, Plucked, Drum and Sampler) has a
**Vibrato** group just under its Bend rows: a little pitch wobble that each
note runs on its own, the way a singer or a violinist does it, or, locked to
the tempo, riding the beat.

- **Enabled** switches it on. It starts off, and off costs nothing at all.
- **Depth** is how far the pitch swings either way, in cents (0 to 100, 20 to
  start). A hundred cents is a semitone, which is about where it stops being
  expressive and starts being seasick.
- **Rate Mode** picks how you set the speed: **Hz** (the start) or **Note**.
- **Rate** is how fast it wobbles in Hz mode, 0.5 to 12 Hz (5.5 to start).
  Switch back from Note and it keeps the speed the note had.
- **Rate Note** takes its place in Note mode: one wobble per note value, from
  1/32T to 1/1 (1/16 to start), so the wobble follows the tempo. It stays
  between 0.5 and 12 Hz, so a note the tempo would push outside that just
  wobbles as fast (or slow) as it can, running free and off the beat until the
  tempo lets it back in, then eases back onto the beat. That happens sooner
  than you might think: a 1/32T runs free above 60 BPM, a 1/32 above 90, and a
  1/1 below 120.
- **Phase Lock** shows under Rate Note and starts on. Locked, every note
  of the slot wobbles together on the beat, however late you play it, and
  Phase slides the wobble against the beat. Change the note, the Phase, the
  mode or the lock while notes ring and they ease onto the new beat within
  about a second and a half instead of jumping.
  Unlocked, each note starts its own wobble over, as in Hz mode.
- **Delay** lets each note start dead straight and then fades the wobble in
  over that long, up to 2 seconds. Long pads love a few hundred ms here. A
  change reaches the next notes you play; ones already sounding keep fading in
  the way they started.
- **Phase** is where each note's wobble begins, 0 to 360 degrees: 0 starts in
  the middle heading up, 90 at the top, 270 at the bottom. Every note starts
  over at Phase, so a chord's notes wobble together. With Phase Lock on it is
  where the wobble sits against the beat instead, and ringing notes ease over
  to it.

This is not the **Vibrato** effect on an FX bus: that one is a single LFO
wobbling everything on the bus together, while this one lives inside each note
and starts over with it (or, locked, rides the beat).

Vibrato rides on top of Bend, so the wheel, the Transpose strip and a Link
Bend lane still work while it wobbles, and it stays inside the instrument: no
pitch bends go out over MIDI because of it. On a Drum kit it bends every hit,
which is mostly silly on a hi-hat and lovely on a long, boomy tom. Depth and
Rate make good LFO or Aux targets if you want the wobble to breathe.

### Glide

Synth, FM, Plucked and Sampler slots have a **Glide** group right after
Vibrato: portamento, the slide from one note into the next.

- **Time** is how long each slide takes, Off (the start) up to 2 seconds. The
  slide takes the same time for a semitone as for an octave, and it moves
  evenly through the notes on the way.
- **Mode** decides when to slide. `always` glides every new note, even after
  the last one has finished. `legato` only glides into a note that starts while
  another one is still held, so it wants Hold mode or a long Gate; detached
  notes start clean, which is great for sliding only where the notes touch.

Glide thinks in chords. Notes that start together are one chord, and the next
chord slides over from it note by note, lowest from lowest, next from next. If
the new chord has more notes, the extras slide in from the nearest old one, and
a single note slides from whichever note of the last chord is closest, which
for a melody is simply the note before. It works the same whether the note
comes from a step, an Arp, a Delay copy, the Looper, a press on the grid or a
MIDI keyboard. The slot keeps listening while Glide is off, so the first slide
after you turn it on starts from the last notes you played. Stop, Panic, a
patch load or a new Type wipe that memory, so the next note starts clean. One
catch on the
keyboard: your fingers never land a chord on exactly the same instant, so a
played chord glides one note at a time. The Drum kit skips Glide; its Sweep
Pitch already does the swoopy thing.

### Unison

Synth, FM and Plucked slots also get **Unison**, after Glide: every note
plays as a little stack of detuned copies, the old trick for big, wide leads
and pads.

- **Voices** is how many copies each note plays, 1 to 4. At 1 (the start) it
  is just the plain note.
- **Detune** is how far apart the outermost copies sit, 0 to 50 cents (12 to
  start). The copies are spread evenly around the note. Synth and FM copies
  each start their wave at their own point, and Plucked copies each get their
  own pluck, so they shimmer instead of starting in lockstep.

The copies share out the note's level, so a stack plays about as loud as one
plain note. At Detune 0, where they never drift apart, their starting points
are picked so 3 or 4 copies keep the level and tone of one note (within 1 dB,
no low harmonic more than 3 dB down). Two copies can't manage both at once, so
they start nearly together and come out up to 3 dB louder. Each copy is a real voice, though, so it counts against the slot's
**Max Voices** and the CPU Guard budget all instruments share: at 4 Voices,
two notes already fill a slot at the starting 8 Max Voices, and a bigger chord
steals older notes the way any extra note does. When a note has to make way, all its copies go together, and a
note never sounds with only some of its copies, so nothing is left humming
detuned on its own. Vibrato, Glide and Bend move every copy. The copies all sit
where the slot is panned rather than spreading out; for width, add a Chorus or
lean on a bus's own spread. The Sampler has no Unison; a Chorus on its bus does the same
thickening.

### Max Voices

Every Synth, FM, Plucked, Drum and Sampler slot has **Max Voices**, after
Unison: how many voices the slot plays at once, 1 to 64. It starts at 8, a
full row of tiles, which is plenty for a scanning line; 64 is the whole grid
sounding at once. At 1 the slot plays mono, each new note cutting off the
last. A note's Unison copies always fit, so at 4 Voices and Max Voices 1
you still hear one whole four-copy note at a time. When a slot is full, a new
note fades out the slot's quietest voice (Unison copies count, and leave
together). Turn it down while notes ring and
the extra voices fade straight away. Max Voices saves with the patch, and you
can bind it the same ways as Unison Voices.

**System > Audio > CPU Guard** still has the last word across all instruments,
so a slot at 64 only gets 64 voices when the board has room for them; see
[Performance and live shows](performance-and-live.md#practical-performance).

**Each type remembers its own settings.** Flip a slot from Synth to FM and back,
and your Synth comes back just as you left it; a type you've never used starts
from its defaults. Anything you bound to the Synth's rows (an Aux turn, a fader,
an LFO...) waits quietly while the slot plays something else, and the switch
tells you how many bindings just went to sleep. The **Defaults** row at the end
of each type's page puts that type's settings back to their defaults, after
asking; your loaded samples, stamped tiles, a MIDI slot's Enabled and Channel
and the other types stay put.

**Slot Actions** at the bottom of a slot has **Clone**, which copies the slot
to the first empty one (with its MIDI output off), and **Reset**, which empties the slot (Type goes back to none) so you can
start it fresh. Both ask first.

### Drum and Sampler tiles are stamps

A Drum or Sampler has a pad for every grid tile, one to one, and a tile plays
what's stamped onto its pad, not Link's pitch.

1. Pick the voice (Drum **Voice**) or sample (**Sample Slot**).
2. Set **Pad Tune** (-24 to 24 semitones), **Pad Fine** (-100 to 100 cents)
   and **Pad Level** (Base, High, Medium or Low).
3. Click **Assign** and press tiles. Each press copies those values onto the
   tile's pad, like a rubber stamp. *Shift* stamps the whole row, *Shift* + *Fn* the
   whole column. **Back** finishes.

Want a chromatic row? Stamp each tile with the next Pad Tune. Want a ghost
note? Stamp it Low. High, Medium and Low tiles play at the **Level > Vel
Levels** velocities (a new Sampler or Drum starts with **Vel Levels > Enabled**
on; the factory patch's Sampler has it off); Base tiles play at **Base Vel**. Switch Vel Levels off and every tile
plays like a Base tile again, without forgetting its level: switch it back on
and your ghost notes return. To change a tile, stamp it again; pressing a tile
that already matches exactly clears it. Everything else (Tune, Gain, Filter)
stays slot-wide, and loading a kit swaps the sounds but keeps your stamps.

- **Follow Transp.** lets Play's Transpose page shift these tiles too. Off by
  default.
- **Follow Pitch** makes the tiles play Link's note, measured from C4. Pad
  Tune then says how far to nudge the sample so it sounds like a C4: stamp a
  bass hit with `-5` and it follows Link's melody from the G below. Drums can
  do it too, for tuned toms that wander with the tune.

### Note length, envelopes and loops

- **Note Mode.** `oneshot` gives each trigger a finite note: Drum and Sampler
  tiles play their sample through, and Synth, FM, Plucked and MIDI Inst. slots
  hold each note for their **Gate** (150 ms to start with, or a note length
  with **Gate Mode** `note`; a MIDI Drum has the same Gate rows, starting at 100 ms). On Synth,
  FM and Plucked, Gate `Off` lets the note ring with no release of its own, so
  save it for sounds that end by themselves. A MIDI Inst. has no `Off`: its
  note would hang on your synth until Panic. `hold` keeps a note sounding until a note off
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

## FX buses: shared effect chains

`Shape > FX Buses` has four buses. Each runs **Slot 1 → Slot 2 → Slot 3** in
order, then its own **Volume** and **Pan**, into the main mix. Route an
instrument through a bus with its **Route**: all of its sound goes through, and
each effect's **Mix** sets how wet. There are no parallel aux sends.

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
| `Duck` | Turns this bus down when another instrument or bus is loud | `Gate` | Lets this bus through only while another one is loud |
| `Filter Follow` | Filter that moves with another sound's loudness | `Vocoder` | Makes this bus talk with another sound's voice |
| `None` | Passes sound through | | |

Slots remember their effects the same way the instrument types do: switch a
slot from Delay to Reverb and back and your echoes are still dialed in, and each
effect's page ends with its own **Defaults** row.

**Duck** is the pumping trick. Put a pad on Bus 1 with `Duck` sourced from
your kick instrument, and the pad breathes in time. With **Source Tap** on
`Pre` the duck listens before the kick's fader, so you can mute the kick in
Play Mix and keep the pad pumping to a ghost kick. Pick `Post` if a mute
should stop the pumping too.

**Gate** does the opposite: its bus stays shut until another sound gets loud.
Hold a big lazy pad on Bus 1, give the bus a `Gate` sourced from your hats, and
the pad plays the hat pattern without you programming a single note of it.
If the pad never lets go, turn **Threshold** up; if hats go missing, turn it
down. Then play with **Release**: 30 ms chops, 300 ms breathes, and a `note`
keeps it in time. Mute the hats in Play Mix and, with **Source Tap** on `Pre`,
the pad keeps their rhythm to itself.

**Filter Follow** is a filter with someone else's foot on the pedal: the louder
its source, the further it moves from **Center**. Put a bass or a saw pad on
Bus 1 with a `Filter Follow` sourced from your kick. With **Amount** at 70 and
Center around 500 Hz, every kick makes it bark open. Now turn Amount to -70 and
Center up to 3 kHz, and the kick pushes it under water instead: like a Duck,
but in color rather than volume. More **Q** makes it squelch.

**Vocoder** is the robot voice. This bus brings the notes, the **Source** brings
the words. Put a bright saw Synth holding chords on Bus 1, load one of the
samples from the `Vocal` folder into a Sampler, and pick that Sampler as the
Source. Mute the Sampler in Play Mix, leave **Source Tap** on `Pre`, and your
chords do the talking. No words handy? A drum loop as the source turns the same
chords into a rhythm machine. **Shift** makes the voice smaller or larger
without touching the notes, and a bit of **Noise** gives a dark carrier its S
and T back. If nothing comes out, check that both are playing: it needs a
carrier and a voice.

The wobbly ones (Tremolo, Vibrato, Chorus, Flanger, Filter LFO, Wah and Auto
Pan) have a **Rate Mode**, just like the Delay's Time Mode: `Hz` for a free
speed, `note` to tie it to the tempo, from a twitchy 1/32T up to one slow swing
every eight bars. Each wobbler has a speed range, and a note the tempo pushes
outside it runs at the limit, off the beat, until the tempo brings it back. In note mode **Phase Lock** (on to start) also pins the wave
to the beat, so a 1/4 Tremolo dips exactly on every beat and stays there when
you change the tempo or hit Start. Every wobbler sits at its low point on the
beat: quietest, darkest, as far left as it pans, or (Vibrato, Chorus, Flanger)
at its shortest delay, gliding through its natural pitch. That's **Phase** 270,
and Phase (right under the lock, while it's on) reads just like the instrument
Vibrato's: 0 the middle heading up, 90 the top, 270 the bottom. Set it to 90
and the Tremolo swells on the beat instead of dipping, and the Auto Pan lands
hard right. Vibrato, Chorus and Flanger are the odd ones out: they wobble a
tiny delay, so their pitch peaks at 180 and dips at 0. Flip the note, the lock
or the Phase mid-groove and it eases onto the new grid within about a second
and a half instead of jumping. Nudge the Phase back a little on a slow sweep
and it just dawdles until the beat catches up; send it back further and it
hurries on round to meet the beat instead, whichever gets there sooner.
Turn it off and the wobble keeps the speed but wanders off on its own.
A knob, fader, CC, X/Y or LFO bound to the Hz row (or a Delay's ms Time) while
note mode hides it does nothing. When you switch back, a CC or X/Y lands the
value it holds at once; a knob or fader turned meanwhile left no trace, so you
get what the note was playing.
Glitch's **Slice** and the **Release** of a Duck, Gate or Filter Follow can follow
a note too, which makes for a very tidy pump.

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

## The whole path, in detail

Here's the full trip from a tile to your ears, with the bend sources, the
per-voice extras and where each Play page reaches in. You don't need any of it
to make music, but it's handy when something sounds different from what you
expected and you want to know which stop to check.

![Detailed tile-to-audio flowchart: Build, Link, Shape and Play, with the bend path, CC In and the Play page inserts](print/tile-to-audio-flow.svg)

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
[Link: going deeper](link.md) explains Note Mapping, the X Axis and the LFOs.
