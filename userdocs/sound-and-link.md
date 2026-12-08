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
view.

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
`note on` or `note off`). *When* it plays is up to the tile it comes from:
see Delay Stamps below.

Hold fires at every step for each tile that stays lit. The play behaviors
(`keys`, `looper`, `sequencer`) and the games make their own events, so Hold
stays quiet on them. No switch silences a layer's own events; the rows decide,
so set a Trig to `none` to quiet one.

Your fingers take a shortcut. A press you play live goes straight to the
layer's **Live Inst**, like a key on a keyboard: it sounds the moment you
press, playing, paused or stopped. On a `hold` slot it keeps sounding while
you hold it and stops when you let go, so a quick tap is exactly as long as
your tap. A `oneshot` slot, which is most of the factory patch, plays the
note like any other one-shot: its Gate, or the whole hit or sample, and
letting go only stops it early when **Note Off** is `cut`. The events above
don't get a say: no Inst, Trig, stamp
Delay or trigger probability. It still
takes the layer's notes and pitch steps, Play's Transpose, velocity and X/Y
moves, and the Arp and the Retrig of the tile's Delay
Stamp play along while you hold the key:
the Retrig chops the rest of the step after your press into even hits (any
that would land in the clock pulse you pressed in are skipped), and
letting go drops the copies still to come. While stopped there are no Retrig
copies, but the Arp keeps playing what you hold. A closed trigger gate quiets
the layer's own events but never your fingers.

Keys and the Looper always play your presses live (Keys at Quantize `step`
waits for the next step and plays through the events instead). **Note Preview**
decides it for everything else: on, a press on a sequencer or a living world plays its
tile live too, even while the layer scans; off, a press just changes the grid,
and the layer's next step plays each pressed tile's change since before your
press, so a tile that ends where it started plays no On or Off. Anything else a
press changes (a star it puts out, a neighbor it wakes, a lit tile it puts
out) plays at the next step either way, so a sounding tile you switch off
still ends its note. The games never play presses live. Picking a behavior sets Note
Preview for you (and Scan Mode too): the step sequencers scan left to right
with it on, the living worlds play directly with it on, and Keys, Looper, None
and the games play directly with it off. Change either afterwards and it stays
put until you pick another behavior.

**Live Inst** starts on the layer's own slot (Layer 1 plays I1, and so on).
Set it to `none` and your presses only change the grid.

Think of every instrument as having a keyboard. A note on presses a key (the
note as Link played it, before Play's Transpose) and a note off lets that key
up, whoever sends it: another layer, Keys, a MIDI keyboard or the Looper. The
first note off ends the note. Press a key that's already down and it plays
again: a `hold` instrument stops the old note first, a `oneshot` one just hits
again. A note off for a key nobody holds does nothing at all. If one tile lets
go of a key just as another presses it on the same step, the let-go comes
first, so the new note always sounds.

Nothing lets a key up behind your back, so a note that never gets its note
off keeps going. The default pair, On to `note on` and Off to `note off`,
covers the everyday case. If you send Hold to a `hold` instrument and nothing
sends that pitch a note off, it drones on until you change something, and it
re-strikes on every step while its tile stays lit. Sometimes that's exactly
the point.

Turn **Root**, **Scale**, **1st Note** or the pitch steps while notes hang and
the layer lets go of every note on its instruments at its next step, so
nothing is left stranded on a pitch the grid no longer plays. A tweak that
moves no pitch (the chromatic set doesn't care about Root, say) leaves them
alone.

### Scanning: a playhead over the grid

Under **Scanning**, set **Scan Mode** to `scanning` and the layer gets a
line that sweeps rows or columns (**Scan Axis**, **Scan Dir**) at the
**Scan Unit** rate, from `1/32T` up to `1/1`. With `columns` the line is a
column moving left to right, with `rows` a row moving bottom to top; each
spot along the line in its section is a lane. **Sections** (1, 2, 4 or 8) cuts the
grid into strips and the scanner just walks through every section in turn,
triggering events as the tile mapping says: with `columns` and 2 sections it
sweeps the bottom half left to right, then the top half, so an 8x8 grid with
two sections plays like a grid 16 steps long and 4 tiles tall.

A scan plays the same **Events** rows as the grid does, it just reads them
differently. Each tile the line reaches is compared with the tile at the same
spot along the line one step before:

| Before | Now | Fires |
|---|---|---|
| dark | lit | On |
| lit | lit | Hold |
| lit | dark | Off |
| dark | dark | nothing |

The comparison carries on across the wrap: the first step of a lap is
compared with the last step of the one before. On a Sequencer page turn the
new page's first lit column plays its On even after a lit column, and the old
page's notes still get their Off. Say one row is lit
at columns 1 to 3 and 6: that's On at 1, Hold at 2 and 3, Off at 4, On at 6
and Off at 7, lap after lap.

So with just **On Trig** at `note on`, a run of lit tiles sounds once, at its
start. Set **Hold Trig** to `note on` too and every lit step sounds, which is
what a drum line usually wants. On a `hold` instrument, On starts a note and
Off ends it, so a run plays like a piano-roll bar, as long as the pitch stays
the same along the line.

**Lanes** picks how each lane of the scan plays. `poly`, the default, lets
every tile play its own note, so with pitch steps along the line notes pile up
into a wash, which can be lovely (on a `hold` instrument, `mono` is usually
what you want). `mono` makes each lane a little monosynth: every new note
replaces the lane's last one, and an Off ends whatever the lane is playing,
sample and all, so a lit row becomes a melody and a few lit rows become moving
chords.

Flip **Scan Dir** whenever you like: nothing stops, the line just turns round
where it is. **Scan Unit** only changes the speed. Switching the scan on or
off, a new **Scan Axis**, **Sections** count or **Lanes** setting starts over
with a clean slate: the layer lets go of its notes first. Delay Stamps
live inside one scan step. While a layer scans, its grid changes play nothing on their
own; only the line does (and your presses, with Note Preview on).

Scanning suits slow, sculptural worlds like `dla`, `coral` and `vines`: their
shape becomes a sequence instead of a trickle of birth events.

### Note Mapping: which pitches

**Note Mapping** keeps a layer in key:

- **Scale** picks the note collection: Scales (Chromatic, Major, Natural Minor,
  Harmonic Minor, Dorian, Mixolydian), Chord Tones (triads, sus, sevenths,
  ninths), Pentatonic (including Hirajoshi-, In Sen- and Iwato-like sets) and
  Symmetric (Whole Tone, two Octatonics).
- **Root** sets the key.
- **1st Note** is where pitch counting begins.
- **X Steps** and **Y Steps** move the pitch by that many notes of the set per
  tile to the right or up (-16 to 16), so `1` walks up the scale and `-1` walks
  down it. `Off` leaves that direction out of the pitch. While an axis steps,
  its **X Restart** or **Y Restart** turns scan sections into little grids of
  their own: each section counts from its own edge, so they all play in the
  same register. It works on the axis the sections split (Y for column
  sections, X for row sections).
- **Low Note** and **High Note** fence the range, and **Out of Range** decides
  what happens at the fence: `clamp` stops at the edge, `wrap` folds back
  round.

Chord Tones sets are lovely on busy layers. Everything that sounds belongs to
one chord, so even chaos sounds like it meant it.

Sometimes you want a tile to play one particular note, scale or no scale.
Switch **Mode** from `Scale` to `Stamp` and the layer forgets about sets and
ranges: pick a **Tile Note** and a **Tile Level**, open **Assign**, and press
tiles to stamp that note on them, just like stamping samples onto a Sampler
(*Shift* does a row, *Shift* + *Fn* a column, and pressing the same stamp again
clears it). Each stamped tile plays exactly its note, at the trigger's own
velocity for `Base` or at the layer's **Vel Levels** for `High`, `Medium` and
`Low`. Tiles you leave unstamped stay quiet, which is half the fun: the
behavior keeps bubbling away over the whole grid, but only the tiles you
marked get to sing. Lay out a bass riff exactly where a `bounce` ball lands, or
a few drum notes on a melodic synth. Play Transpose still moves everything,
and switching back to `Scale` finds your old settings where you left them.
On a scanning layer, `mono` **Lanes** always end a lane's last note as the line
moves on, gaps and all. In `poly` lanes, give each lane one note and stamp it
whole (*Shift* stamps a row, *Shift* + *Fn* a column, so that's one press per
lane); a gap or a different note inside a lane can leave a held synth or MIDI
note ringing until the lane plays that note again.

### X and Y: position steers the sound

**X Axis** and **Y Axis** turn where a tile sits into how it sounds (the pitch
steps live in Note Mapping). Each lane has its own **Enabled** switch.

- **Velocity**, **Filter Cutoff** and **Filter Res** map position onto a
  **From** to **To** range, with a **Curve** and a small **Grid Offs** nudge.
- **Slot 1** and **Slot 2** can drive any mappable parameter (an FX mix, a
  synth's detune, a bus volume), each with its own **Invert** row.

A `boids` flock drifting right can open a filter while a `wave` on another
layer makes the delay bloom.

### Delay Stamps: a little echo, tile by tile

**Delay Stamps** are four rubber stamps for time. Each one holds a **Delay**
and a **Retrig**. Delay nudges an event later inside the layer's step, by a
fraction of it: `1/8` through `7/8`, with triplet-friendly `1/6`, `1/3`, `2/3`
and `5/6` in between. It follows the swing too, so `1/2` on an off-beat lands
halfway through that swung step. Retrig (Off, or 1 to 8) chops whatever is
left of the step after the Delay into even hits: Retrig 1 plays the event
twice, Retrig 3 four times, a little ratchet. That's how a slow layer stepping
in eighths can still sprinkle a hihat between its steps.

Press **Assign**, then press tiles to paint them: each press steps a tile
through no stamp, then stamps 1 to 4 (blue, magenta, yellow, green), *Shift*
paints a row and *Shift* + *Fn* a column, and *Back* gets you out. The stamp
rows show their values, like `Stamp 2  d1/4 r3`, so you can tell them apart at
a glance.

Everything a painted tile plays, its On, its Hold and its Off, waits for its
stamp and repeats with it. Unpainted tiles play right away. So one corner of a
`life` colony can stutter in triplets while the rest plays straight, and a
scanned row can drag its last two steps a little late, all without touching
an effect. On a scan the tile under the line decides: the lit tile for an On,
the dark tile for an Off. Copies keep their velocity, and they never roll the
probability dice again: when a note makes it through, its echoes do too.

Whatever you set, everything a tile plays lands before the layer's next step,
so a tile never trips over the one after it. Think of each tile as a key:
while it's down its copies keep coming, and the moment its Off lands, whatever
it still had waiting is dropped. (Send the Off to a different instrument and
the first one never hears about it: its copies carry on.) On an external MIDI
clock the hits snap to the incoming clock pulses, a little coarser but always in order; a hit due in
the very last pulse before the next step plays a touch early on that pulse
instead of bumping into the step.

Whatever you play live (a Keys or Looper press, Note Preview, a MIDI keyboard)
never waits: it sounds the moment you press, painted tile or not. Its tile's
Retrig chops the rest of the step after your press while you hold the key and
stops when you let go, so a quick tap plays just itself. A MIDI key takes the
stamp of the tile the layer's mapping plays the note on (the one its Looper
records); a note off the scale,
on no tile at all, never repeats.

Patches made before Delay Stamps existed (0.8.15 and older) load with their On
event's old Delay and Retrig in stamp 1, painted on every tile, so they keep their bounce. The
Hold and Off Delay and Retrig are dropped: from then on an Off waits and
repeats just like its On, whatever it did before. Say the On waited 3/8 and the
Off didn't wait at all; now the Off waits 3/8 too, so each note ends 3/8 later
and plays its full length.

### Trigger probability: not every time

**Trigger Prob. > Mode** decides which triggers get through:

- `100%` lets them all through and `0%` blocks the layer.
- `custom` uses a per-tile map you paint with **Assign**. Each press
  cycles a tile through zero, low, high and full (the colors are in the
  [cheat sheet](controls-cheat-sheet.md#assignment-modes)); *Shift* paints a
  row and *Shift* + *Fn* a column.
- **Low Prob** and **High Prob** set what "low" and "high" mean, in percent.
- **Prob Note Off** decides whether note-offs roll the dice too. It starts
  off, so a held note always gets its release, even at `0%`. Turn it on
  if you like notes that sometimes forget to stop.

Play's **Trigger Gate** page sets the same mode from the grid, and the patch
saves whatever it was left on.

### Arp: notes in a line instead of a lump

**Arp > Mode** takes the keys a layer holds down and plays them one at a time:
`up`, `down`, `bounce`, `outside in`, `rotating`, `random`, `octave spread` or
`strum`. `direct` and `chord strike` strike the whole bunch together on every
turn instead; `none` leaves Link alone.

- The Arp sits between the layer and its instruments, like an arpeggiator
  box between a keyboard and a synth: while it's on, the layer's notes go to
  the Arp, and the Arp plays the instrument. Each instrument a layer plays
  gets its own Arp, and it only ever hears its own layer.
- It plays whatever is down right now. A tile is down from its On to its Off,
  a finger while you hold it, a MIDI key while you keep it pressed. Hold a
  chord and off it goes; add a finger or lift one and the pattern changes on
  the fly, without losing its place. A single key just repeats, or climbs
  with **Octaves**. Only when everything has let go does the pattern start
  over from its first note.
- On a layer that doesn't scan, every lit tile joins in, so a busy Life world
  makes a long sweep. A scanning layer hands the Arp the column under the
  line: with a **Speed** faster than the Scan Unit, each column ripples
  through its notes inside its own step. If it gets too busy, slow the Speed
  down or calm the world; there's no cap.
- **Speed** is a note value, from `1/64` up to a whole `1/1`, triplets
  included; the factory setting is `1/16`. **Timing** `synced` keeps the
  turns on the beat grid, swung like the layer; `free` starts the grid the
  moment the first key goes down, which feels nice for playing by hand.
- Stopped or paused? The Arp still plays what you hold, at the patch's
  tempo, and once you press Play a synced Arp falls into the beat.
- **Gate** sets how long each turn sounds, as a share of the Speed. Drum and
  Sampler pads keep their own length (a hit is a hit), and a MIDI Drum plays
  its Gate.
- **Octaves** stacks copies an octave, two or three up before the mode orders
  the keys: `up` with Octaves 1 climbs C E G and then the same an octave
  higher. `octave spread` keeps each note with its octaves instead. Drum and
  Sampler pads and MIDI Drum notes get no copies: a kick an octave up is still
  a kick, and a sample stays the sample you hit.
- A tile's Delay Stamp decides when its key joins. With the Arp on, the
  stamp's Retrig strikes nothing by itself: inside its step each hit lets its key into the Arp for the Gate of
  the gap to the next hit, a little rhythmic gate on the pattern that shows at
  fast Speeds, and after the last hit the key simply stays in while it's
  down.
- A key that no Off ever reaches stays down until you press Stop (or the
  layer drains), just as a held note with no Off keeps sounding: a `oneshot`
  note with its Off at `none` loops forever. Lovely as a drone, startling by
  accident.
- Turn any of these while you hold a chord, by hand or from a CC, an LFO or
  the X/Y pad, and the Arp plays the new settings from its next turn, the way
  an arpeggiator's knobs do. The X/Y velocity and filter lanes follow along
  too.

### Tempo and swing

Tempo, swing and the LFOs live in **Link** below the eight layers, not under
a layer; the LFOs sit in **Mappings** with the Aux and MIDI CC In slots.

- **BPM** (`Link > BPM`) sets the tempo, 40 to 240. The shipped patch runs
  at 120.
- For a quicker grab, hold *Fn* and press the fourth tile up in the right-hand
  column: the **Tempo** Play page. Its top five rows are tempo tiles from 50
  to 240 BPM, the top-left one is Tap, and the row below nudges by -4 to +4.
- To follow another device's clock instead, set
  `System > MIDI > Sync / Clock > Sync` to `external` and switch **Clock In**
  on.
- **Swing A** and **Swing B** set the swing ratio: how long each beat's first
  eighth lasts against its second. `4` and `4` is straight, `5:3` is a lazy
  shuffle, `3:5` rushes the offbeat. Steps land exactly on the ratio, even
  between clock pulses. Following an external MIDI clock, a swung step waits
  for the first clock pulse at or after its spot instead, since nobody tells
  us when the next pulse will come. External MIDI clock out stays straight.
  A new ratio kicks in at the next beat, so twisting it mid-beat won't flam.
  The Tempo Play page has both rows on the grid.
- BPM and both Swing rows are targets too, under **Link** in the usual list. Put
  the tempo on a CC knob or the XY pad and it goes where you leave it, saved
  like any other setting. Put it on an LFO and the music breathes faster and
  slower around the BPM you set, which stays put. Under an external clock the
  other device keeps the pace, so a tempo knob only changes the BPM row and a
  tempo LFO sits still.
- **Mappings > LFOs** has eight global sine LFOs. Pick a **Target** (the list only
  offers parameters that are safe to wobble while playing), switch it
  **Enabled**, then set a **Period** in note lengths (up to eight bars) and a **Depth**. An LFO adds its
  wobble on top of anything else steering the same parameter. A switched-off LFO keeps counting
  along with the music, so when you switch it back on it comes in right where it would have been.
- Each layer's **Seeded** row makes trigger probability and random arp orders
  repeatable; see [Seeds](behaviors-and-play.md#seeds-surprises-you-can-keep).

### MIDI CC In: your knobs, steering the worlds

**Link > Mappings > MIDI CC In** has eight slots, **CC1** to **CC8**, that let the knobs
and faders on a MIDI controller move parameters, much like the XY pad does.

A MIDI keyboard's knobs and faders work here, and its keys play the
instruments; see [MIDI keyboards](#midi-keyboards-play-the-layers) below.

- Switch on `System > MIDI > MIDI Active` and connect the controller under
  **MIDI In** (or plug a computer into USB MIDI). Clock and sync settings
  don't matter here.
- In a slot, press **Learn** and wiggle the knob you want. The slot takes its
  CC number and channel (`CC1: learned CC 74 ch 1`). Back, or ten seconds of
  silence, cancels. You can also set **CC** and **Channel** by hand; `any`
  listens on every channel.
- Pick a **Target** from the usual list and narrow it with **Range Min** and
  **Range Max**. The knob's full turn sweeps that range, and **Invert** turns it
  around.
- The parameter stays where the knob left it. The mappings are saved with the
  patch, but a freshly loaded patch keeps its saved values until you touch a
  knob, so nothing jumps on load. If your controller has a "reset all
  controllers" button (it sends CC 121), pressing it lets go of the knobs on its
  channel and the parameters slide back to the patch values.
- Switch-like parameters (on/off, a choice from a list) take one driver at a
  time. If an XY slot or another CC already has one, you get `Already on another control. Clear that first.`

### MIDI keyboards: play the layers

Plug in a MIDI keyboard the same way (`System > MIDI > MIDI Active` on, the
keyboard picked under **MIDI In**, or a computer on USB MIDI) and its keys play
along like your fingers on the grid. The keyboard's MIDI channel picks the
layer: channel 1 plays L1, channel 2 plays L2, up to channel 8 for L8, each on
that layer's **Live Inst** (out of the box L1 plays I1, and so on). Channels 9
to 16 are left alone, so a keyboard set to channel 10 for drums elsewhere
won't wander in by accident.

- Notes sound the moment you hit the key, as quick as a Keys tile, and they're
  never nudged onto a step. How hard you play comes through, and the slot's
  velocity sensitivity does the rest. The key you play is the note you hear:
  the layer's scale and pitch steps stay out of it.
- The layer's Arp joins in while you hold a key, and stops when you let go.
  Delay Stamps never make your keys wait, but a key does repeat by the Retrig
  of the stamp on the tile its note lands on, for as long as you hold it. Hold
  a chord over an Arp and off it goes, one key at a time.
- Play's Transpose leaves the keyboard alone, unless you turn on
  `System > MIDI > In Transp.`; then a key moves with its layer like a
  finger on the grid does.
- On a `hold` slot a note plays for as long as you hold the key. Let go and
  it ends, or it fades out on its own first if the sound decays. A `oneshot`
  slot plays your key like any other one-shot note: its Gate, or the whole
  sample. Letting go only stops it early when **Note Off** is `cut`.
- A Drum slot plays the voice whose Sound has that General MIDI note (kick 36,
  snare 38, closed hat 42 and so on), and a Sampler plays its slots 1 to 8 on
  notes 36 to 43 (other keys stay quiet on a Sampler). Same numbers as Send
  MIDI, so a part recorded in a DAW comes back the way it went out.
- When Octessera plays a note on MIDI out itself (MIDI parts, Keys presses,
  Send MIDI copies), a note coming back on that channel and key within a
  quarter of a second counts as our own echo and is ignored, so gear that
  echoes its input straight back can't bounce it around forever. The catch: if
  you play that very key on that channel within that quarter second, you won't
  hear it. Letting go of a key only lets up keys you pressed, so an echoed
  note off never cuts a note Octessera is playing.
- `MIDI Inst.` and `MIDI Drum` slots ignore the keyboard unless you turn on
  `System > MIDI > Notes Thru`. Octessera is happy to be played from a
  keyboard, but it isn't a MIDI thru box, so this one is off by default. With
  it on, those slots pass the note on to their own channel on MIDI out, as
  long as they're enabled: handy for playing outboard gear without
  re-patching cables. A key you pass on ignores an identical copy coming back
  while you're still holding it, and for 20 ms after it went out, so a quick
  tap through gear with a fast thru can't bounce around. Its rough edges, which
  I decided to live with rather than chase:
  - the same note at the same velocity less than 20 ms apart loses every other
    hit;
  - gear that echoes every note twice loops;
  - if the slot plays on a different channel than your keyboard, one later
    identical note on the slot's channel can get swallowed;
  - gear whose thru takes 20 ms or more to send a note back can loop a quick
    tap;
  - with Send MIDI set to `all inst.`, the copies of keys you play on the
    internal sounds go out the same way, so they share these quirks even with
    `Notes Thru` off.

  So keep thru off on the gear you forward to. Turning `Notes Thru` off lets
  go of every key you're passing on; keys on the internal sounds keep playing.
- Stop, Pause, Panic and loading a patch let go of every key you're still
  holding, notes passed on to MIDI out included, so nothing gets stuck.
- **Recording into a Looper.** A `looper` layer that is overdubbing records
  what you play on its channel as tile presses, on the tile its Link would play
  that note from (after Play Transpose). Drum, Sampler and
  MIDI Drum slots use a tile stamped with the voice, sample or note you hit
  instead. If two tiles fit, the one lowest on the grid wins (leftmost if they
  share a row). A note no tile can play still sounds, it just isn't recorded.
  It lands on the same step a grid press would, the nearest one: see
  [Looper recording](behaviors-and-play.md#looper-recording) for how.
- **The Looper keeps the tile, not the note.** On replay the tile goes through
  the layer's Link as it is then, like a grid press would. So:
  - how hard you hit the key isn't kept; the mapping sets the velocity;
  - with a chord note set or Arp on the layer, one recorded key comes back as
    the whole chord or arpeggio;
  - change the scale or the mapping later and the recording follows it to the
    new notes. Handy, or a happy accident, depending on the day.
- Not in the mood? `System > MIDI > Notes In` off ignores the keys and keeps
  the knobs. It's a device setting, so it stays put when you load a patch.

## Shape: what it sounds like

Shape opens with the eight instrument slots, `I1` to `I8`, above **FX Buses** and **Global FX**. Link's **Inst** numbers
point at them.

| Type | What it is | Where to start |
|---|---|---|
| `Synth` | Two oscillators into a filter, with amp and filter envelopes | **Osc 1** > Wave and Octave, then **Filter** > Cutoff and **Filter Env** |
| `FM` | A sine carrier and modulator: bells, keys, glassy tones | **Tone** > Ratio and Index, then **Index Env** > Decay |
| `Plucked` | A modeled ringing string | **String** > Decay, Brightness and Pick Pos |
| `Drum` | An eight-voice kit; tiles are stamped with voices | pick a **Kit**, set the **Tile** rows, then **Assign** |
| `Sampler` | Eight WAV slots; tiles are stamped with samples | pick a **Sample Slot**, **Edit** > Browse for a sample, set the **Tile** rows, then **Assign** |
| `MIDI Inst.` | Sends notes to external gear instead of making sound | **MIDI Inst.** > Enabled, then Channel and Velocity |
| `MIDI Drum` | Turns stamped tiles into MIDI drum notes for external gear | **MIDI Drum** > Enabled, set **Note** and **Tile Vel**, then **Assign** |

- **Presets and kits.** Synth, FM and Plucked have a **Preset** list; Drum and
  Sampler have a **Kit** list. Loading asks first and only changes that slot.
  The list below says what each one is for, and so does *Shift* + *Fn* +
  **Main** on its row.
- **Note Mode.** `oneshot` gives each trigger a finite note. Drum and
  Sampler tiles play their sample all the way through. Synth, FM, Plucked
  and MIDI Inst. slots hold each note for their **Gate**, as if a finger
  held the key exactly that long, then let it go into the release (150 ms
  to start with). Set **Gate Mode** to `note` and **Gate Note** follows the
  tempo instead, `1/16` to begin with. Want staccato blips on one layer and
  long tones on another? Give them a slot each. Next to it, **Note Off**
  decides whether a note off may end a one-shot note early: `ignore` (the
  default) lets every note play out, `cut` lets an Off set to `note off`
  stop it whenever it arrives. `hold` keeps the note sounding until a note
  off for its pitch arrives, from any layer or source.
  Drum hits are always one-shot; with **Note Off** at `cut`, an Off set to
  `note off` fades a hit out early through its short release.
- **Envelopes.** Attack, Decay, Sustain and Release do what they say, and
  Decay runs after the attack whatever the attack length. A sampler's Amp Env
  starts out flat (no attack, full sustain, a 5 ms release) and its filter
  starts fully open, so a sample plays exactly as recorded until you shape it. Give it a slow attack for swells, or a
  short decay and low sustain to chop a loop into stabs. Its Filter Env only
  moves the filter once **Env Amount** is off zero.
- **Start and loops.** Each sample slot has its own **Start**, **Loop**,
  **Loop Start** and **Loop End**, all in percent of the sample, in **Edit**
  right under the slot's Browse row, plus **Loop Fade** for forward loops.
  **Start** skips the front of a sample (a sleepy attack, a breath of
  silence) in either Note Mode. **Loop** only wakes up in `hold`: `forward`
  keeps running round from Loop Start to Loop End, and `ping-pong` bounces
  back and forth between them, for as long as the note is held. Let go and
  the Amp Env release fades it out. A forward loop's end blends into its own
  start over **Loop Fade** (10 ms out of the box), so even a careless loop
  point won't click, though a loop that sits on a steady part of the sound
  will be the smoothest (the blend is a straight line, so a noisy or reverby
  tail can dip slightly in the middle of a long fade, a soft pulse you may or
  may not like). The blend eats into the loop, so each pass is that much
  shorter; for a bar loop that must last exactly the loop, set Loop Fade to 0
  and pick clean loop points. Tiny loops under 20 ms (a grain, a single
  cycle) never fade, and a fade never takes more than half the loop. In
  `oneshot` the sample just plays once, loop or no loop.
- **MIDI.** A `MIDI Inst.` or `MIDI Drum` slot sends nothing until its
  **Enabled** is on (and `System > MIDI > MIDI Active` is on). MIDI never
  passes through the internal effects. Two slots on one channel share the
  synth on the other end, too: when a `oneshot` slot's Gate runs out, its
  note-off also ends that pitch if a `hold` slot on the same channel is
  playing it. Give each slot its own channel if that bites.
- **Internal notes on MIDI out.** Out of the box only the MIDI slots talk to
  MIDI out. Set `System > MIDI > Send MIDI` to `all inst.` and the synth,
  FM, Plucked, Drum and Sampler slots send their notes too, each on its slot's
  channel (slot 1 on channel 1, and so on), while still playing here. A Drum
  hit sends the General MIDI note of its voice's Sound (kick 36, snare 38,
  closed hat 42 and so on), and Sampler slots 1 to 8 send notes 36 to 43, each
  as a short 100 ms note. Handy for doubling a part on outboard
  gear. Flip it back to `MIDI inst.` and any note still held gets its
  note-off, so nothing hangs on the other end. Muting a slot in Play Mix
  silences its MIDI copy too, the same tidy way.

### Factory sounds

Every list starts with the plain default (Init, or Default for Drum), and the rest are
starting points I liked enough to keep. Load one, then turn knobs until it's yours. Drum kits
never change a voice's Sound, so V1 stays the kick and your stamps keep their jobs.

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
note? Stamp it Low. On a Sampler, **Tile Level** only appears once
**Level** > **Vel Levels** is on. High, Medium and Low tiles play at the Vel
Levels velocities (they live in **Level** on Drum and Sampler alike); Base
tiles play at the normal velocity. To change a tile, stamp it again. Pressing
a tile that already matches exactly clears it.

Everything else (Tune, Gain, Filter, the Vel Levels values) stays slot-wide,
and anything you modulate there still reaches every stamped tile. Loading a
kit swaps the sounds but keeps your stamps.

- **Follow Transp.** lets Play's Transpose page shift these tiles too. Off by
  default.
- **Note Off** (next to Note Mode) decides what a note off does to a one-shot
  tile: `cut` stops the sample or fades the drum hit whenever the note off
  comes, `ignore` (the default) lets it ring out. A `hold` Sampler always stops on its note off.
- **Follow Pitch** makes the tiles play Link's note instead of a fixed pitch,
  measured from C4. Tile Tune and Tile Fine then answer "how far do I nudge
  this sample so it sounds like a C4?". Stamp a bass hit with `-5` and it
  lands on the G below when Link plays C4, then follows Link's melody from
  there. Drums can do it too, for tuned toms that wander with the tune.

### MIDI Drum tiles are stamps too

A `MIDI Drum` slot works like a Drum kit whose sounds live in another box.
Set **Note** (it shows the note name and General MIDI drum name, so
`38 D2 Snare` is easy to spot) and **Tile Vel**, click **Assign** and press
tiles, with the same *Shift* row and *Shift* + *Fn* column tricks. **Back** finishes.

When Link strikes a stamped tile, the slot sends that note and velocity on
its **Channel** (10, the usual drum channel, unless you change it) and lets
go after **Gate**. Turn Gate below 10 ms to `Off` and the slot sends
only note-ons, for drum boxes that would rather not hear note-offs at all;
Stop and Panic still tidy up after it. Tiles you didn't stamp stay quiet, which makes it easy
to leave holes in a pattern. Mute, the trigger gate and trigger probability
work on it like on any other slot. It never makes a sound of its own, so if
nothing happens, check that the drum machine on the other end is listening
on the same channel.

### Mixer

Each internal instrument's **Mixer** has **Route** (`direct` to the main mix,
or `B1` to `B4`), **Volume** and **Pan**. A slot routed to a
bus takes its pan from the bus. Play Mix and Play Pan edit the same values.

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
[performance table](performance-and-live.md#practical-performance) before you ask a
Raspberry to run them all.

## Global FX: the finishing touch

`Shape > Global FX` has two slots on the whole mix, after everything is
summed: `Vinyl`, `EQ`, `Compressor`, `Saturator`, `Distortion` or
`Bitcrusher`. A touch of `Saturator` or `Compressor` glues the layers together.
`Distortion` and `Bitcrusher` here affect everything, so go gently.

## Turning knobs

Time, frequency and decay rows take finer steps where small changes matter,
so a short attack or a long reverb tail is easy to set. The details are in the
[controls reference](controls-reference.md#stop-pause-and-curved-steps).

## A patch to try

1. **Layer 1:** `sequencer` → Inst 1 set to `Drum`. Stamp a kick, snare and
   hat onto a few tiles.
2. **Layer 2:** `boids` → Inst 2 set to `Synth`, Route `B1`. Note
   Mapping Scale `Minor Pentatonic`; X Axis **Filter Cutoff** enabled.
3. **Bus 1:** Slot 1 `Delay` synced to a note, Slot 2 `Duck` sourced from
   `I1`.
4. **Link > Mappings > LFOs > LFO1:** target Bus 1's delay mix, Enabled, Period `1/1`,
   Depth around 30%.
5. Press **Play**, then open the **XY** Play page and steer it by hand.

The drums anchor the beat, the flock wanders and opens the filter, the delay
ducks out of the kick's way, and the LFO keeps the echoes from sitting still.
