# Behaviors

Each of the eight layers runs one behavior. A behavior is a small rule-based
world: you seed it, nudge it, sometimes interrupt it, and listen to what it
decides to become.

Run several at once. One layer might be a steady pulse, another a strange
little colony, another your own fingers. Things get interesting when they
disagree politely.

![Where behaviors sit on the way from tile to sound: the Build area, highlighted in green](print/flow-simple-build.svg)

Each layer remembers the settings of every behavior it has played. Try
`brain` on a `life` layer and switch back: your Life comes back just as you
left it, and a behavior the layer has never played starts from its defaults.
Anything bound to the old behavior's rows waits quietly until it returns, and
the switch tells you how many bindings went to sleep. **Defaults**, the last
row of the layer's page, asks first and then puts the behavior's settings back.
The world itself keeps going, unless a setting you changed only works on a fresh
world; then the question says `The world restarts.` before you commit. A
Sequencer keeps the steps you drew even then, a Looper its recording, and a
pattern behavior the tiles you pressed (unless Cycle goes back too), and the
question says so. Use
**Reset** when you want a fresh start anyway.

The grid only shows the layer you're on. To keep an eye on the others, switch on
**System > Display > Ghost Tiles** and their lit tiles glow faintly green
underneath.

What a behavior's tiles sound like is up to [Changing the sound](sound.md),
and which of their changes become notes is up to [Link](link.md). Playing the
whole instrument at once, with Mix, Faders and momentary effects, is the
business of the [Play pages](play.md).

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
| `life` | Seed a few cells and listen to birth, survival and death move through the grid. Glider Interval, Step and Add Glider add gliders. |
| `sequencer` | Set a manual rhythm, then give it accents: set Levels to `low/med/high`, hold a tile and turn *Main*. Add probability if it still feels too square. |
| `keys` | Press tiles to play; release to stop. Finger drumming, basically. |
| `raindrops` | Start with a sparse tile and let drops and ripples bloom outward. |
| `bounce` | Seed moving particles and listen to them ricochet off the walls; they pass right through each other. |

Want to finger-drum? Give a layer the `keys` behavior, leave its Quantize at
`immediate` and point its Link **Live Inst** at a Drum instrument. Now the
stamped tiles are your pads, and each tap sounds the moment you hit it. Your
fingers are just one more little world in the mix.

## A useful patch recipe

1. Use `sequencer` or `looper` into a `sampler` or `drum` and build a basic
   rhythm to ground the track.
2. Add a generative layer (`life`, `raindrops`, `bounce`, `bubbles` or `dla`)
   into a `synth`.
3. Paint some probability onto the sequencer tiles so the rhythm breathes.
4. Bind one or two Aux encoders to whatever you keep reaching for (*Fn* +
   click an Aux encoder on the highlighted row).
5. Open Play Mix or Trigger Gate and perform the layers (see [Play pages](play.md)).


## Full behavior catalog

Names are shown as they appear on the OLED. Behaviors are grouped by category
in **Build**.

The pattern behaviors (`weave` and everything under Rhythm and Musical) draw a
fresh page of pattern once per Cycle. Let a Link scan play them column by
column; without one they fire a single burst per page, which is a fine trick,
just not a rhythm. Picking `euclid`, `polyrhythm`, `breaks`, `clave`, `groove`,
`contour` or `cadence` switches the scan on for you; the other seven start with
Scan Mode `none`, so turn it on yourself. Each one's **Pattern** row picks the variation, and the same
number always brings the same one back.

Press a tile to argue with the pattern: a lit hit goes out, a dark tile gets
one, and your edit stays put, scrolling along with the pattern and coming back
wherever the pattern repeats. A short lane (polyrhythm and euclid have a few)
repeats inside one screen, so the same edit can show in more than one column.
Turning Pattern, Density or Variation keeps your edits; a new Cycle or
**Reset** wipes the slate. With Note Preview on you hear the press right away,
otherwise it waits politely for the scan.

| Behavior | Category | What it's good for |
|---|---|---|
| `none` | Human | Inactive layer, for when you want space or are setting up. |
| `keys` | Human | Press a tile to play, release it to stop. Immediate and human. |
| `looper` | Human | Records what you play on its layer and loops it back; Punch In/Out switches overdub on and off. See [Looper recording](#looper-recording). |
| `sequencer` | Human | A manual grid sequence for anchoring the more generative layers. It can hold up to 4x4 pages of 8x8: pick the page in view with Page X and Page Y, or let Advance turn the pages for you every few steps (stepping at 1/8, Advance 8 turns once a bar; a scanning layer steps at its Scan Unit). With Levels at `low/med/high` every tile plays Low, Med or High and lights up green, yellow or magenta, the same soft-to-strong colors as Sampler Assign and the probability map: hold a tile and turn *Main* to move it (turn below Low and it goes off). A tap lights a tile at Med. The Low, Med and High rows set how hard each level hits, and every tile at that level follows along, so an Aux on `High` pushes all the accents at once, and `Low` at 0 makes the ghost notes vanish. At `on/off` there is just one row, Intensity, for how hard the whole pattern hits, *Main* stays with the menu even while you hold a tile, and every tile keeps its level for when you switch back. |
| `weave` | Human | Diagonal bands crossing a second, steadily drifting lattice, like threads in a weave. |
| `breaks` | Rhythm | A broken beat scrolling across the grid, with ghost hits scattered over the top rows. |
| `clave` | Rhythm | A compact clave-style cell, rotated and shared across lanes. |
| `euclid` | Rhythm | Evenly spread hits across uneven lane lengths. Simple controls, surprisingly useful loops. |
| `fills` | Rhythm | A base groove that opens up into denser fills near phrase ends. |
| `groove` | Rhythm | Four on the floor, snares on 2 and 4, eighth hats. Variation nudges, drops and syncopates everything except the kick on the one. |
| `polyrhythm` | Rhythm | Lanes with different loop lengths shifting against each other. |
| `cadence` | Musical | Harmonic movement with repeated tension and resolution points. |
| `canon` | Musical | A melody in the low rows, answered a few steps later by the same melody four rows up. Variation sets how late the answer comes. |
| `chords` | Musical | Moving triad-like tiles for harmonic blocks and chord strikes. |
| `contour` | Musical | A zigzag line rising and falling across the grid, so the melody's shape comes first. |
| `motif` | Musical | One eight-note melody line that shifts along and climbs a row or two before dropping back. |
| `ostinato` | Musical | A repeating melodic figure that shifts without losing its anchor. |
| `phrase` | Musical | Motif's melody and Contour's zigzag joined into one long sentence, with a breath at the end. |
| `ant` | Cellular | Langton-style: a tiny agent walks the grid and flips cells as it goes. Walk off one edge and you're back on the other. |
| `brain` | Cellular | Brian's Brain states. Leaves trails and pulses rather than plain living and dying. Its edges wrap around, so ripples leaving one side come back on the other. |
| `cyclic` | Cellular | Multi-state wave fronts chasing each other round the grid. |
| `forest fire` | Cellular | Trees grow, catch from burning neighbors and occasionally get zapped by lightning. Presses set tiles burning. |
| `life` | Cellular | Conway-style cells that are born, survive and die, plus optional glider injection. |
| `predator prey` | Cellular | Grass feeds herbivores, herbivores feed predators, and starvation keeps the ecosystem moving. A press cycles its tile through empty, grass, herbivore and predator. A well-fed animal plays harder than a starving one. |
| `twinkle` | Cellular | Stars appear one at a time, linger and fade. Cluster Bias decides whether they bunch up or scatter. |
| `ink` | Fields | Pigment blooms, diffuses and fades. Press for a splash, then listen as it thins out. The more ink on a tile, the harder it plays. |
| `ising` | Fields | Magnetic domains flipping under temperature, noise and field pressure. |
| `kuramoto` | Fields | Coupled phases drifting toward sync. Notes come at wrap flashes, not from a permanently lit grid. |
| `lightning` | Fields | Branching leaders crawl toward a target edge, flash when they connect, then decay and restart. A press starts a strike from its tile. It creeps along softly and cracks hard when it connects. |
| `raindrops` | Fields | Drops and ripples. Great for sparse starts that bloom into motion. Ripples play softer the wider they get. |
| `reaction diffusion` | Fields | Two chemicals chasing each other into spots and edges. Seed it and let it brew. Dense spots play harder than thin edges. |
| `rivers` | Fields | Rain falls, water finds downhill paths, and the terrain slowly erodes. A press pours water on its tile. Deep water plays harder than a trickle. |
| `wave` | Fields | A vibrating membrane: impulses travel, reflect at the edges and fade. The wider the swing, the harder the note. |
| `fractal explorer` | Geometry | A drifting Mandelbrot/Julia explorer that turns changes in detail into accents. |
| `maze growth` | Geometry | Maze corridors carve, walkers wander them, and old passages sometimes crumble back to wall. |
| `shapes` | Geometry | Rings, disks, diamonds, crosses or x's grow out from a tile; crossing outlines cancel out, while disks just relight. |
| `coral` | Growth | Competing colonies grow along exposed edges, leave skeletons and break off in chunks. A press plants colony A, B, or clears the tile, in turn. |
| `cracks` | Growth | Crack tips crawl through stressed glass until the pane shatters and clears. The more stress a tile broke under, the harder the snap. |
| `crystal growth` | Growth | Icy clusters spreading by cross, diagonal or snowflake symmetry. Press to seed or refresh. |
| `dla` | Growth | Diffusion-limited aggregation. Slow-growing clusters; more sculpture than step sequencer. |
| `physarum` | Growth | Slime agents sniff trails and food, leaving evaporating paths. A press puts food on a tile, or takes it away. |
| `vines` | Growth | Tendrils climb toward light, branch, leaf out and prune themselves back. |
| `boids` | Motion | A small flock steering by separation, alignment and cohesion. It chirps when agents enter new tiles. Fast agents play harder. |
| `bounce` | Motion | Particles bouncing through the grid. Good for kinetic, repeating patterns. Fast particles hit harder. |
| `bubbles` | Motion | Bubbles rise from the bottom, merge when they touch and vanish past the top. Big ones land with more weight. |
| `gravity` | Motion | Sand grains fall, slide and settle, and flip direction when you invert gravity. |
| `lava lamp` | Motion | Soft blobs drift, merge and split. The thickest part of a blob plays hardest. |
| `orbit` | Motion | Particles circling a moving attractor, flickering as they cross tiles. Fast particles play harder. |
| `sand ripples` | Motion | Wind pushes grains into migrating dune crests. Gust it, shift the wind, listen to the ridges move. Tall dunes play harder than low ones. |
| `blockout` | Games | A CPU paddle knocks the ball into a rainbow wall. Every brick it breaks flashes and plays a note on its way out, cleared rows drop new ones on top, and a press fills a gap in the wall. Paddle hits and breaking bricks are accented. |
| `pong` | Games | Two CPU paddles rally a ball, and every step of it is a note. Lower CPU Skill for shorter rallies; press an edge column to nudge that paddle, or press the court to put the ball right there and see who gets caught out. Paddle hits are accented. |

### What makes a world play louder

Some worlds don't play every note alike. Where something in there has a real
strength, like speed, size or impact, you hear it as
[intensity](link.md#intensity-how-hard-a-tile-plays), which is how hard the note
is hit. The table above says which worlds do this, and what counts.

The `sequencer` plays the levels you set and the `looper` what you recorded.
Every other world plays all its tiles alike, at 96. Too lively, or not lively
enough? The layer's Intensity **Amount** and **Offset** in Link are the place to
argue about it.

### Looper recording

The Looper records your grid presses and releases (and a
[MIDI keyboard](midi.md#recording-a-keyboard-into-a-looper) on its channel).
You hear a press at once, and the loop plays it back through the layer's
events. Each press lands on the nearest step, so a slightly late tap still
sits on the beat. Stopped or paused, it goes on the step the playhead
sits on, so single-step to where you want it. Keyboard notes come back as soft
or as hard as you played them; the grid can't feel your fingers, so its presses
all count as 96. **Length** only sets the loop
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
