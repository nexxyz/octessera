# Behaviors

A behavior is a small world with its own rules: a colony of cells, a flock, a
pile of sand, a drum pattern. You seed it, nudge it, sometimes interrupt it, and
listen to what it makes of that.

There are eight layers, and each one runs a behavior. One might be a steady
pulse, another a strange little colony, another your own fingers. Things get
interesting when they disagree politely.

![Where behaviors sit on the way from tile to sound: the Build area, highlighted in green](print/flow-simple-build.svg)

## Pick a world

Hold *Fn* and press a tile in the left-hand grid column to choose a layer. Then
open `Build > Lx > Beh.` and pick a behavior. Its settings appear on the layer's
page, right below. **Step Rate** is the one they all share: how fast the world
moves. Every world takes its first step right when you press Play.

Many worlds that feed themselves have an **Interval** and a **Step**: how many
steps from one spawn to the next, and which step of those it lands on. The count
starts when you press Play, so Step 0 is the downbeat. With a Step Rate of 1/8
and Interval 8, Step 0 spawns on every bar, and Step 2 one beat later. Change
the Step Rate while it plays, and you hear it from the next step. The count goes on
as if you'd had that rate all along, so your drops stay in time. [The rule for all counts](link.md#what-happens-to-loops-and-page-turns)
has the rest.

These five make a good first tour:

| Behavior | First thing to try |
|---|---|
| `life` | Light a few cells and listen to them being born, surviving and dying. **Add Glider** sends a little traveler across the grid. |
| `sequencer` | Draw a rhythm by hand. Every tile stays where you put it. |
| `keys` | Press tiles to play, let go to stop. |
| `raindrops` | Press a tile and let the ripples spread. |
| `bounce` | Press a few tiles, then listen to the balls ricochet off the walls. |

The grid only shows the layer you're on. To keep an eye on the others, switch on
`System > Display > Ghost Tiles`, and their lit tiles glow faintly green
underneath.

### Swap worlds without losing one

Try `brain` on a `life` layer and switch back: your Life settings return just as
you left them. Aux encoders and faders you had bound to the old behavior wait
for it too.

Near the end of the layer's page are three ways to start over:

- **Clear Grid** empties the grid and keeps your settings. Worlds that add new
  tiles by themselves start filling it again. You'll find it wherever an empty
  grid makes sense. In a `sequencer` it empties the page you see.
- **Restart Layer** starts the world afresh with the settings you see. *Shift* +
  *Back* does the same. What you made yourself stays: steps you drew, loops you
  recorded, hits you pressed into a pattern. The new world joins in time, so a
  loop or a scan line plays on from where it is. To send those back to their start
  too, use the [Launch page](play.md#launch). Keys you're
  still holding keep sounding until you let go.
- **Load Defaults** puts the settings back and usually keeps the world. If the world
  has to restart, it says so before you confirm. Drawn steps and recordings stay
  either way. Worlds without settings of their own don't have it.

## Play with the shipped patch

[Your first ten minutes](first-ten-minutes.md#2-press-play) lists what each
layer plays. The Aux encoders are ready to use as well:

| Encoder | Turn | With *Shift* |
|---|---|---|
| *Aux 1* | Opens and closes the synth's filter | The same for the Sampler |
| *Aux 2* | Turns the synth's echo up and down | How long it keeps echoing |
| *Aux 3* | How many stars Layer 5 has; click for new ones | How metallic they sound; click to clear them |

Layer 5 starts asleep. Hold *Shift* + *Fn* and press the fifth tile up in the
left-hand column to wake it.

Layer 6 is meant to be quiet: `raindrops` that hit a stray drum now and then.
For a proper downpour, turn its Interval down to 1 or 2 (`Off` stops the rain)
and its Splash Radius up in Build.

## Build a patch with several

One world is a sound. A few that listen to each other are a track. This recipe
works well:

1. Start with a rhythm to hold on to: `sequencer` or `looper` on a Drum or
   Sampler.
2. Add a world with a mind of its own, like `life`, `raindrops`, `bounce`,
   `bubbles` or `dla`, on a Synth.
3. Let the rhythm breathe: leave a few of its tiles to
   [chance](link.md#trigger-probability-not-every-time).
4. Put what you keep reaching for on a knob: highlight the setting, hold *Fn*
   and click an Aux encoder.
5. Perform it with the [Play pages](play.md): Mix and Trigger Gate are good
   places to start.

For how a world sounds, see [Changing the sound](sound.md). For which tiles make
notes, see [Link](link.md).

### Finger drumming

Your fingers are one more little world in the mix. Give a layer the `keys`
behavior, leave its Quantize at `immediate`, and set `Link > Lx > Events > Live
Inst` to a Drum. The tiles with a drum on them are now your pads, and each one
sounds the moment you hit it.

## Full behavior catalog

Grouped and named as in the menu.

### Human

| Behavior | What it's good for |
|---|---|
| `none` | An empty layer, for when you want space. |
| `keys` | Press a tile to play, let go to stop. |
| `looper` | Records what you play and loops it. See [Looper recording](#looper-recording). |
| `sequencer` | Steps you draw by hand, a good anchor for the wilder layers. See [accents and pages](#sequencer-accents-and-pages). |
| `weave` | Diagonal bands crossing a slowly drifting lattice, like threads in a weave. A [pattern world](#pattern-worlds). |

### Rhythm

All of these are [pattern worlds](#pattern-worlds).

| Behavior | What it's good for |
|---|---|
| `breaks` | A broken beat scrolling across the grid, with extra hits scattered over the top. |
| `clave` | A compact clave-style figure, rotated and shared across lanes. |
| `euclid` | Evenly spread hits across uneven lane lengths. Simple controls, surprisingly useful loops. |
| `fills` | A base groove that opens up into denser fills near phrase ends. |
| `groove` | Four on the floor, snares on 2 and 4, eighth hats. Variation nudges, drops and syncopates everything except the kick on the one. |
| `polyrhythm` | Lanes with different loop lengths shifting against each other. |

### Musical

These are [pattern worlds](#pattern-worlds) too.

| Behavior | What it's good for |
|---|---|
| `cadence` | Harmonic movement with repeated tension and resolution. |
| `canon` | A low melody, answered a few steps later by the same melody four grid rows up. Variation sets how late the answer comes. |
| `chords` | Moving triad-like tiles for harmonic blocks and chord strikes. |
| `contour` | A zigzag line rising and falling across the grid, so the melody's shape comes first. |
| `motif` | One eight-note melody that shifts along and climbs a little before dropping back. |
| `ostinato` | A repeating figure that shifts without losing its anchor. |
| `phrase` | Motif's melody and Contour's zigzag joined into one long sentence, with a breath at the end. |

### Cellular

| Behavior | What it's good for |
|---|---|
| `ant` | A tiny ant walks the grid and flips tiles as it goes. Walk off one edge and you're back on the other. |
| `brain` | Leaves trails and pulses rather than plain living and dying. Ripples leaving one side come back on the other. |
| `cyclic` | Wave fronts chasing each other round the grid. |
| `forest fire` | Trees grow, catch from burning neighbors and occasionally get zapped by lightning. Presses set tiles burning. |
| `life` | Conway's Game of Life: cells are born, survive and die. It can send in gliders on its own. |
| `predator prey` | Grass feeds herbivores, herbivores feed predators, and hunger keeps things moving. A press cycles its tile through empty, grass, herbivore and predator. A well-fed animal plays harder than a starving one. |
| `twinkle` | Stars appear one at a time, linger and fade. Cluster Bias decides whether they bunch up or scatter. |

### Fields

| Behavior | What it's good for |
|---|---|
| `ink` | Ink blooms, spreads and fades. Press for a splash, then listen as it thins out. The more ink on a tile, the harder it plays. |
| `ising` | Magnetic patches flipping under temperature, noise and a magnetic field. |
| `kuramoto` | Many little clocks drifting toward sync. Notes come in flashes, not from a permanently lit grid. |
| `lightning` | A press starts a strike from its tile. It creeps along softly, branches, and cracks hard when it connects. |
| `raindrops` | Drops and ripples. Great for sparse starts that bloom into motion. Ripples play softer the wider they get. |
| `reaction diffusion` | Two chemicals chasing each other into spots and edges. Seed it and let it brew. Dense spots play harder than thin edges. |
| `rivers` | Rain falls, water finds its way downhill, and the ground slowly erodes. A press pours water on its tile. Deep water plays harder than a trickle. |
| `wave` | A vibrating skin: a push travels, reflects at the edges and fades. The wider the swing, the harder the note. |

### Geometry

| Behavior | What it's good for |
|---|---|
| `fractal explorer` | Drifts through a Mandelbrot or Julia fractal and turns new detail into notes. |
| `maze growth` | Corridors carve, walkers wander them, and old passages crumble back to wall. |
| `shapes` | Rings, disks, diamonds, crosses or x's grow out from a tile. Crossing outlines cancel out; disks just light up again. |

### Growth

| Behavior | What it's good for |
|---|---|
| `coral` | Rival colonies grow, leave skeletons and break off in chunks. A press plants colony A, then B, then clears the tile. |
| `cracks` | Cracks crawl through stressed glass until the pane shatters. The more stress a tile broke under, the harder the snap. |
| `crystal growth` | Icy clusters spreading in a cross, diagonal or snowflake pattern. Press to seed or refresh. |
| `dla` | Wandering specks stick together into slow-growing clusters. More sculpture than step sequencer. |
| `physarum` | Slime sniffs out trails and food, leaving paths that fade. A press puts food on a tile, or takes it away. |
| `vines` | Tendrils climb toward the light, branch, leaf out and prune themselves back. |

### Motion

| Behavior | What it's good for |
|---|---|
| `boids` | A small flock that chirps when its members enter new tiles. The fast ones play harder. |
| `bounce` | Balls bouncing off the walls and passing through each other. Good for lively, repeating patterns. Fast balls hit harder. |
| `bubbles` | Bubbles rise from the bottom, merge when they touch and vanish past the top. Big ones land with more weight. |
| `gravity` | Sand falls, slides and settles, and changes its mind when you flip gravity. |
| `lava lamp` | Soft blobs drift, merge and split. The thickest part of a blob plays hardest. |
| `orbit` | Particles circle a moving center, flickering as they cross tiles. Fast ones play harder. |
| `sand ripples` | Wind pushes sand into wandering dunes. Gust it, shift the wind, listen to the ridges move. Tall dunes play harder than low ones. |

### Games

| Behavior | What it's good for |
|---|---|
| `blockout` | A CPU paddle knocks a ball into a rainbow wall, and every brick it breaks plays a note. Press a gap in the wall to fill it. Paddle hits and breaking bricks are accented. |
| `pong` | Two CPU paddles rally a ball, and every step of it is a note. Lower CPU Skill for shorter rallies. Press an edge column to nudge that paddle, or the court to put the ball right there and see who gets caught out. Paddle hits are accented. |

### Listening

These three have ears. They watch what octessera itself is playing and draw it on
the grid, so one layer's music becomes another layer's notes.

| Behavior | What it's good for |
|---|---|
| `spectrum` | Eight bars, bass on the left, treble on the right. The louder a range of pitches, the higher its bar and the harder it plays. |
| `volumes` | One bar per instrument, as loud as it plays right now. Turn an instrument down or mute it, and its bar goes too. |
| `waveform` | The wave itself, one tile per column, a fresh snapshot every step. The further it swings from the middle, the harder it plays. Silence is dark. |

**Listen To** picks whose sound it is. `spectrum` and `waveform` listen to the whole
mix (`master`), one instrument (`I1` to `I8`) or one FX bus (`B1` to `B4`).
`volumes` watches all the instruments (`insts`), or all the buses, with the master
in the sixth column. `off` closes its ears, and these three go dark. Picking a behavior
puts **Listen To** back where that behavior starts.

Press a tile and that column jumps to your finger. You hear it, and it stays for the
next step before the sound takes over again. A key on a MIDI keyboard does the same,
as loud as you strike it.

Some things to try:

- Point `spectrum` at your drums and let it play a quiet synth.
- Turn a [scan line](link.md#scanning-a-line-that-plays-the-grid) loose on
  `volumes`, and it reads your mix from left to right.
- Let a layer listen to the master while it plays into it. It hears itself, and
  things get wonderfully out of hand. Its instrument's volume is your brake.

- Mute `I3` and leave a `spectrum` listening to it. It stays lit, because it hears the
  instrument before its volume, so a silent instrument can still play another layer.

Two things they can't do: hear an instrument set to MIDI, since that one makes its
sound somewhere else, and play while the song is stopped.

## Pattern worlds

`weave` and everything under Rhythm and Musical work differently: they draw a
whole page of pattern at once, and a new one after every **Cycle** steps. You
choose the kind of pattern, they come up with the details.

**Let a scan play them.** A pattern wants to be read from left to right by a
[scan line](link.md#scanning-a-line-that-plays-the-grid). Without one, the page
fires in a single burst. Picking `euclid`, `polyrhythm`, `breaks`, `clave`,
`groove`, `contour` or `cadence` switches scanning on for you. For `weave`,
`fills`, `canon`, `chords`, `motif`, `ostinato` and `phrase`, set
`Link > Lx > Scanning > Scan Mode` to `scanning` yourself.

**Browse variations.** Each number in **Pattern** is a different variation, and
the same number always brings the same one back.

**Argue with it.** Press a lit tile to take a hit out, a dark one to add a hit.
Your edit moves along with the pattern and returns wherever it repeats. Changing
Pattern, Density or Variation keeps your edits, and so does **Restart Layer**;
changing Cycle clears them.

## Sequencer: accents and pages

**Accents.** Set `Build > Lx > Levels` to `low/med/high`. Now every
press moves a tile one step on: Med, High, Low, then off. So a quick double press
gives you an accent, and a third press a ghost note:

| Level | Color |
|---|---|
| Med | Yellow |
| High | Magenta |
| Low | Green |

The **Low**, **Med** and **High** settings say how hard each level hits, for all
its tiles at once. Put High on an Aux encoder and you push every accent with one
knob. Low at 0 makes the ghost notes vanish.

With Levels at `on/off`, one **Intensity** setting covers the whole pattern.
Your levels are still there when you switch back.

**Longer patterns.** The canvas can hold up to 4x4 pages of the grid. Set its
size with **Pages X** and **Pages Y**, and pick the page you see and hear with
**Page X** and **Page Y**. **Advance** turns the pages for you, every so many
steps: with a Step Rate of 1/8, Advance 8 turns once a bar, however fast a scan
line reads the page. Your pages
then play as one long sequence that stays in time, like a loop does. Restart Layer
leaves it where it is; its namesake on the [Launch page](play.md#launch) sends it
back to the first page. Turn to another page by hand, and Advance turns on from there. The next sync,
restart or new speed goes back to the page that's due.
With Advance `Off`, each page is a pattern of its own, and only you turn it.

Advance doesn't have to match the scan line, and it's more fun when it doesn't. Take
two pages, a Step Rate of 1/8, and a scan line that also moves in 1/8 steps. Now set
Advance to 7: the page turns one column earlier in every bar, so the line plays the
start of one page and the end of the other, in a new mix each time. After 7 bars it
all comes round again.

A page you pick while the music plays waits for the bar, unless you set Launch At on the
[Launch page](play.md#launch) to `beat` or `step`. Until it comes in, you can still pick another one, or go back to the
page that's playing. While you're paused or stopped, a page you pick is there at
once, ready to draw on.

**Prepare the next page.** Say page 1 is playing and you want to build the drop on
page 2 without anybody hearing you work:

1. Switch **Prepare** to `On`. Nothing changes yet.
2. Set **Page X** to 2. Now you see page 2, while page 1 plays on.
3. Draw. Your presses are silent here, and the scan line is gone, because it's busy
   on the other page.
4. Switch Prepare `Off`. Page 2 takes over on the next bar.

With Advance on, the pages keep turning while you work, and switching Prepare off
takes you back to the one that's playing. Prepare works nicely on an Aux knob. It's
never saved, but everything you drew is.

**Clear Grid** empties the page you see. With more than one page there's also
**Clear All Pages**. It asks first, because it really means all of them, also
pages you hid by making the canvas smaller.

## Looper recording

The Looper catches what you play on the grid, or on a [MIDI
keyboard](midi.md#recording-a-keyboard-into-a-looper), and plays it back.

- **Punch In/Out** starts and stops recording. A new Looper is already
  recording, so the first click stops it. The toast tells you: `Looper: Overdub`
  means recording, `Looper: Play` means it only plays the loop. You keep hearing
  the loop, and what you play while recording is added to it.
- **Length** sets how many steps the loop has. Making it shorter only hides the
  rest; make it longer again and your notes are back.
- **Clear Loop** empties it.

The loop keeps time like a scan line. Give it a new Step Rate, and it goes on from
where it would be if it had always run at that speed. For a long loop, that can be
somewhere in the middle. **Restart Layer** leaves it playing where it is. To start it
from the top on the next bar, press Restart Layer on the [Launch
page](play.md#launch) instead. While you have the loop paused there, you can play along,
but nothing is recorded.

Each press snaps to the nearest step, so a slightly late tap still sits on the
beat. You can also record while stopped: a press goes to the step the loop
is on, and *Fn* + turning *Main* right moves it along.

Keyboard notes come back as soft or as hard as you played them. The grid can't
feel your fingers, so its presses all come back equally loud.

## What makes a world play louder

Where a world has something like speed, size or impact, you hear it: a fast ball
hits harder than a slow one. The [catalog](#full-behavior-catalog) says which
worlds do this and what counts. The `sequencer` plays the levels you set, the
`looper` what you recorded, and all the others play every tile alike, at 96 out
of 127.

Too lively, or not lively enough? Argue about it under `Link > Lx > Intensity`,
with **Amount** and **Offset**; see
[Intensity](link.md#intensity-how-hard-a-tile-plays).

## Seeds: surprises you can keep

Worlds with some chance in them roll fresh dice every time. If a layer just did
something you love, you can ask for the same dice again:

1. Switch on `Build > Lx > Seeded`.
2. If trigger probability or a random Arp is part of the magic, switch on
   `Link > Lx > Seeded` too.

The dice now start over from the same place whenever you press Play after a
stop, or load the patch. A world that has already grown keeps growing from where
it is, so for a true repeat, choose **Restart Layer** or load the patch again.
Want only Link's dice again? On a scanning layer, **Restart Scan** starts them over
and leaves the world alone.

The [listening](#listening) worlds have no dice to keep. They play what they hear, and
that is a little different every time.

All seeded layers share one number, `Build > Seed`, from 1 to 9999. Turn it to
reroll them all at once. Your live playing still nudges things, which is rather
the point.
