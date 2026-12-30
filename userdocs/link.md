# Link: going deeper

In Build you set up a world. In Shape you pick how it sounds. Link sits in
between and decides how the one plays the other: which tiles make notes, which
instrument gets them, how high and how loud.

The shipped patch comes with Link set up, so you can happily leave it alone.
Come here when you want a layer to *play* differently; if you want it to *sound*
different, see [Changing the sound](sound.md).

![Where Link sits on the way from tile to sound: the Link area, highlighted in magenta](print/flow-simple-link.svg)

## Find what you're after

Each layer has its own page, `Link > L1` to `L8`. Tempo and swing sit below them
and count for everyone.

| I want to... | Go to |
|---|---|
| send a layer to another instrument, or make notes stop | [Events](#events-tiles-changing-state) |
| play tiles with my fingers | [Playing by hand](#playing-by-hand) |
| play the grid like a sequencer | [Scanning](#scanning-a-line-that-plays-the-grid) |
| change the key, scale or range | [Note Mapping](#note-mapping-which-pitches) |
| add accents and ghost notes | [Intensity](#intensity-how-hard-a-tile-plays) |
| let a tile's position change the sound | [X and Y](#x-and-y-position-steers-the-sound) |
| put my keyboard's wheels to work | [Wheels](#wheels-steer-with-your-left-hand) |
| leave some notes to chance | [Trigger probability](#trigger-probability-not-every-time) |
| add ratchets and late notes | [Delay Stamps](#delay-stamps-a-little-echo-tile-by-tile) |
| turn chords into patterns | [Arp](#arp-notes-in-a-line-instead-of-a-lump) |
| change the tempo, swing, or make things wobble | [Tempo, swing and LFOs](#tempo-swing-and-lfos) |

Forgot what a setting does? Highlight it, hold *Shift* + *Fn* and click *Main*.
MIDI gear has [its own page](midi.md).

## Events: tiles changing state

Most worlds make music by changing: a tile lights up, stays lit, goes dark.
Under `Link > Lx > Events` you choose what each of those moments plays:

| Event | When it happens | Usually set to |
|---|---|---|
| **Tile On** | A tile lights up | `note on` |
| **Stays On** | A tile stays lit for another step | `none`, or `note on` for droning, insistent layers |
| **Tile Off** | A tile goes dark | `note off`, so held notes stop |

Each event has two settings. The first is the instrument it plays: **Tile On
Inst**, **Stays Inst** or **Tile Off Inst**. The one below it, named after the
event, is what it sends there: `note on`, `note off` or `none`. It hides while
the instrument is `none`.

Think of every instrument as a keyboard. A note on presses a key, a note off
lets it go. If nothing ever sends the note off, a held note keeps going.
Sometimes that's exactly the point; when it isn't, check that **Tile Off** sends a
`note off` to the same instrument.

In `keys`, `looper`, `sequencer` and the games, Stays On only does something
while the layer [scans](#scanning-a-line-that-plays-the-grid).

## Playing by hand

You can play along with a world by pressing its tiles. These presses go straight
to the layer's **Tile On Inst** (under Events), the moment you touch them, even
while everything is stopped. It starts out as the layer's own instrument: Layer
1 plays Instrument 1, and so on. Your hands and the world always share it, and
while **Tile On** sends anything but `note on`, your presses stay silent and
only change the grid. The layer plays that change at its next step, so in `keys`
a silent tap you let go of before then changes nothing you hear.

Whether a press sounds right away depends on the behavior:

- **`keys` and `looper`** always play at once. The exception is `keys` with its
  Quantize at `step`, which waits for the next step while the music runs.
- **The games** never do.
- **Everything else** follows **Note Preview** (also under Events). On, you hear
  the tile as you press it. Off, you only change the grid, and the layer plays
  the result.

Your notes use the layer's scale, X and Y, and Arp, but they never wait and
never roll the dice. How long they last is up to the instrument's [Note
Mode](sound.md#note-length-envelopes-and-loops): with `hold`, as long as your
finger stays down.

## Scanning: a line that plays the grid

Some worlds move so slowly that their changes only make a trickle of notes.
Others are drawn like a pattern and want to be read like one. Scanning sends a
line across the grid, and the tiles it passes play. Slow, sculptural worlds like
`dla`, `coral` and `vines` turn into sequences this way.

So there are two ways to play a world: hear its own changes as they happen, or
let the line read its tiles.

![A layer up close: the behavior changes the tiles at its Step Rate. Without scanning, its own events become notes. With scanning, the scan line reads the tiles at its Scan Unit, and what it reads becomes notes](print/layer-model.svg)

Set `Link > Lx > Scanning > Scan Mode` to `scanning`, then:

- **Scan Unit** is the time per step of the line, from `1/32T` to `1/1`. It moves
  the line and nothing else. The world underneath keeps changing at its own
  **Step Rate** in Build, and the line plays whatever it finds.
- **Scan Axis** picks the line: `columns` moves a grid column from left to
  right, `rows` moves a grid row from bottom to top.
- **Scan Dir** is the way it runs: `forward`, `reverse`, or `ping-pong`, which
  goes there and back again. A ping-pong plays the tiles at both ends twice, so
  out and back is two full passes, and it stays together with layers that run
  one way. A lit tile at the end [stays on](#what-the-line-plays) for its second
  play: a `hold` note lasts a step longer, and any note sounds again if you set
  **Stays On** to `note on`.
- **Sections** cuts the grid into 2, 4 or 8 strips and plays one after the
  other. With `columns` and 2 sections, the line crosses the bottom half, then
  the top half: 16 steps, four tiles high.
- **Mapping** shows up with more than one section. With `continue`, every tile
  plays its own note or drum. With `repeat`, every section plays as if its tiles
  were the ones in the first section: the bottom strip for `columns`, the left
  strip for `rows`. Map four drums there once, and draw one long beat across all
  the sections. Trigger chances, stamps and the X and Y Axis repeat with it.
- **Lanes** decides whether notes overlap. Each spot on the line is a lane. With
  `poly`, every tile plays its own note, so they can pile up into a wash. With
  `mono`, each new note in a lane replaces the last, so a lit grid row becomes a
  melody. For an instrument in `hold`, `mono` is usually the one you want.

While a layer scans, only the line plays, plus any tiles you [play by
hand](#playing-by-hand).

Picking a behavior sets Scan Mode and Note Preview to suit it, and Scan Dir back
to `forward`. Change them afterwards and they stay put until you pick another
behavior.

### What the line plays

The line uses the same [Events](#events-tiles-changing-state), but compares each
tile with the one it passed a step before:

| The tile before | This tile | Event |
|---|---|---|
| dark | lit | Tile On |
| lit | lit | Stays On |
| lit | dark | Tile Off |
| dark | dark | nothing |

So with only **Tile On** at `note on`, several lit tiles next to each other
sound once, at the start. For a drum pattern you usually want every tile to
sound: set **Stays On** to `note on` as well.

### Recipe: a slow world under a quick line

The world and the line each go at their own speed, and it's fun when they
disagree. Try it on a `life` layer:

1. In `Build > Lx`, set **Step Rate** to `1/1`: Life takes one step per bar.
2. In `Link > Lx > Scanning`, set **Scan Mode** to `scanning` and **Scan Unit** to
   `1/8`: the line crosses the grid once per bar.
3. Light a few cells, or click **Add Glider**, and press Play.

Each bar plays one generation from left to right, like a little riff. On the next
one Life has moved on, and the riff comes back changed. You get a melody that
rewrites itself, slowly enough to follow.

Now flip it: Step Rate `1/16`, Scan Unit `1/4`. The world hurries along, and the
line only catches a glimpse of it on every beat.

## Changing things while it plays

Turn a knob while a layer plays, and you hear it from the next step on. That goes
for its speed and everything under Scanning. And you can't knock
the layer out of time that way: it goes on where it would be if it had
always been set like that.

Say a line runs forward and you flip Scan Dir to `reverse` on beat 2. A line running in
reverse would be near the right-hand side by then, so that's where it goes on. Turn it
back, and it's as if nothing happened.

A `ping-pong` works the same way. At 1/8 its round trip takes two bars, so if you switch to
it during the second bar, the line is already on its way back.

For changes with better timing than your fingers, use the Play pages. The [Launch
page](play.md#launch) starts, pauses and turns things on the next bar or beat, and the [Rate
page](play.md#rate) does the same for speeds.

### What happens to loops and page turns

Lots of worlds count their steps: a Looper through its loop, a pattern through its
**Cycle**, a Sequencer to its next page, Raindrops to the next drop of its
**Interval**. They count steps of the **Step Rate**, so no scan setting moves them:
flip the Scan Dir over a four-bar loop, and the loop plays on as if nothing
happened. And they keep time the way a scan line does:

- Double a four-bar loop's speed at the end of its first bar, and it goes on in the
  middle, right where it would be if it had always been that fast. Want it from the top?
  Press Restart Layer on the [Launch page](play.md#launch).
- **Restart Layer** in Build and a freshly picked behavior join in time.
- A Sequencer page you pick yourself comes in at Launch At, on the next bar unless you
  changed it, and the line just runs on across it. To draw that page first, see
  [Prepare](behaviors.md#sequencer-accents-and-pages).
- Play always starts from the top.

## Note Mapping: which pitches

This keeps a layer in key. A tile's place on the grid becomes a note from the
scale you choose, so even chaos sounds like it meant it.

Under `Link > Lx > Note Mapping`:

- **Scale** picks the notes to choose from: ordinary scales, Pentatonic,
  Symmetric (whole tone and octatonic), and Chord Tones. Chord Tones are lovely
  on busy layers, because everything that sounds belongs to one chord.
- **Root** sets the key.
- **1st Note** is where counting starts, at the bottom left.
- **X Steps** and **Y Steps** are how many notes of the scale you climb per tile
  to the right and per tile up. Negative goes down, `Off` leaves that direction
  out.
- **Low Note** and **High Note** fence in the range. **Out of Range** says what
  happens at the fence: `clamp` stops there, `wrap` folds back round.

If notes are ringing when you change the pitches, the layer ends them at its
next step. Nothing gets stranded.

### One tile, one particular note

Sometimes you want exactly this note on exactly that tile: a bass riff where a
`bounce` ball lands, say. Set **Mode** to `Stamp`, pick a **Tile Note**, choose
**Assign** and press the tiles that should play it.
[Stamping](controls-cheat-sheet.md#assignment-modes) works the same everywhere.

Only stamped tiles sound. The world keeps bubbling over the whole grid, it just
keeps quiet elsewhere. Set Mode back to `Scale` and your old settings return.
A [custom arp](#custom-draw-your-own-arpeggio) still walks up a scale from each
stamped note, so **Scale** and **Root** stay in the menu while it needs them.

If the layer scans with `poly` Lanes, use one note for the whole lane, or held
notes can ring on.

## Intensity: how hard a tile plays

Accents and ghost notes are half the groove. Every lit tile has an **intensity**
from 0 to 127, and Link turns it into how loud the note is. You don't need to
set anything up.

### Some tiles louder than others

There are four ways to get there:

- **You decide, tile by tile.** In a `sequencer`, give each tile a Low, Med or
  High level; see [Sequencer: accents and
  pages](behaviors.md#sequencer-accents-and-pages).
- **The world decides.** A fast ball or a big splash hits harder. See
  [What makes a world play louder](behaviors.md#what-makes-a-world-play-louder).
- **Your keyboard decides.** A MIDI keyboard's keys play as hard as you do.
- **You push the whole layer.** Put its Intensity **Amount** or **Offset** on an
  Aux encoder and lean on it when the chorus comes.

A Drum or Sampler can also balance its own pads, so the hats sit below the kick
whatever the layer is up to; see [Drum and Sampler tiles are
stamps](sound.md#drum-and-sampler-tiles-are-stamps).

### Shaping it

Under `Link > Lx > Intensity`:

- **Amount** scales the intensity: 100% leaves it alone, 200% doubles it.
- **Offset** adds to it, or takes away. Turn it far enough down and the softest
  tiles go quiet altogether: a handy way to thin out a layer with one knob.
- **Velocity** is on from the start, from 0 to 127, and turns intensity into
  loudness.
- **Filter Cutoff**, **Filter Res** and **Bend** let hard hits change the sound
  too. Switch on Filter Cutoff and accents get brighter. The same goes for a
  MIDI keyboard: play harder, sound brighter.
- **Slot 1** and **Slot 2** let intensity move any other setting that can be
  mapped. The loudest tile of each step wins.

Velocity, Filter Cutoff, Filter Res and Bend each have their own **Enabled**
switch, with **From**, **To** and **Curve** to set how far they go. The slots
work like the ones under [X and Y](#x-and-y-position-steers-the-sound).

## X and Y: position steers the sound

A `boids` flock drifts to the right and the filter opens. That's what **X Axis**
and **Y Axis** are for: where a tile sits changes how its note sounds.

- **Velocity**, **Filter Cutoff**, **Filter Res** and **Bend** each have an
  **Enabled** switch. **From** and **To** set the values at the two edges of the
  grid, **Curve** the way between them, and **Grid Offs** shifts it by a few
  tiles. If X, Y or Intensity steer the same filter or bend, the tile gets the
  average.
- **Bend** goes up to the instrument's own **Bend Range**; 64 is no bend. A MIDI
  Inst. has no Bend Range here: how far it bends is set on your gear.
- **Slot 1** and **Slot 2** move any setting that can be mapped, such as an
  effect's mix or a synth's detune. **Invert** flips the direction.

Only tiles that start a note move anything.

There's a quick way to fill the slots. Highlight the setting you want to move
and hold *Shift*: the lanes light up on the grid. The bottom two grid rows are X
Slot 1 and 2, the left two grid columns Y Slot 1 and 2. Press a lane to connect
it, again to invert it, a third time to clear it. A lane in use is green, or
magenta when inverted. It's bright for the setting you highlighted and dim for
any other.

## Wheels: steer with your left hand

A MIDI keyboard brings more than keys. Its wheels, and how hard you lean on the
keys, steer the layer on its channel: channel 1 moves L1, and so on. There are
three groups under `Link > Lx`:

- **Pitch Wheel** bends the layer's instruments right away.
- **Mod Wheel** does nothing until you give it a job.
- **Pressure** is the same for leaning on the keys, if your keyboard sends it
  (look for channel pressure or aftertouch).

Each works like X and Y: the same **Velocity**, **Filter Cutoff**, **Filter Res**
and **Bend**, and two slots for anything else you can map. The difference is that
you hear a wheel at once, on notes that are already sounding. Only Velocity waits
for the next note.

Try it: switch on `Mod Wheel > Filter Cutoff`, hold a chord and push the wheel. The
sound opens up under your hand. Or set `Pressure > Bend` from 64 to 127, then lean in
and the notes rise.

A wheel moves everything the layer plays, not just your own notes. So you can let
`life` run and shape the whole crowd with one hand.

- When X, Y or Intensity moves the same filter, you get the average. Bends add up:
  a tile that already sounds a bit sharp goes sharper when you push the wheel.
- **From** and **To** are the two ends of the wheel, and its middle plays the middle
  between them. Set **Curve** to `curve` on the pitch wheel for fine moves around the
  middle and big ones at the ends.
- Once you've touched a wheel, it keeps counting for Velocity and the filter, even
  when you let go. A mod wheel back at the bottom plays **From**, so with its Velocity
  from 0, your notes go very quiet. Raise **From** if you want a floor.
- Pull the plug on the keyboard, or press Panic, and the wheels rest: bend and
  filter go back to where they were.

## Trigger probability: not every time

A loop that skips a note now and then feels alive. Trigger probability rolls the
dice each time a tile wants to play.

Set `Link > Lx > Trigger Prob. > Mode` to `custom`, choose **Assign** and press
tiles. Each press moves a tile on: never (dark), low (green), high (yellow),
always (magenta). **Low Prob** and **High Prob** set what low and high mean, in
percent.

The other two modes, `100%` and `0%`, let everything through or nothing. The
[Trigger Gate](play.md#trigger-gate) page switches between all three while you
play.

**Always Note Off** starts on, so every note gets its ending. Turn it off and
endings roll the dice too: notes on a `hold` instrument, and notes in the Arp,
can keep going long after their tile went dark. Lovely for slow pile-ups. When
you've had enough, press Stop (*Shift* + *Play*); switching it back on doesn't
end what's already hanging.

Want the same luck every time? Switch on the layer's **Seeded**; see
[Seeds](behaviors.md#seeds-surprises-you-can-keep).

## Delay Stamps: a little echo, tile by tile

A hi-hat that stutters, a snare that drags. Delay Stamps change the timing of
single tiles while the rest of the layer plays straight.

Each layer has four stamps under `Link > Lx > Delay Stamps`, and each stamp
holds two settings:

- **Delay** plays the tile later, by a fraction of the layer's step (on a scan,
  the line's): `1/8` to `7/8`, triplet-friendly values included.
- **Retrig** repeats it, evenly spread over the rest of the step. Retrig 1 gives
  you two hits, Retrig 3 four.

Choose **Assign** and press tiles. Each press moves a tile on: stamp 1 (blue), 2
(magenta), 3 (yellow), 4 (green), none.
[Stamping](controls-cheat-sheet.md#assignment-modes) has the shortcuts for whole
grid rows and columns.

Everything the tile plays uses its stamp, note endings included, and it all fits
in before the layer's next step.

When you play a stamped tile by hand, it skips the Delay. Its Retrig fills the
rest of that step while you hold it, as long as the music is running.

## Arp: notes in a line instead of a lump

Several tiles lit at once make a chord. The Arp plays them one after the other
instead, and keeps up as tiles, fingers and MIDI keys come and go.

Set `Link > Lx > Arp > Mode`:

| Mode | How it plays the held notes |
|---|---|
| `up`, `down`, `bounce` | By pitch: up, down, or up and back |
| `outside in`, `rotating`, `random` | From the edges in, starting one note later each time, or in a new order each time |
| `octave spread` | Each note followed by its octaves |
| `strum` | In the order they went down |
| `direct`, `chord strike` | All together, again and again |
| `custom` | [A pattern you draw](#custom-draw-your-own-arpeggio) |
| `none` | Arp off |

- **Speed** is the time from note to note, `1/64` to `1/1`.
- **Timing** `synced` keeps to the beat. `free` starts with your first key,
  which feels nice when you play by hand.
- **Gate** is how long each note sounds, as a share of the Speed. Drums and
  `oneshot` samples always play out, so nobody chops the tail off your crash.
  Set a Sampler to `hold` and Gate chops it into little slices. A MIDI Drum
  keeps its own Gate.
- **Octaves** adds copies one to three octaves up. Pads get them too: switch on
  **Follow Pitch** and a pad climbs with them, leave it off and it simply comes
  around more often.

Without a scan line every lit tile gets its own turn, even when several tiles
play the same note. Out of the box all tiles in a grid row do just that, so the
more of them you light, the more often you hear that note: three tiles on C and
one on E play C C C E. A handy way to lean on a note. If you'd rather have a melody, turn up
**X Steps**, and the tiles of a grid row spread over different notes.

On a Drum or Sampler every pad is a turn, and a pad with nothing on it is a
little silence. Leave one empty on purpose and you have a rhythm.

If you add a note while the Arp runs, it slips into the pattern without starting
it over. A tile that never sends its note off stays in the pattern until you
press Stop. Lovely as a drone, startling by accident.

On a [scanning](#scanning-a-line-that-plays-the-grid) layer, the Arp plays the
tiles under the line. Set its Speed faster than the Scan Unit to hear them one
by one. A lit row of one note keeps its turn as the line walks along it, so the
pattern carries on instead of starting over at every tile.

### Custom: draw your own arpeggio

With **Mode** on `custom`, hold one key and the Arp plays a little melody from
there. Hold a lower key and the whole thing moves down.

Choose `Arp > Pattern > Assign` to draw it. The grid becomes eight steps, one
per grid column. The bottom grid row is the lowest key you hold, the next grid
row one note up, and so on.

- **Press a tile** to put the step on that note (green). Press again for an
  octave up (blue), a semitone down (yellow), both (magenta), and once more for
  a rest.
- *Shift* + press sets all eight steps at once, handy for starting over.
- *Back* leaves.

The rest is in the **Pattern** menu:

- **Degrees** says what "one note up" means. `layer key` stays in the layer's
  key, so the melody always fits. `note key` builds the scale on the key you
  hold, so the shape stays the same everywhere. `chromatic` counts semitones.
- **Direction** plays the steps `forward`, `backward` or `ping-pong`.
- **Length** plays only the first one to eight steps.

## Tempo, swing and LFOs

These belong to the whole patch, not to one layer.

**Tempo.** `Link > BPM`, 40 to 240. The [Tempo](play.md#tempo) Play page is
quicker, and lets you tap it in. With an external MIDI clock, the other device
keeps the pace; see [MIDI clock](midi.md#clock).

**Swing.** `Link > Swing A` and `Swing B` split each beat in two and set how
long each part gets. `4` and `4` is straight, `5` and `3` is a lazy shuffle, `3`
and `5` rushes the offbeat. A change starts on the next beat.

**LFOs.** Eight invisible hands that move a knob for you, so a sound keeps
shifting while you're busy elsewhere. Under `Link > Mappings > LFOs`, pick a
**Target** and switch it **Enabled**. **Period** is how long one wave takes, up
to eight bars, and **Depth** how far it swings around the value you set. Point
one at the BPM and the whole patch breathes. LFOs can move things like volume,
pan, filters, effect mixes, tempo and swing, but not a layer's own settings. The
**Target** menu row lists what's on offer.

Next to the LFOs, **Mappings** also holds what the [Aux
encoders](controls-reference.md#aux-encoders-and-auto-map) and your [MIDI
knobs](midi.md#knobs-and-faders-midi-cc-in) control.
