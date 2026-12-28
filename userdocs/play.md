# Play pages

Your worlds are running and you want to do something about it. The Play pages
turn the grid into a performance surface: a mixer, a set of faders, a tempo
pad, a bank of effects. They borrow the grid for a moment and work on the whole
instrument instead of one layer. The layers play on underneath.

![Where the Play pages reach in on the way from tile to sound: the Play area, highlighted in yellow](print/flow-simple-play.svg)

## Open and leave a page

Hold *Fn*, or *Shift* + *Fn*, and press a tile in the right-hand grid column:

| Tile, counted from the bottom | *Fn* | *Shift* + *Fn* |
|---|---|---|
| 1 | [Mix](#mix) | [Play FX](#play-fx) |
| 2 | [Pan](#pan) | [XY](#xy) |
| 3 | [Route](#route) | [Transpose](#transpose) |
| 4 | [Tempo](#tempo) | [Rate](#rate) |
| 5 | [LFO](#lfo) | [Trigger Gate](#trigger-gate) |
| 6 | [Faders](#faders) | [Launch](#launch) |

*Fn* + *Back* leaves the page, and so does *Fn* plus a layer in the left-hand
column. Plain *Back* works too from inside a menu. On the main menu, *Back*
opens the [performance view](#playing-from-the-performance-view) instead, and
the page stays open.

The pages are also in the **Play** menu, along with the settings some of them
have.

## Mix

For dropping parts in and out. Each grid column is an instrument.

- The **bottom tile** mutes and unmutes: green is live, red is muted.
- The **tiles above** set the volume, up to 100% at the top.
- Hold *Shift* for the four FX buses and, in the sixth column, the master
  volume.

Mutes are never saved, so a fresh load always starts with everyone on stage.
MIDI instruments only get the mute; their volume is set on the other end of the
cable.

## Pan

For placing instruments left and right. Each grid row is an instrument, with
Instrument 1 at the bottom: press the left edge for hard left, the right edge
for hard right.

An instrument that goes through an FX bus moves the pan of that bus, so anything
else on the bus moves with it. MIDI instruments stay dark here.

## Route

For sending a part through an FX bus, or cutting the effects for a dry break.
Each grid column is an instrument, except for the bypass tiles in the third grid
row from the top:

| Grid rows, counted from the bottom | What a press does |
|---|---|
| 1 to 5 | Sends the instrument straight to the mix (1) or through bus B1 to B4 (2 to 5). |
| 6 | Bypasses effects: the first four tiles are buses B1 to B4, the next two the Global FX slots. Bypass is never saved. |
| 7 | Nothing. |
| 8 | Picks the instrument that every effect with a **Source** (Duck, Gate, Filter Follow, Vocoder) listens to. Pump everything off a different kick, for example. |

## Tempo

For grabbing a tempo, tapping one in, or finding some swing.

- The **top five grid rows** are tempos from 50 to 240 BPM. The top-left tile
  is **Tap**; it blinks with the beat.
- The **next grid row** nudges the tempo by 1 to 4 BPM, down on the left, up on
  the right.
- The **bottom two grid rows** set the swing, Swing A above Swing B. The same
  value on both is straight. [More on swing](link.md#tempo-swing-and-lfos).

## LFO

An LFO slowly wobbles a setting for you. This page changes how fast and how far,
without menu diving. Each grid row is one of the eight LFOs, LFO1 at the bottom.

- The **first tile** switches it on or off and glows with its wave.
- The **other tiles** pick how long one wave takes, from 1/8 to eight bars.
  Press the lit one again for its triplet.
- Hold *Shift* and the same tiles set the depth.

An LFO needs something to wobble first: pick its **Target** under
`Link > Mappings > LFOs`.

## Faders

A little fader box for the settings you keep reaching for: eight sliders, one
per grid column, and eight more while you hold *Shift*. Press higher or lower in
a column to set its value. Each bar shows where the setting is right now,
whoever moved it last.

Choose what they move under `Play > Faders > Fader 1..8`:

- **Target** is the setting for a plain press, **S+Target** the one for
  *Shift* + press.
- **Range Min** and **Range Max**, inside each target, are the values at the
  bottom and the top of the slider.
- **Invert** turns the slider upside down.

### Buttons instead of sliders

You can trade sliders for buttons, say one that reseeds a world, or one that
nudges a setting up a step:

1. Turn up `Play > Faders > Action Cols`. That many grid columns, counted from
   the right, become buttons, and the `Fader` entries they cover leave the menu
   until you turn it down again.
2. In `Play > Faders > Tile Map`, pick a **Type**: `action` runs one of the
   actions an Aux click can run, `param` moves a setting up one step per press
   (*Shift* + press: down).
3. Pick the action or target, choose **Assign** and press as many tiles as you
   like. *Back* when you're done.

Action tiles glow white, `param` tiles yellow. To clear a tile, assign Type
`none` to it.

## XY

For steering two things at once with one finger. Left to right is one setting,
bottom to top the other; pick them under `Play > XY > X Axis` and `Y Axis`.

- **Release** decides what happens when you let go: stay put, or spring back to
  the center. *Shift* + press parks it where you pressed either way.
- **Glide** smooths the moves.
- **Invert X** and **Invert Y** flip an axis.

## Transpose

For a key change in the middle of a song, or a pitch bend on a long note.

- The **left-hand column** picks which layers follow, Layer 1 at the bottom.
  *Shift* + press switches all of them.
- The **piano** covers three octaves, laid out in black and white keys. The
  white tile, the C in the middle, is home. New notes move; notes already
  sounding stay where they are.
- The **top grid row** is a bend strip. Hold a tile to bend, let go and it
  springs back; the center is no bend. **Bend Glide** (`Play > Transpose > Bend
  Glide`) sets how fast it gets there, up to a full second for a lazy dive.
  `Off` jumps.

Synth, FM, Plucked and enabled MIDI instruments follow. A Sampler or Drum only
does with its **Follow Transp.** on, so your kick stays a kick.

The bend works per instrument, not per layer. If two layers share an instrument
and only one of them follows, both get bent.

The transposition isn't saved with the patch; Bend Glide is.

## Rate

For speeding a layer up or slowing it down mid-groove. Each grid row is a layer,
Layer 1 at the bottom, and the columns are step rates from 1/32 to 1/2:
straight ones green, triplets blue.

A [scanning](link.md#scanning-a-line-that-plays-the-grid) layer has two
speeds. This one is how fast its world changes; hold *Shift* for its Scan Unit, how
fast the line reads it. The straight ones turn white.

A new rate comes in on the layer's next bar, unless its [Change
At](link.md#change-at-now-or-on-the-bar) says `beat` or `step`. Its tile blinks
until then; press it again to change your mind.

Has a layer wandered off the bar? Press its lit tile, and it falls back in with
the others at the song's next bar (or beat, or step, as Change At says). The
Launch page has a [tile for that](#launch) too.

## Trigger Gate

For silencing a layer, or thinning it out, while its world keeps going. Each
grid row is a layer, Layer 1 at the bottom, and the first three tiles choose:

- `0%`: nothing gets through.
- `custom`: each tile rolls the dice, using the layer's [probability
  map](link.md#trigger-probability-not-every-time).
- `100%`: everything plays.

Hold *Shift* and press one to set every layer at once. The last three tiles of the
bottom grid row do the same without *Shift*.
Layers without a behavior are left alone. Notes you [play by
hand](link.md#playing-by-hand) always sound, even at `0%`.

This is the layer's `Trigger Prob. > Mode`, so the patch saves it. To see which
layers are at `0%` from anywhere, hold *Fn*: they're magenta in the left-hand
column.

## Launch

For bringing layers in and out like players in a band. Let the beat run, start
the bass on the next bar, pause the pads for eight bars, freeze a melody you like,
then bring everyone back together.

Each grid row is a layer, Layer 1 at the bottom. From left to right:

| Tile | What it does | Reach for it when |
|---|---|---|
| 1: **Pause Layer** | The layer goes quiet and stands still. Press again and it's right where it would have been. (A line with Change At at `step` goes on where it stopped.) | You want a breakdown: pause the drums for four bars, and they come back in time. |
| 2: **Launch Layer** | The layer starts from the top, its world and its scan line. | A bass line should start on the next bar, not somewhere in its middle. |
| 3: **Freeze Grid** | The world stops changing, but its scan line plays on. You can still press tiles. | A scanned Life just grew a great riff. Freeze it, and the line loops it until you let go. |
| 4: **Restart Scan** | The scan line jumps back to its start, the layer counts its bars from there, and a loop, a pattern or a Sequencer that advances its pages goes with it. The tiles of a growing world stay. | You want a stutter: set Launch At to `beat` and press it now and then. |
| 5: **Sync Layer** | The layer falls back in with the song. | A layer you launched off the beat was fun, and now it should lock again. |
| 6 to 8: **Scan Dir** | Forward, reverse, ping-pong. | A line you know by heart needs a turn. |

Hold *Shift* and press a tile to do it to every layer at once. Pause and Freeze
bring them all to the same state. Notes you hold on the
tiles or a MIDI keyboard play on through all of it.

`Play > Launch > Launch At` says when a press comes in: on the song's next `bar`
(the way it ships), its next `beat`, or the layer's next `step`. Until then the
tile blinks, and a `Q` sits at the bottom right of the screen. Press it again to take it back. While Octessera is stopped, a press
works right away.

The Scan Dir tiles wait for the layer's own bar or beat, so a layer you launched
off the beat keeps its distance. If another scan setting is waiting on that layer,
say a new Scan Unit, it comes in together with the new direction.

Launch At times what you press on this page. [Change
At](link.md#change-at-now-or-on-the-bar) times a new speed, scan or Sequencer page you
set anywhere else.

The colors: a running layer is green and a paused one red. Freeze is bright blue
while it holds. A bright yellow Sync tile means the layer is out of time, a dim
one means it's fine. Tiles that would do nothing stay dark: a layer that doesn't
scan has no line to restart or turn.

A few things worth knowing:

- A launched layer counts its own bars from its launch, and Restart Scan does
  the same. Launch one at `beat` on
  beat 3, and it stays two beats behind the others, even when you change its scan
  later. **Sync Layer** brings it home: its line, loop, pattern, page turns, and
  whatever a world does every **Interval**. Raindrops drop with the song again.
- Sync Layer never touches the tiles of a growing world. A Life that grew
  somewhere else stays where it grew.
- After a pause or a freeze, all of that is where it would have been without it. A
  Life goes on from the tiles you see.
- Freeze needs a scan line to loop anything. A layer without one plays its
  changes, so while it's frozen you mostly hear what you press. To loop a Life,
  switch on [scanning](link.md#scanning-a-line-that-plays-the-grid) first.
- Keys has no world to freeze, so a frozen Keys layer plays as always.
- With Change At at `step`, a pattern on a new speed counts as out of time, since it
  would be somewhere else had it run that fast all along. If you like where it is, leave it.
- What you drew or recorded stays when you launch a layer. A Life or another world
  that grows by itself starts fresh.
- A paused layer's own notes end. Tiles and keys you're holding play on, and so
  does the arp on them. The same goes for a layer you launch or restart. On Keys
  with its Quantize at `step`, a key you're holding stops for a moment and comes
  back on the next step the layer plays.
- An arp on `synced` stays on the song's grid, and the LFOs keep turning,
  whatever you do here.
- Paused and frozen layers stay that way through Stop and Play, and when you pick
  another behavior. They aren't saved with the patch, so loading one lets them
  all go. Launch At and Scan Dir are saved.

To see which layers are paused from anywhere, hold *Fn*: they're red in the
left-hand column. The first five also work from an [Aux
click](controls-reference.md) or a Faders tile: pick one from the `Launch` group.

## Play FX

Effects for the moment: hold a tile for a stutter or a riser, let go and it's
over. The shipped patch has a set ready to try. To add your own:

1. In `Play > FX`, choose an **FX Type** and adjust its settings.
2. Choose an **Insert**, the part it works on: `master` for the whole mix, one
   of the FX buses, or a single instrument.
3. Choose **Assign** and press a tile, or several. Each one remembers all of it,
   whatever you change in the menu afterwards.
4. Press *Back* when you're done. Now the tiles play.

To clear a tile, press it again while you're still assigning the same effect, or
assign FX Type `none` to it.

| FX Type | What happens while you hold it |
|---|---|
| `stutter` | Grabs a slice and loops it. |
| `freeze` | Catches the moment in a shimmering tail that slowly darkens and fades. |
| `filter sweep` | Closes a lowpass down; let go and it opens back up. |
| `pitch` | Glides the sound up or down by semitones. |
| `tape stop` | The tape slows to a halt, pitch and all. Let go and it spins back up. |
| `reverse` | Listens for a moment, then plays what it heard backwards. |
| `gate` | Chops the sound into a rhythm. |
| `dub` | Throws the sound into echoes that keep trailing after you let go. |
| `wash` | Swells into a big reverb, then fades when you let go. |
| `HP riser` | Sweeps a highpass up for a build-up, then drops back open. |
| `crush` | Bitcrush and sample-rate grit, from a light fizz to a broken radio. |

### Holding several

Two types can run at once. While two are held, tiles of a third type dim and do
nothing.

Within one type, the newest press wins. Hold `pitch` +12, press `pitch` +7, and
+7 takes over; let go of it and +12 comes back. `pitch`, `filter sweep` and
`HP riser` glide to the new setting.

### Locking effects to the beat

Most of the types that keep time have a **Rate Mode**, **Time Mode** or
**Length Mode**. Set it to `note` and the effect follows the tempo: a riser at
1/1 takes exactly one bar, even if the tempo changes halfway. `Hz` or `ms` gives
you a fixed speed or time.

`gate` and `dub` start out on `note`, the others on `Hz` or `ms`.

A knob or fader bound to the `Hz` or `ms` setting does nothing while the mode is
on `note`.

**Load Defaults**, after an effect's own settings, puts the current type back to
stock. Your assigned tiles stay as they are.

## Playing from the performance view

Done with menus for a while? Press *Back* on the main menu, and the screen
becomes a big picture of your sound, with the layer, its Play page and the tempo
along the top. The grid and the Play pages work as usual.

- Click *Main* to change the picture: scope, spectrum, waterfall, the Aux knobs,
  or nothing at all.
- Turn *Main* to zoom into the scope, spectrum or waterfall.
- Aux encoders you've bound yourself keep their jobs. Free ones control the
  effect on the Play FX page, and the layer's behavior everywhere else. In the
  shipped patch, turning any of the three is already bound (see [Play with the
  shipped patch](behaviors.md#play-with-the-shipped-patch)).
- On the Aux knobs picture, you choose what they do: turn *Main* left for the
  automatic mapping, right for the bindings.
- *Back* takes you to the menu, right where you left it.

To start every session here, switch on `System > Display > View at Boot`. If
you'd rather *Back* never opened it, switch off `View on Back` in the same
place.
