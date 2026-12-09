# Behaviors and Play pages

Each of the eight layers runs one behavior. A behavior is a small rule-based
world: you seed it, nudge it, sometimes interrupt it, and listen to what it
decides to become.

Run several at once. One layer might be a steady pulse, another a strange
little colony, another your own fingers. Things get interesting when they
disagree politely.

The grid only shows the layer you're on. To keep an eye on the others, switch on
**System > Display > Ghost Tiles** and their lit tiles glow faintly green
underneath.

What a behavior's tiles sound like is up to [Changing the sound](sound.md),
and which of their changes become notes is up to [Link](link.md).

## Start with the shipped patch

The shipped patch is a good place to start; [your first ten
minutes](first-ten-minutes.md#2-press-play) lists what each layer plays.
Layer 5 starts asleep at a 0% Trigger Gate: *Shift* + *Fn* and its
left-column tile wakes it. The Faders page is set up to play with it, and
the other pages all have something on them to press.

The Aux encoders come bound, too. *Aux 1* opens and closes the synth's filter
(hold *Shift* for the Sampler's), *Aux 2* turns the synth's delay up and down
(*Shift*: how long it keeps echoing), and *Aux 3* sets how busy Layer 5's sky
is, with a click to reseed the stars (*Shift*: FM Glass's metallic edge, and a
click that clears the sky).

Layer 6 is the quiet one. `raindrops` falls into the Default drum kit, but only
the bottom row has drums stamped on it, and trigger probability skips about
half of the landings: a stray tom, rim or ghost snare every bar or so. Turn up
Splash Radius in Build for splashes, or shorten the Interval for a proper
downpour.

These five behaviors make a good first tour:

| Behavior | First thing to try |
|---|---|
| `life` | Seed a few cells and listen to birth, survival and death move through the grid. Glider Interval, Step and Spawn Glider add gliders. |
| `sequencer` | Set a manual rhythm, then add probability if it feels too square. |
| `keys` | Press tiles to play; release to stop. Finger drumming, basically. |
| `raindrops` | Start with a sparse tile and let drops and ripples bloom outward. |
| `bounce` | Seed moving particles and listen to their repeating collisions. |

Want to finger-drum? Give a layer the `keys` behavior, leave its Quantize at
`immediate` and point its Link **Live Inst** at a Drum instrument. Now the
stamped tiles are your pads, and each tap sounds the moment you hit it. Your
fingers are just one more little world in the mix.

## Play pages

Play pages are performance overlays. They borrow the grid for a moment so you
can play the whole instrument instead of editing one layer.

The pages come in two banks on the right-hand grid column. Hold *Fn* for the
technical ones (from the bottom up: Mix, Pan, Route, Tempo, LFO, Faders) or *Shift* + *Fn* for the
musical ones (FX, XY, Transpose, Rate, Trigger Gate), then press a tile
in that column. Unlit tiles are free. *Back*, or *Fn* plus a layer in the left
column, leaves the page.

| Page | What the grid becomes | Use it for |
|---|---|---|
| Mix | One column per instrument. The bottom tile mutes and unmutes it (green is live, red is muted); the rows above set the volume, top row 100%. | Dropping parts in and out. Hold *Shift* for the four FX buses and the master volume. Mutes are never saved. |
| Pan | One row per instrument; left edge is hard left, right edge hard right. | Placing instruments in the stereo field. Bus-routed instruments move their bus pan. |
| Route | One column per instrument. The bottom five rows pick direct or FX bus 1-4. In row 6 the first four tiles bypass the effects on buses B1-B4 and the next two bypass the Global FX slots; the last two do nothing. The top row picks the instrument every duck listens to. | Sending a part through an effect bus, cutting the effects for a dry break, or pumping everything off a different kick. Bypass is never saved. |
| Tempo | The top five rows are tempo tiles from 50 to 240 BPM (the top-left one is Tap), then a row of -4..+4 nudges, then the two swing rows. | Grabbing a tempo, tapping one in, or dialing in swing: Swing A against Swing B, `4:4` straight. The Tap tile blinks with the beat. |
| LFO | One row per global LFO, bottom row is LFO1. The first tile switches it and glows with its wave; the rest pick a period from 1/8 to eight bars. Press a lit period again for its triplet; hold *Shift* for depth. | Slowing a wobble down to a long swell, or snapping it to the beat, without menu diving. |
| Faders | Eight vertical sliders, one per column; press a row to set that column's parameter there. Hold *Shift* for a second set of eight. | Riding 16 parameters of your choice, like a little fader box. |
| FX | Tiles you've assigned momentary effects to. | Press to start an effect, release to stop it. |
| XY | A two-axis touch surface. | Steering whatever you assign under `Play > XY > X Axis` and `Y Axis`. **Invert X**/**Invert Y** flip an axis, **Glide** smooths the moves, and **Release** picks whether it stays put or springs back to the center when you let go. *Shift* + tile parks it there after you let go. |
| Transpose | Left column picks which layers follow (*Shift* + left column: all of them); the rest is a three-octave piano. | Shifting Synth, FM, Plucked and enabled MIDI notes. Sampler and Drum tiles only follow when their **Follow Transp.** is on. Not saved with the patch. |
| Rate | One row per layer, bottom row is Layer 1; the columns are step rates from 1/32 to 1/2, straight green and triplets blue. Hold *Shift* for each scanning layer's Scan Unit (straight in white). | Speeding a layer up or slowing it down mid-groove. Press a layer's lit tile to pull it back onto the bar at the next bar line. |
| Trigger Gate | One row per layer, bottom row is Layer 1. The first three columns pick `0%`, `custom` or `100%`. | Blocking, allowing or probability-gating each layer live. The bottom row's right three tiles set every layer at once. |

Trigger Gate sets the layer's `Trigger Prob.` mode, so the patch remembers it.
Hold *Fn* to see which layers are blocked: they're magenta in the left column.

### Faders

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

### Playing from the performance view

Once a patch is going, press *Back* on the main menu. The screen turns into a
big picture of the master output, with the layer, its Play page and the tempo
along the top. Play pages work as usual, and the Aux encoders follow along:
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
| `gate` | Chops the sound in time with the tempo, from 1/32T to 1/4. |
| `dub` | Throws the sound into tempo-synced echoes that keep trailing after you let go. |
| `wash` | Swells into a big reverb that keeps listening, then fades over Release. |
| `HP riser` | Sweeps a highpass up for a build-up, then drops back open. |
| `crush` | Bitcrush and sample-rate grit, from a light fizz to a broken radio. |

- **Insert** is `master` (the whole mix), one of the FX buses, or a single
  instrument.
- Two effect types can run at once. While two are held, tiles of a third type
  dim and do nothing.
- Within one type, the newest press wins. Hold `pitch +12`, press `pitch +7`,
  and `+7` takes over; let go of it and `+12` comes back. `pitch`,
  `filter sweep` and `HP riser` glide to the new setting instead of
  restarting.

## A useful patch recipe

1. Use `sequencer` or `looper` into a `sampler` or `drum` and build a basic
   rhythm to ground the track.
2. Add a generative layer (`life`, `raindrops`, `bounce`, `bubbles` or `dla`)
   into a `synth`.
3. Paint some probability onto the sequencer tiles so the rhythm breathes.
4. Bind one or two Aux encoders to whatever you keep reaching for (*Fn* +
   click an Aux encoder on the highlighted row).
5. Open Play Mix or Trigger Gate and perform the layers.

## Full behavior catalog

Names are shown as they appear on the OLED. Behaviors are grouped by category
in **Build**.

The pattern behaviors (`weave` and everything under Rhythm and Musical) draw a
fresh page of pattern once per Cycle. Let a Link scan play them column by
column; without one they fire a single burst per page, which is a fine trick,
just not a rhythm. Each one's **Pattern** row picks the variation, and the same
number always brings the same one back.

| Behavior | Category | What it's good for |
|---|---|---|
| `none` | Human | Inactive layer, for when you want space or are setting up. |
| `keys` | Human | Press a tile to play, release it to stop. Immediate and human. |
| `looper` | Human | Records what you play on its layer and loops it back; Punch In/Out switches overdub on and off. See [Looper recording](#looper-recording). |
| `sequencer` | Human | A manual grid sequence for anchoring the more generative layers. It can hold up to 4x4 pages of 8x8: pick the page in view with Page X and Page Y, or let Advance turn the pages for you every few steps (stepping at 1/8, Advance 8 turns once a bar; a scanning layer steps at its Scan Unit). |
| `weave` | Human | Two interlaced melodic strands crossing the grid. Quick counterpoint-ish motion. |
| `breaks` | Rhythm | A rearranging breakbeat grid: kicks, cuts, gaps and glitchy fragments. |
| `clave` | Rhythm | A compact clave-style cell, rotated and shared across lanes. |
| `euclid` | Rhythm | Evenly spread hits across uneven lane lengths. Simple controls, surprisingly useful loops. |
| `fills` | Rhythm | A base groove that opens up into denser fills near phrase ends. |
| `groove` | Rhythm | A coherent kick/snare/hat-style grid for fast beat foundations. |
| `polyrhythm` | Rhythm | Lanes with different loop lengths shifting against each other. |
| `cadence` | Musical | Harmonic movement with repeated tension and resolution points. |
| `canon` | Musical | A melody in the low rows, answered a few steps later by the same melody four rows up. Variation sets how late the answer comes. |
| `chords` | Musical | Moving triad-like tiles for harmonic blocks and chord strikes. |
| `contour` | Musical | Melody-like tiles following rise, fall, arch and valley shapes. |
| `motif` | Musical | A short melodic shape that mutates, folds and returns. |
| `ostinato` | Musical | A repeating melodic figure that shifts without losing its anchor. |
| `phrase` | Musical | A phrase-shaped pattern with opening, development, rest and return. |
| `ant` | Cellular | Langton-style: a tiny agent walks the grid and flips cells as it goes. |
| `brain` | Cellular | Brian's Brain states. Leaves trails and pulses rather than plain living and dying. |
| `cyclic` | Cellular | Multi-state wave fronts chasing each other round the grid. |
| `forest fire` | Cellular | Trees grow, catch from burning neighbors and occasionally get zapped by lightning. Presses plant and ignite. |
| `life` | Cellular | Conway-style cells that are born, survive and die, plus optional glider injection. |
| `predator prey` | Cellular | Grass feeds herbivores, herbivores feed predators, and starvation keeps the ecosystem moving. |
| `twinkle` | Cellular | Stars appear one at a time, linger and fade. Cluster Bias decides whether they bunch up or scatter. |
| `ink` | Fields | Pigment blooms, diffuses and fades. Press for a splash, then listen as it thins out. |
| `ising` | Fields | Magnetic domains flipping under temperature, noise and field pressure. |
| `kuramoto` | Fields | Coupled phases drifting toward sync. Notes come at wrap flashes, not from a permanently lit grid. |
| `lightning` | Fields | Branching leaders crawl toward a target edge, flash when they connect, then decay and restart. |
| `raindrops` | Fields | Drops and ripples. Great for sparse starts that bloom into motion. |
| `reaction diffusion` | Fields | Two chemicals chasing each other into spots and edges. Seed it and let it brew. |
| `rivers` | Fields | Rain falls, water finds downhill paths, and the terrain slowly erodes. |
| `wave` | Fields | A vibrating membrane: impulses travel, reflect at the edges and fade. |
| `fractal explorer` | Geometry | A drifting Mandelbrot/Julia explorer that turns changes in detail into accents. |
| `maze growth` | Geometry | Maze corridors carve, walkers wander them, and old passages sometimes crumble back to wall. |
| `shapes` | Geometry | Geometric areas and edges as musical material, with a visible skeleton. |
| `coral` | Growth | Competing colonies grow along exposed edges, leave skeletons and break off in chunks. |
| `cracks` | Growth | Crack tips crawl through stressed glass until the pane shatters and clears. |
| `crystal growth` | Growth | Icy clusters spreading by cross, diagonal or snowflake symmetry. Press to seed or refresh. |
| `dla` | Growth | Diffusion-limited aggregation. Slow-growing clusters; more sculpture than step sequencer. |
| `physarum` | Growth | Slime agents sniff trails and food, leaving evaporating paths. |
| `vines` | Growth | Tendrils climb toward light, branch, leaf out and prune themselves back. |
| `boids` | Motion | A small flock steering by separation, alignment and cohesion. It chirps when agents enter new tiles. |
| `bounce` | Motion | Particles bouncing through the grid. Good for kinetic, repeating patterns. |
| `bubbles` | Motion | Bubbles rise from the bottom, merge when they touch and vanish past the top. |
| `gravity` | Motion | Sand grains fall, slide and settle, and flip direction when you invert gravity. |
| `lava lamp` | Motion | Soft blobs drift, merge and split. |
| `orbit` | Motion | Particles circling a moving attractor, flickering as they cross tiles. |
| `sand ripples` | Motion | Wind pushes grains into migrating dune crests. Gust it, shift the wind, listen to the ridges move. |
| `blockout` | Games | A CPU paddle knocks the ball into a rainbow wall. Every brick it breaks flashes and plays a note on its way out, cleared rows drop new ones on top, and a press fills a gap in the wall. |
| `pong` | Games | Two CPU paddles rally a ball, and every step of it is a note. Lower CPU Skill for shorter rallies; press an edge column to nudge that paddle, or press the court to put the ball right there and see who gets caught out. |

### Looper recording

The Looper records your grid presses and releases (and a
[MIDI keyboard](midi.md#recording-a-keyboard-into-a-looper) on its channel).
You hear a press at once, and the loop plays it back through the layer's
events. Each press lands on the nearest step, so a slightly late tap still
sits on the beat. Stopped or paused, it goes on the step the playhead
sits on, so single-step to where you want it. **Length** only sets the loop
window: shortening it hides steps instead of erasing them.

## Seeds: surprises you can keep

By default every random-ish world rolls fresh dice each time. If a layer just
did something you love, switch on `Build > Lx > Seeded`, and
`Link > Lx > Seeded` too if trigger probability or a random arp is part of the
magic.

Seeded layers all follow the one `Build > Seed` number (1 to 9999), and their
dice restart from it whenever you play from stop or load the patch. A world
that has already grown keeps growing from where it is, so for the same weather
again, reload the patch (or Reset the layer). Turn Seed to reroll every seeded
layer at once. Your live playing still nudges things, which is rather the
point.
