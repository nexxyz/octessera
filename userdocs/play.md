# Play pages

Behaviors are the worlds; the Play pages are how you lean over the fence and
poke them. This page covers the Play pages, the Faders, the performance
view and Play FX. The worlds themselves are in
[Behaviors](behaviors.md).

![Where the Play pages reach in on the way from tile to sound: the Play area, highlighted in yellow](print/flow-simple-play.svg)

Play pages are performance overlays. They borrow the grid for a moment so you
can play the whole instrument instead of editing one layer.

The pages come in two banks on the right-hand grid column. Hold *Fn* for the
technical ones (from the bottom up: Mix, Pan, Route, Tempo, LFO, Faders) or *Shift* + *Fn* for the
musical ones (FX, XY, Transpose, Rate, Trigger Gate), then press a tile
in that column. Unlit tiles are free. *Fn* + *Back*, or *Fn* plus a layer in the left
column, leaves the page. Plain *Back* does too from inside a menu (a *Back* that only finishes a
row edit keeps the page), but on the main menu it opens
the [performance view](#playing-from-the-performance-view) instead (unless you turned `View on Back` off).

| Page | What the grid becomes | Use it for |
|---|---|---|
| Mix | One column per instrument. The bottom tile mutes and unmutes it (green is live, red is muted); the rows above set the volume, top row 100%, and a toast tells you where you landed. MIDI slots only get the mute: their volume is the receiving synth's business. | Dropping parts in and out. Hold *Shift* for the four FX buses and the master volume. Mutes are never saved. |
| Pan | One row per instrument; left edge is hard left, right edge hard right. | Placing instruments in the stereo field. Bus-routed instruments move their bus pan. MIDI slots stay dark here: their pan lives on the other end of the cable. |
| Route | One column per instrument. The bottom five rows pick direct or FX bus 1-4. In row 6 the first four tiles bypass the effects on buses B1-B4 and the next two bypass the Global FX slots; the last two do nothing. The top row picks the instrument that every effect with a **Source** (Duck, Gate, Filter Follow, Vocoder) listens to. | Sending a part through an effect bus, cutting the effects for a dry break, or pumping everything off a different kick. Bypass is never saved. |
| Tempo | The top five rows are tempo tiles from 50 to 240 BPM (the top-left one is Tap), then a row of -4..+4 nudges, then the two swing rows. | Grabbing a tempo, tapping one in, or dialing in swing: Swing A against Swing B, `4:4` straight. The Tap tile blinks with the beat. |
| LFO | One row per global LFO, bottom row is LFO1. The first tile switches it and glows with its wave; the rest pick a period from 1/8 to eight bars. Press a lit period again for its triplet; hold *Shift* for depth. | Slowing a wobble down to a long swell, or snapping it to the beat, without menu diving. |
| Faders | Eight vertical sliders, one per column; press a row to set that column's parameter there. Hold *Shift* for a second set of eight. | Riding 16 parameters of your choice, like a little fader box. |
| FX | Tiles you've assigned momentary effects to. | Press to start an effect, release to stop it. |
| XY | A two-axis touch surface. | Steering whatever you assign under `Play > XY > X Axis` and `Y Axis`. **Invert X**/**Invert Y** flip an axis, **Glide** smooths the moves, and **Release** picks whether it stays put or springs back to the center when you let go. *Shift* + tile parks it there after you let go. |
| Transpose | Left column turns each layer's transpose on or off (*Shift* + left column: all of them at once); the rest is a three-octave piano, and the top row is a hold-to-bend strip (center is no bend, springs back when you let go). **Bend Glide** sets how fast the strip gets there: 80 ms to start with, up to a full second for a lazy dive, and Off for a hard jump. Letting go takes almost twice as long. | Shifting Synth, FM, Plucked and enabled MIDI notes. Sampler and Drum tiles only follow when their **Follow Transp.** is on. The bend strip works per instrument instead: it bends every instrument a layer with its transpose switched on plays, whichever layer the note comes from, so an instrument played only by layers with transpose off, a Sampler or Drum without Follow Transp., or a disabled MIDI slot stays straight. The transposing itself isn't saved with the patch; Bend Glide is. |
| Rate | One row per layer, bottom row is Layer 1; the columns are step rates from 1/32 to 1/2, straight green and triplets blue. Hold *Shift* for each scanning layer's Scan Unit (straight in white). | Speeding a layer up or slowing it down mid-groove. Press a layer's lit tile to pull it back onto the bar at the next bar line. |
| Trigger Gate | One row per layer, bottom row is Layer 1. The first three columns pick `0%`, `custom` or `100%`. | Blocking, allowing or probability-gating each layer live. The bottom row's right three tiles set every layer with a behavior at once. Empty layers stay dark and are left alone. |

Trigger Gate sets the layer's `Trigger Prob.` mode, so the patch remembers it.
Hold *Fn* to see which layers are blocked: they're magenta in the left column.

## Faders

Each column of the Faders page is a slider with two targets, `Target` for a
plain press and `S+Target` for *Shift* + press, set under
`Play > Faders > Fader 1..8`. The bottom row is the target's **Range Min**,
the top row its **Range Max**, and **Invert** flips them. Each bar shows where
its parameter is right now, whoever moved it last.

Want buttons too? Turn up **Action Cols** and that many columns, counted from
the right, become tiles. Set one up in `Play > Faders > Tile Map`: pick a
**Type**, then either an action (the same ones an Aux click can run) or a
parameter that each press nudges up one step (*Shift* + press: down). Then
**Assign** and press the tile. Action tiles glow white, parameter tiles
yellow, and assigning Type `none` clears a tile.

## Playing from the performance view

Once a patch is going, press *Back* on the main menu. The screen turns into a
big picture of the master output, with the layer, its Play page and the tempo
along the top (under external sync, the tempo it is actually following). Play pages work as usual, and the Aux encoders follow along:
on Play FX they drive the effect, everywhere else the layer's own knobs.
Click *Main* to swap the picture (scope, spectrum, waterfall, the Aux knobs or
nothing at all) and turn it to zoom. On the Aux knobs picture, turning *Main*
instead picks what the knobs do: left for the automatic mapping, right for
your own bindings. *Back* takes you home to the menu, right
where you left it. To start every session there, switch on
`System > Display > View at Boot`.

## Play FX

Set up momentary effects under `Play > FX`: choose an **FX Type**, an
**Insert**, and its settings, then use **Assign** and press a tile. That
tile remembers the whole lot. Assigning FX Type `none` clears a tile. Hold the tile to
play the effect; let go and it winds down on its own terms.

| Type | What happens while you hold it |
|---|---|
| `stutter` | Grabs a slice and loops it. |
| `freeze` | Catches the moment in a shimmering tail that slowly darkens and fades while you hold. |
| `filter sweep` | Closes a lowpass down, then opens it back up. |
| `pitch` | Glides the sound up or down by semitones. |
| `tape stop` | The tape slows to a halt, pitch and all. Let go and it spins back up. |
| `reverse` | After one Length of listening, plays what it heard backwards. |
| `gate` | Chops the sound in time with the tempo, from 1/32T to 1/4, or at a fixed rate. |
| `dub` | Throws the sound into tempo-synced (or fixed-time) echoes that keep trailing after you let go. |
| `wash` | Swells into a big reverb that keeps listening, then fades over Release. |
| `HP riser` | Sweeps a highpass up for a build-up, then drops back open. |
| `crush` | Bitcrush and sample-rate grit, from a light fizz to a broken radio. |

- Stutter, gate and dub have a **Rate Mode** or **Time Mode**, just like a bus
  Delay: `Hz` or `ms` for a fixed rate or time, `note` to lock it to the
  tempo (and to an incoming clock, even mid-hold). Flip back and the speed
  stays where the note had it. A knob, fader, CC, X/Y or LFO bound to the Hz
  or ms row while a note mode hides it does nothing. When you flip back, a CC
  or X/Y lands the value it holds at once; a knob or fader turned meanwhile
  left no trace, so you get the speed the note had.
- Filter sweep, HP riser and tape stop get a **Time Mode** too, and reverse a
  **Length Mode**. One switch moves both sweep (or stop and start) times onto
  note values, so a 1/1 riser takes exactly one bar at whatever tempo you are
  at, and keeps up if the tempo moves mid-build. Switch back to
  `ms` and the times stay where the notes had them. They start out in `ms`, so
  your old tiles sound just as they did.
- Each FX Type keeps its own settings while you flip through the list, and
  **Defaults** (just above Aux Map, at the end of the effect's own rows) puts
  the current one back to stock.
  Tiles you already assigned keep exactly what they got.
- **Insert** is `master` (the whole mix), one of the FX buses, or a single
  instrument.
- Two effect types can run at once. While two are held, tiles of a third type
  dim and do nothing.
- Within one type, the newest press wins. Hold `pitch +12`, press `pitch +7`,
  and `+7` takes over; let go of it and `+12` comes back. `pitch`,
  `filter sweep` and `HP riser` glide to the new setting instead of
  restarting.
