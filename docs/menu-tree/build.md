# Build Menu Tree

Part of the authoritative menu/control spec; see [`../menu-tree-spec.md`](../menu-tree-spec.md) for
the index and notation. Build is where each layer gets its world: which behavior runs, how often it
steps, and the knobs that behavior exposes.

## Tree

```
Build
├── L1: <label> (group)                          ← one group per layer; entering it makes that layer active
│   ├── Beh.: <label> (picker)                   ← browser-style selector, not an editable enum
│   │   ├── [Human]
│   │   │   ├── ..
│   │   │   ├── none
│   │   │   ├── keys
│   │   │   ├── looper
│   │   │   ├── sequencer
│   │   │   └── weave
│   │   ├── [Rhythm]
│   │   │   ├── ..
│   │   │   ├── breaks
│   │   │   ├── clave
│   │   │   ├── euclid
│   │   │   ├── fills
│   │   │   ├── groove
│   │   │   └── polyrhythm
│   │   ├── [Musical]
│   │   │   ├── ..
│   │   │   ├── cadence
│   │   │   ├── canon
│   │   │   ├── chords
│   │   │   ├── contour
│   │   │   ├── motif
│   │   │   ├── ostinato
│   │   │   └── phrase
│   │   ├── [Cellular]
│   │   │   ├── ..
│   │   │   ├── ant
│   │   │   ├── brain
│   │   │   ├── cyclic
│   │   │   ├── forest fire
│   │   │   ├── life
│   │   │   ├── predator prey
│   │   │   └── twinkle
│   │   ├── [Fields]
│   │   │   ├── ..
│   │   │   ├── ink
│   │   │   ├── ising
│   │   │   ├── kuramoto
│   │   │   ├── lightning
│   │   │   ├── raindrops
│   │   │   ├── reaction diffusion
│   │   │   ├── rivers
│   │   │   └── wave
│   │   ├── [Geometry]
│   │   │   ├── ..
│   │   │   ├── fractal explorer
│   │   │   ├── maze growth
│   │   │   └── shapes
│   │   ├── [Growth]
│   │   │   ├── ..
│   │   │   ├── coral
│   │   │   ├── cracks
│   │   │   ├── crystal growth
│   │   │   ├── dla
│   │   │   ├── physarum
│   │   │   └── vines
│   │   ├── [Motion]
│   │   │   ├── ..
│   │   │   ├── boids
│   │   │   ├── bounce
│   │   │   ├── bubbles
│   │   │   ├── gravity
│   │   │   ├── lava lamp
│   │   │   ├── orbit
│   │   │   └── sand ripples
│   │   ├── [Games]
│   │   │   ├── ..
│   │   │   ├── blockout
│   │   │   └── pong
│   │   └── [Listening]
│   │       ├── ..
│   │       ├── spectrum
│   │       ├── volumes
│   │       └── waveform
│   ├── Step Rate: [1/32T | 1/32 | 1/16T | 1/16 | 1/8T | 1/8 | 1/4T | 1/4 | 1/2T | 1/2 | 1/1T | 1/1]  ← how often the behavior steps, scanned or not (Link Scan Unit only moves the line); hidden for none
│   ├── Listen To: [off | master | I1 .. I8 | B1 .. B4], for volumes [off | insts | buses]  ← whose sound the layer hears; only for a listening behavior
│   ├── ... behavior config menu rows from configMenu() ← hidden for none
│   ├── Seeded: [on | off]                       ← default off; hidden for none, keys, looper, sequencer and the listening behaviors, which draw no random numbers
│   ├── Auto Label: [on | off]                   ← on: label follows the behavior ID; off: manual text
│   ├── Name: (text, max 32)                     ← editing sets Auto Label off
│   ├── Restart Layer (action)                   ← starts the world over with the settings the menu shows and keeps what the player made; Shift + Back does the same; hidden for none
│   └── Load Defaults (action)                   ← confirm, then the changed settings back to their defaults; the world stays unless one needs a fresh world (the confirmation says so; a Sequencer's or Looper's pattern stays even then, and so do a pattern behavior's pressed edits unless Cycle changes); hidden for none and for a behavior without settings of its own
├── L2: <label> (group)
├── ...                                          ← layerCount groups in total
└── Seed: [1..9999] step 1                       ← default 1; shared by every Seeded Build and Link layer
```

- The selector lists `none` first, then each category's behaviors alphabetically. Selector items
  show catalog labels. The persisted ID replaces spaces with underscores
  (`forest fire` is `forest_fire`, `predator prey` is `predator_prey`, and so on); every other label
  equals its ID. Category keys for help are `behavior.category.*`.
- Selecting a behavior writes its ID to the layer's persisted `behaviorId`, switches that layer
  through the native runtime, and returns focus to the layer's `Beh.` menu row. The selector opens on
  the active behavior's category, and the category on the behavior. Only the affected Build
  layer menu rows refresh; the full menu tree is not rebuilt.
- Each behavior says itself whether its layer starts with a scan line and whether Note Preview may
  play its presses, and a pick (menu or binding) sets Link from that:
  grid sequencers (sequencer, euclid, polyrhythm, breaks, clave, groove, contour, cadence) set the
  layer to scan columns with Note Preview on; keys, looper and none, and the games pong and
  blockout, play directly with Note Preview off; every other behavior plays directly with Note
  Preview on. Build itself knows nothing of Link; the values stay editable, and a patch load keeps
  the saved ones. See [Link > Events and scanning](link.md#events-and-scanning).
- `Listen To` (`layers.N.build.listenTo`: `off`, `master`, `I1`..`I8`, `B1`..`B4`, `instruments`,
  `buses`) belongs to the layer and is saved with the patch. `spectrum` and `waveform` take one sound:
  the master mix as you hear it, or an instrument or FX bus as its Shape `Signal` view shows it, before
  its volume. `volumes` takes every instrument or every bus, after its volume and mute. `off` hears
  silence, which leaves these three dark, and takes no work. Picking a behavior sets Listen To to that
  behavior's start, as it sets Link: `master` for `spectrum` and `waveform`, `insts` for `volumes`,
  `off` for every other. A patch load keeps the saved one; a saved choice the behavior does not offer
  reads as `off`. A change takes effect at once; the layer starts from silence and shows the new sound
  at one of its next steps.
- Each layer remembers the settings of every behavior it played (keys
  `layers.N.build.<behavior>.<setting>`): picking one again brings its settings back, a first pick
  starts from the behavior's defaults, and bindings to the behavior the layer left wait for it
  (see [Typed slots](../menu-and-controls-spec.md#typed-slots)). Nothing moves a binding to a
  similar menu row of the new behavior.
- With Auto Label on, the layer label follows the behavior ID (for example `life`, `brain`). Layer
  selectors (Fn + left column, Link layer groups) show the computed label, for example `L1: life`.
- `Restart Layer` (`behavior.restart`) and Shift + Back run the same action without asking and toast
  `L1 restarted`: a fresh world with the settings the menu shows. On a layer that scans, the scan line plays on
  over it: its notes sound on until it reads their end. On one that does not, the notes its steps started end, while pressed
  tiles and Notes In keys, and the Arp on them, play on until they go up, as at `Pause Layer`. A key
  held on a Keys layer at Quantize `step` ends with the notes its steps started and sounds again from the
  next step. Its scan line and
  what it counts, such as a loop or an `Interval`, keep their place in time, so a loop or a pattern plays on
  where it is, and what is paused stays paused. While stopped, everything starts over.
  A Sequencer keeps its steps on every page, and with `Advance` on goes on with the page due; a Looper keeps its
  recording, in which a pad or Notes In key still down ends at the restart while it sounds on (one that sounded just ahead of the next step goes to the step the loop goes on with), and a pattern behavior its pressed edits.
  `Restart Layer` on Play's [Launch](play.md#launch) page starts the world over the same way, but at `Launch At`, with
  the line and the count of steps from the first step too, and wakes what is paused.
- `Clear Grid` (`clearGrid`) is one shared action a behavior opts into by listing it: the grid empties, the
  settings stay, and the notes of the tiles that were lit end at the next step. What the world adds by itself
  (Interval, Birth Chance, Rain) starts filling it again. A Sequencer empties only the page seen. Looper
  has `Clear Loop`, Gravity `Clear Bottom` and Cracks `New Pane` instead. A world that refills an empty grid
  at its next step, holds a fixed number of creatures, gives every tile a state, or is a game or a pattern,
  or draws what it hears, has none.
- A setting that does nothing with what the ones beside it hold hides and keeps its value, its place
  in the binding pickers and every binding to it: `Step` while nothing spawns on its own (its
  `Interval` at 0; for Life also while `Interval` runs with `Count` 0 and `Glider Interval` is 0),
  and the Sequencer's page menu rows on a single page.
- `Step Rate` alone sets how often the world steps, and with it a loop, a `Cycle`, an `Interval` and
  `Advance`, also under a scan line, which moves at Link [`Scan Unit`](link.md#events-and-scanning). Changed while playing, it is heard from
  the next step, [in time](link.md#events-and-scanning). A Sequencer
  page picked by hand comes in at Play's [`Launch At`](play.md#launch).
- `Step` counts the layer's steps from 0 within each `Interval`, and step 0 is the downbeat at Play:
  Interval 8 with Step 0 spawns on steps 0, 8 and 16, at Step Rate 1/8 on every bar; Step 2 spawns
  a beat later. A new Step Rate, `Restart Layer` and picking the behavior keep the count
  [in time](link.md#events-and-scanning); a restart on Play's [Launch](play.md#launch) page starts it over.
- For behavior `none` the layer group shows only Beh., Auto Label, and Name. Step Rate,
  config menu rows, Seeded, Restart Layer and Load Defaults are hidden; stored values are kept.
- `Seed` sits after the layer groups so the Build cursor still lands on the active layer. It is
  persisted per patch as `runtimeConfig.randomSeed`. It is a mapping target (Aux turn, Faders,
  MIDI CC In, XY, layer X/Y; not an LFO): a mapped change moves every Seeded layer onto the new
  seed's streams from its next random draw, as a menu edit does, without resetting a layer. A behavior's own `Pattern` menu row
  (`layers.N.build.<behavior>.pattern`) is a different thing: it picks that behavior's
  variation. What Seeded changes and when streams restart is
  defined in [Seeded Randomness](../menu-and-controls-spec.md#seeded-randomness).
- Behavior targets for modulation, Aux, and XY pickers are described under
  [Parameter target pickers](../menu-and-controls-spec.md#parameter-target-pickers).
- Removed IDs: `arp` is not a Build behavior (arpeggiation is `Link > Lx > Arp`), `glider` is gone
  (its injection controls are part of `life`), and there are no `forest`, `crystal`, or `crystals`
  aliases. No other behavior has aliases.

## Layer runtime behavior

- All layers run in parallel while transport runs. Switching the active layer never clears or resets
  any layer, and the newly selected layer's current state shows immediately.
- Preset/default save payloads always include each layer's grid state. `looper` stores its recorded
  sequence in `savedState` as step-bucketed press/release events, a press with its `intensity` where
  that is not 96; live-held tiles and currently sounding
  playback tiles are not saved, and a loaded loop restarts from step 1.
- Patch-persistent, and round-tripped through preset/default/autosave payloads: Step Rate, behavior
  selection and config, Link mapping, trigger probabilities, instruments, mixer, the selected Play
  page, Play FX assignments, X/Y bindings, and all aux bindings, including ones that turn a System
  setting. Device/System settings stay local when a preset loads.
- Transient, never restored from those payloads: active overlays, assignment modes, held modifiers,
  active momentary FX, live X/Y touch, help popups, and toasts.

## Behavior categories

| Category | Behaviors (menu order) | Description |
|---|---|---|
| Human | none, keys, looper, sequencer, weave | Direct performance, recording, silence, step-style behaviors, and hand-playable pattern nudges. |
| Rhythm | breaks, clave, euclid, fills, groove, polyrhythm | Rhythm-first pattern worlds for interlocking pulses, asymmetry, breaks, fills, and Euclidean-style rhythms. |
| Musical | cadence, canon, chords, contour, motif, ostinato, phrase | Pitch-shape pattern worlds for repeated figures, delayed echoes, chord blocks, contours, cadences, and longer phrases. |
| Cellular | ant, brain, cyclic, forest_fire, life, predator_prey, twinkle | Cell-state simulations where neighboring cells or agents create evolving patterns. |
| Fields | ink, ising, kuramoto, lightning, raindrops, reaction_diffusion, rivers, wave | Field-style activity that spreads from localized events. |
| Geometry | fractal_explorer, maze_growth, shapes | Fractal exploration, maze carving, and explicit geometric pulse patterns. |
| Growth | coral, cracks, crystal_growth, dla, physarum, vines | Coral, crack, crystal, slime, vine, and diffusion-limited clusters that grow from seeded particles. |
| Motion | boids, bounce, bubbles, gravity, lava_lamp, orbit, sand_ripples | Moving objects, blobs, flocking/orbiting agents, bubbles, dunes, and falling sand. |
| Games | blockout, pong | Old arcade games played CPU against CPU: a ball, paddles that chase it, and a wall to break. |
| Listening | spectrum, volumes, waveform | The sound Octessera makes, drawn on the grid: pitch ranges, loudness, or the wave itself. |

## Behavior config menu rows

Menu rows come from each behavior's `configMenu()` in this order. `!` menu rows are actions; each fires the
behavior's own action key through the generic behavior-action path (see
[Inactive bindings](../menu-and-controls-spec.md#inactive-stale-bindings) for Aux press bindings).
The pattern behaviors (weave, Rhythm, Musical) redraw their tiles only when the page turns, every `cycle` ticks (with `cycle` 8 on an 8-column scan the turn falls on the lap wrap, so a lap's last column plays its own page), and each page continues the lanes where the previous one stopped (so the 5- to 15-step polyrhythm and euclid lanes play their full lengths across page turns): they are scan patterns. The first step, at Play, plays the page the grid already shows, so a layer that does not scan plays nothing there; its first notes come when the pattern first changes, for `chords` with Cycle 8 eight steps after Play. A settings change keeps the pattern's place in its cycle and redraws the step that played last, so the next step plays on from there; a restart on Play's [Launch](play.md#launch) page starts it from its first step, and a sync there puts it where it would be had it run since Play. A new rate and `Restart Layer` keep it [in time](link.md#events-and-scanning).

A grid press flips its tile and keeps the flip as an edit on top of what the pattern draws: pressing a drawn hit takes it out, pressing a dark tile adds one, and pressing the same tile again on the same page hands it back to the pattern. The edit sits at the pressed grid row's lane position, the step that column plays on the current page counted within the lane's repeat, so it moves and repeats with the pattern. Polyrhythm and euclid count their running lane steps (each grid row's own length, 5 to 15 steps in polyrhythm and 8 to 15 in euclid, so a short lane shows the edit in every column it repeats in), and canon its 32-step melody, its leader grid rows on the melody's own steps (Variation's delay ahead of the answer). The other patterns scroll, a page turn moving the edit one column left (chords two, keeping each chord's pair of columns together), and bring it back every 8 (motif), 14 (contour), 16 (cadence, chords), 24 (phrase), 32 (fills) or `max(cycle, 8)` (breaks, clave, groove, weave, ostinato) steps, so it shows on one tile per page. In motif and phrase the edit's grid row climbs with the melody, a grid row per page for three pages. Edits save with the patch in the behavior's state; Pattern, Density and Variation changes and `Restart Layer` keep them, while a Cycle change (which moves where the lanes repeat) and picking a behavior clear them. A press sounds at once only with the layer's Note Preview on; otherwise the scan plays it when it gets there.

| Behavior | Config Items | Type/Options |
|---|---|---|
| none | *(none)* | — |
| life | Interval: [0..20] | number, step 1 (default 1; 0 disables the automatic bursts, as Count 0 does) |
| life | Step: [0..63] | number, step 1 (default 0); shown while Glider Interval, or Interval and Count, are above 0 |
| life | Count: [0..20] | number, step 1 (default 0; 0 stops the automatic bursts, while Seed Random then adds 6 cells) |
| life | Glider Interval: [0..20] | number, step 1 (default 0; 0 disables automatic glider injection); each automatic glider flies in from a random corner |
| life | !Seed Random | action |
| life | !Add Glider | action; the glider flies in from a random corner, like the automatic ones |
| life | !Clear Grid | action |
| sequencer | Pages X: [1..4] | number, step 1 (default 1): pages side by side on the canvas |
| sequencer | Pages Y: [1..4] | number, step 1 (default 1): pages stacked up |
| sequencer | Page X: [1..4] | number, step 1 (default 1): the column of the page that plays and is seen, coming in at Play's `Launch At`, or with Prepare on of the page seen, at once; clamped to Pages X; shown while Pages X is above 1 |
| sequencer | Page Y: [1..4] | number, step 1 (default 1): the row of pages of the page that plays and is seen, coming in at Play's `Launch At`, or with Prepare on of the page seen, at once; clamped to Pages Y; shown while Pages Y is above 1 |
| sequencer | Prepare: [On, Off] | toggle (default Off, never saved): On, the grid shows and edits another page than the one that plays; shown while there is more than one page |
| sequencer | Advance: [Off, 1..64] | number, step 1 (default `Off`, saved as 0): turn to the next page every this many steps; shown while there is more than one page |
| sequencer | Levels: [on/off, low/med/high] | enum (default on/off): every lit tile plays `Intensity`, or each lit tile its own level |
| sequencer | Intensity: [0..127] | number, step 1 (default 96): what every lit tile plays; shown only in on/off |
| sequencer | Low: [0..127] | number, step 1 (default 64): the intensity of tiles at Low; shown only in low/med/high |
| sequencer | Med: [0..127] | number, step 1 (default 96): the intensity of tiles at Med; shown only in low/med/high |
| sequencer | High: [0..127] | number, step 1 (default 127): the intensity of tiles at High; shown only in low/med/high |
| sequencer | !Clear Grid | action; empties the page seen, the other pages stay |
| sequencer | !Clear All Pages | action; asks first (`Clear every page? Pages outside the current Pages X and Pages Y go too.`), also from a bound click, then empties every page and toasts `All pages cleared`; shown only while Pages X or Pages Y is above 1, and a bound click is `not active` otherwise |
| keys | Quantize: [immediate, step] | enum (default immediate); `step` plays a tap released before the step for one step, and a new tap on a still-lit tile plays it again on the next step; stopped or paused, `step` plays presses at once, and Stop drops a tap still waiting, while a resync or an accepted MIDI Start plays it on its first step; a key a step has struck stays lit while it is held, also over a pause or a restart, and one already let go until the next step the behavior plays, so through a pause too; where a pause or a restart ended a held key's note, it sounds again from the next step the behavior plays |
| looper | !Punch In/Out | action |
| looper | Length: [1..64] | number, step 1 (default 16) |
| looper | !Clear Loop | action |
| weave, Rhythm, Musical | Density: [10..80] | number, step 1 (default set per behavior); a lane count or width it sets between two whole numbers plays the higher one on that share of pages, so every step counts |
| weave, Rhythm, Musical | Variation: [0..100] | number, step 1 (default set per behavior); in polyrhythm and euclid each lane rolls five times against it, one extra hit per roll that lands; in clave it shifts any lane above the bottom one, in cadence it lifts the root of any bar; in groove (and fills' groove) a bar is `max(cycle, 8)` columns and each bar rolls every hit but the downbeat kick with a chance of Variation / 2, a rolled hit dropping out, coming a sixteenth early, or landing late (a kick an eighth, a snare or hat a sixteenth), each move rounded to whole columns, at least one, and kept inside the bar (a late move that would leave it comes early instead), so 0 plays the plain bar: kicks on every beat, snares on 2 and 4, eighth hats |
| weave, Rhythm, Musical | Cycle: [4..32] | number, step 1 (default set per behavior) |
| weave, Rhythm, Musical | Pattern: [1..9999] | number, step 1 (default set per behavior); another number starts the world over and keeps its step and the pressed edits |
| brain | Fire Threshold: [1..4] | number, step 1 (default 2) |
| brain | Interval: [0..30] | number, step 1 (default 2; 0 disables scheduled seeding) |
| brain | Step: [0..63] | number, step 1 (default 0); shown while Interval is above 0 |
| brain | Count: [0..20] | number, step 1 (default 2); a scheduled seed and Seed Random light Count plus Fire Threshold minus 1 cells at a random spot: Fire Threshold of them around one resting cell, so it fires on the next step at any Fire Threshold, the rest on the nearest tiles that do not touch it; Seed Random at Count 0 seeds as Count 1 |
| brain | !Seed Random | action |
| brain | !Clear Grid | action |
| cyclic | States: [3..8] | number, step 1 (default 4) |
| cyclic | Threshold: [1..8] | number, step 1 (default 2); every neighbor counts once; at Range 2 each step asks for 4 times as many neighbors, so Threshold 7 and up moves cells only by chance there (6 needs all 24 neighbors), rarer as it rises |
| cyclic | Range: [1..2] | number, step 1 (default 1) |
| cyclic | !Seed Random | action |
| forest_fire | Tree Density: [0..100] | number, step 1 (default 34) |
| forest_fire | Grow Chance: [0..100] | number, step 1 (default 5) |
| forest_fire | Spread Chance: [0..100] | number, step 1 (default 60); 0 never spreads; 1 to 100 give a 29 to 100 % chance a tree beside a fire catches (60 is 70 %) |
| forest_fire | Reseed Thresh.: [0..100] | number, step 1 (default 10); 0 never replants; 1 to 100 replant up to the Tree Density target once the forest falls below 40 to 100 % of it, the floor's fraction of a tree rolled each tick |
| forest_fire | Lightning: [0..20] | number, step 1 (default 1; per-thousand chance) |
| forest_fire | !Ignite Random | action |
| predator_prey | Grass Grow: [0..100] | number, step 1 (default 45); 100 regrows a third of the empty tiles each tick |
| predator_prey | Herbiv. Repro: [0..100] | number, step 1 (default 15) |
| predator_prey | Predator Repro: [0..100] | number, step 1 (default 8) |
| predator_prey | Starve Ticks: [1..32] | number, step 1 (default 8) |
| predator_prey | *(tile intensity)* | how well fed the animal is, as a share of Starve Ticks: a full one about 100, grass and a kill's burst 96 |
| twinkle | Density: [1..5] | number, step 1 (default 3; hard star cap) |
| twinkle | Birth Chance: [0..100] | number, step 1 (default 70) |
| twinkle | Fade Chance: [0..100] | number, step 1 (default 26); 0 never fades; 1 to 100 give a 13.1 to 100 % chance an old star fades each tick |
| twinkle | Star Life: [1..32] | number, step 1 (default 8; minimum fade age) |
| twinkle | Cluster Bias: [0..100] | number, step 1 (default 40; clipped neighborhood preference) |
| twinkle | Pattern: [0..65535] | number, step 1 (default 1) |
| twinkle | !Reseed Stars | action; lays the stars out again from `Pattern`; the new ones play on the next step |
| twinkle | !Clear Grid | action; clears the constellation |
| ant | Max Ants: [1..100] | number, step 1 (default 50) |
| ant | Interval: [0..20] | number, step 1 (default 16; 0 disables scheduled ants) |
| ant | Step: [0..63] | number, step 1 (default 5); shown while Interval is above 0 |
| ant | !Add Ant | action |
| ant | !Clear Grid | action; the ants go too |
| bounce | Interval: [0..30] | number, step 1 (default 16; 0 disables automatic balls) |
| bounce | Step: [0..63] | number, step 1 (default 7); shown while Interval is above 0 |
| bounce | Max Balls: [1..100] | number, step 1 (default 60) |
| bounce | !Add Ball | action |
| bounce | !Clear Grid | action; the balls go |
| bounce | *(tile intensity)* | the speed of the fastest ball on the tile |
| bubbles | Interval: [0..30] | number, step 1 (default 3; 0 disables automatic bubbles) |
| bubbles | Step: [0..63] | number, step 1 (default 0); shown while Interval is above 0 |
| bubbles | Count: [1..8] | number, step 1 (default 2) |
| bubbles | Min Radius: [1..4] | number, step 1 (default 1) |
| bubbles | Max Radius: [1..4] | number, step 1 (default 3); set below Min Radius, the two swap roles, so bubbles span the radii between them and both menu rows keep what you set |
| bubbles | Drift: [0..8] | number, step 1 (default 0); eighth-tile units |
| bubbles | Current: [-8..8] | number, step 1 (default 0); eighth-tile units |
| bubbles | Buoyancy: [1..8] | number, step 1 (default 3); eighth-tile units |
| bubbles | Max Bubbles: [1..64] | number, step 1 (default 24) |
| bubbles | !Add Bubble | action |
| bubbles | !Clear Grid | action |
| bubbles | *(tile intensity)* | the radius of the largest bubble on the tile |
| gravity | Spawn Rate: [0..100] | number, step 1 (default 20) |
| gravity | Slide Chance: [0..100] | number, step 1 (default 60) |
| gravity | Settle Age: [1..32] | number, step 1 (default 8) |
| gravity | Gravity Dir: [down, left, up, right] | enum (default down) |
| gravity | !Drop Sand | action |
| gravity | !Clear Bottom | action |
| gravity | !Invert Gravity | action; flips gravity to the opposite direction (down and up, left and right) |
| boids | Flock Size: [1..24] | number, step 1 (default 12); a change while it runs adds boids beside the flock or drops the newest on the next step |
| boids | Separation: [0..100] | number, step 1 (default 45) |
| boids | Alignment: [0..100] | number, step 1 (default 35) |
| boids | Cohesion: [0..100] | number, step 1 (default 25) |
| boids | !Scatter Flock | action |
| boids | *(tile intensity)* | the speed of the fastest boid on the tile |
| orbit | Particle Count: [1..16] | number, step 1 (default 8); a change while it runs adds particles beside the others or drops the newest on the next step |
| orbit | Attraction: [0..100] | number, step 1 (default 45) |
| orbit | Orbit: [0..100] | number, step 1 (default 55) |
| orbit | Repel Mode: [off, always] | enum (default off) |
| orbit | !Nudge Attractor | action |
| orbit | *(tile intensity)* | the speed of the fastest particle on the tile; 96 where only the attractor is |
| lava_lamp | Blob Count: [1..8] | number, step 1 (default 4) |
| lava_lamp | Viscosity: [0..100] | number, step 1 (default 30) |
| lava_lamp | Heat: [0..100] | number, step 1 (default 45) |
| lava_lamp | Merge: [0..100] | number, step 1 (default 25) |
| lava_lamp | !Heat Lamp | action |
| lava_lamp | *(tile intensity)* | how much blob is on the tile: more toward a blob's middle and where blobs meet |
| sand_ripples | Wind Strength: [0..100] | number, step 1 (default 45) |
| sand_ripples | Deposition: [0..100] | number, step 1 (default 35) |
| sand_ripples | Erosion: [0..100] | number, step 1 (default 25); 0 stops the wind lifting sand, so the dunes stand still |
| sand_ripples | !Gust | action |
| sand_ripples | !Shift Wind | action |
| sand_ripples | !Plant | action |
| sand_ripples | *(tile intensity)* | how high the sand stands on the tile |
| shapes | Shape: [ring, filled, diamond, cross, x] | enum (default ring); `filled` relights its whole disk every tick it grows and starts no scheduled pulse while one is still growing, the others light only the tiles their edge newly reaches, and darken a tile that is still lit from an earlier step |
| shapes | Lifespan: [1..12] | number, step 1 (default 3) |
| shapes | Max Radius: [4..12] | number, step 1 (default 4) |
| shapes | Interval: [0..20] | number, step 1 (default 4; 0 disables scheduled pulses, so shapes start only from presses and Add Pulse); scheduled pulses start at random dark tiles |
| shapes | Step: [0..63] | number, step 1 (default 2); shown while Interval is above 0 |
| shapes | !Add Pulse | action |
| shapes | !Clear Grid | action |
| fractal_explorer | Zoom Rate: [0..100] | number, step 1 (default 8) |
| fractal_explorer | Drift: [0..100] | number, step 1 (default 20) |
| fractal_explorer | Iteration Limit: [8..64] | number, step 1 (default 24) |
| fractal_explorer | Fractal: [mandelbrot, julia] | enum (default mandelbrot) |
| fractal_explorer | !Jump Region | action |
| fractal_explorer | !Toggle Fractal Mode | action |
| maze_growth | Carve: [0..100] | number, step 1 (default 100) |
| maze_growth | Collapse Age: [1..64] | number, step 1 (default 32) |
| maze_growth | Walker Count: [1..8] | number, step 1 (default 2) |
| maze_growth | !Collapse Maze | action |
| ink | Diffusion: [0..100] | number, step 1 (default 30) |
| ink | Fade: [0..100] | number, step 1 (default 5) |
| ink | Drop Strength: [1..255] | number, step 1 (default 180) |
| ink | Interval: [0..64] | number, step 1 (default 16; 0 disables automatic drops) |
| ink | Step: [0..63] | number, step 1 (default 5); shown while Interval is above 0 |
| ink | !Drop Ink | action |
| ink | !Clear Grid | action |
| ink | *(tile intensity)* | how much pigment is on the tile |
| ising | Temperature: [0..100] | number, step 1 (default 24); 0 is absolute zero, where only Noise flips spins; 1 to 100 run from just over one to about 6.5 neighbors hot |
| ising | Field Strength: [0..100] | number, step 1 (default 5) |
| ising | Noise: [0..100] | number, step 1 (default 8) |
| ising | !Heat Pulse | action |
| ising | !Flip Field | action |
| ising | !Seed Random | action |
| reaction_diffusion | Feed: [0..100] | number, step 1 (default 50) |
| reaction_diffusion | Kill: [0..100] | number, step 1 (default 25) |
| reaction_diffusion | Diffusion: [0..100] | number, step 1 (default 75) |
| reaction_diffusion | Reaction: [0..100] | number, step 1 (default 50) |
| reaction_diffusion | Interval: [0..64] | number, step 1 (default 8; 0 disables scheduled seeding) |
| reaction_diffusion | Step: [0..63] | number, step 1 (default 2); shown while Interval is above 0 |
| reaction_diffusion | !Plant | action |
| reaction_diffusion | !Clear Grid | action |
| reaction_diffusion | *(tile intensity)* | how much of the visible chemical is on the tile |
| rivers | Rain: [0..100] | number, step 1 (default 20) |
| rivers | Flow: [0..100] | number, step 1 (default 50) |
| rivers | Erosion: [0..100] | number, step 1 (default 15) |
| rivers | Evaporation: [0..100] | number, step 1 (default 50); 100 dries 16% of each tile's water a tick |
| rivers | !Rain Burst | action |
| rivers | !Clear Grid | action; the water and what it carries go, the carved terrain stays |
| rivers | *(tile intensity)* | how much water is on the tile |
| kuramoto | Coupling: [0..100] | number, step 1 (default 10) |
| kuramoto | Frequency Spread: [0..32] | number, step 1 (default 10) |
| kuramoto | Jitter: [0..100] | number, step 1 (default 20) |
| kuramoto | !Desync Pulse | action |
| lightning | Branch Chance: [0..100] | number, step 1 (default 25) |
| lightning | Jitter Chance: [0..100] | number, step 1 (default 20) |
| lightning | Decay Ticks: [1..16] | number, step 1 (default 4) |
| lightning | Leader Limit: [1..8] | number, step 1 (default 3) |
| lightning | Target Edge: [north, east, south, west] | enum (default south) |
| lightning | !Strike Now | action |
| lightning | *(tile intensity)* | 72 for a leader and its trail, 120 for the bolt that connects |
| wave | Damping: [0..100] | number, step 1 (default 4) |
| wave | Tension: [0..100] | number, step 1 (default 25) |
| wave | Impulse Strength: [1..127] | number, step 1 (default 80) |
| wave | Interval: [0..64] | number, step 1 (default 4; 0 disables scheduled impulses) |
| wave | Step: [0..63] | number, step 1 (default 3); shown while Interval is above 0 |
| wave | !Drop Impulse | action |
| wave | !Clear Grid | action |
| wave | *(tile intensity)* | how far the membrane swings there, up or down |
| raindrops | Interval: [0..20] | number, step 1 (default 3; 0 disables automatic drops) |
| raindrops | Step: [0..63] | number, step 1 (default 0); shown while Interval is above 0 |
| raindrops | Splash Radius: [0..12] | number, step 1 (default 6) |
| raindrops | !Drop Now | action |
| raindrops | !Clear Grid | action; drops still falling go too |
| raindrops | *(tile intensity)* | loudest next to where a ripple started and softer as it widens; falling drops and presses 96. A patch does not save it: ripples in a loaded patch are at 96 until the next step |
| coral | Growth: [0..100] | number, step 1 (default 35) |
| coral | Competition: [0..100] | number, step 1 (default 20) |
| coral | Breakaway Age: [1..64] | number, step 1 (default 30) |
| coral | !Plant | action |
| coral | !Break Coral | action |
| cracks | Stress: [0..100] | number, step 1 (default 20); with Propagation 0 as well, 0 leaves the pane still |
| cracks | Branch: [0..100] | number, step 1 (default 18) |
| cracks | Propagation: [0..100] | number, step 1 (default 100); 0 keeps crack tips in place |
| cracks | Shatter Threshold: [1..64] | number, step 1 (default 24); a crack joining opposite edges shatters the pane once it has three quarters of this many crack tiles |
| cracks | !Impact | action |
| cracks | !New Pane | action; clears every crack and the stress, and a new crack starts somewhere on the next step (Build `Restart Layer` strikes a fresh pane in the middle) |
| cracks | *(tile intensity)* | the stress the tile broke under; haze and the first crack of a fresh world 96. A patch does not save it: cracks in a loaded patch are at 96, on a Hold or a scan, until the pane clears |
| crystal_growth | Growth Chance: [0..100] | number, step 1 (default 45) |
| crystal_growth | Interval: [0..64] | number, step 1 (default 16; 0 disables scheduled seeding) |
| crystal_growth | Step: [0..63] | number, step 1 (default 0); shown while Interval is above 0 |
| crystal_growth | Cell Life: [Off, 1..256] | number, step 1 (default 128); `Off` (0) disables aging/removal |
| crystal_growth | Symmetry: [cross, diagonal, snowflake] | enum (default cross) |
| crystal_growth | !Plant | action |
| dla | Interval: [0..20] | number, step 1 (default 2; 0 disables automatic walkers) |
| dla | Step: [0..63] | number, step 1 (default 0); shown while Interval is above 0 |
| dla | Cell Life: [Off, 1..256] | number, step 1 (default 96); a cell breaks off with a 1-in-this chance each step; `Off` (0) disables it, and the cluster starts over once it reaches the rim |
| dla | !Plant | action |
| physarum | Agent Count: [1..32] | number, step 1 (default 20); a change while it runs adds agents beside the others or drops the newest on the next step |
| physarum | Sense Distance: [1..3] | number, step 1 (default 1) |
| physarum | Turn Bias: [0..100] | number, step 1 (default 55) |
| physarum | Deposit Amount: [1..64] | number, step 1 (default 18) |
| physarum | Evaporation: [0..100] | number, step 1 (default 18); 0 never fades a trail, so the slime fills the grid |
| physarum | !Relocate Food | action |
| physarum | !Regather Slime | action; wipes the trails and gathers the slime into one cluster, the food staying where it is, pressed food included (Build `Restart Layer` also lays the food out again from its pattern) |
| vines | Growth: [0..100] | number, step 1 (default 55); 0 stops the tips growing, so the vines stand still |
| vines | Branch: [0..100] | number, step 1 (default 18) |
| vines | Prune Age: [1..64] | number, step 1 (default 24) |
| vines | Light Bias: [0..100] | number, step 1 (default 50) |
| vines | !Plant | action |
| vines | !Prune Vines | action |
| pong | CPU Skill: [0..100] | number, step 1 (default 80; the percent chance a paddle means to reach the ball) |
| pong | Paddle Size: [2..4] | number, step 1 (default 3); a change while it plays resizes the paddles on the next step |
| pong | Color: [classic, lawn, sandcourt] | enum (default classic) |
| pong | !Serve | action |
| pong | *(tile intensity)* | 120 for the paddle tile the ball strikes, for that step; everything else 96, that tile too in a patch loaded at that step |
| blockout | CPU Skill: [0..100] | number, step 1 (default 80) |
| blockout | Start Rows: [1..3] | number, step 1 (default 3) |
| blockout | Row Spawn: [stable, new] | enum (default new) |
| blockout | !Serve | action |
| blockout | !New Wall | action |
| blockout | *(tile intensity)* | 120 for the paddle tile the ball strikes and a broken block, for that step; everything else 96. In a patch loaded at that step the paddle tile is at 96 and the broken block is gone |
| spectrum | *(tile intensity)* | how loud its pitch range is, the same for the whole bar |
| volumes | *(tile intensity)* | how loud its instrument or bus is, the same for the whole bar |
| waveform | *(tile intensity)* | how far the wave swings away from the middle |

## Tile intensities

A behavior whose world holds a real strength gives its tiles their own intensity from it, about 45
to 127 and never 0 on a lit tile; the layer's [Intensity](link.md#intensity) turns it into
velocity. A *(tile intensity)* line in the table above, which is no menu row, says what sets it.
On a direct layer with the default events a tile sounds as its strength crosses the point that
starts a note, so `lava_lamp`, `rivers`, `wave`, `ink` and `reaction_diffusion` are heard from about
78 to 86 up and `sand_ripples` from about 118; a scanning layer, or Hold repeats, plays the softer
tiles too. `sequencer` and `looper` play as set and as recorded. Every other behavior plays all its tiles
at 96.

## Behavior notes

Event semantics that the menu rows above do not show. All coordinates are lower-left world space
(`y=0` is the bottom grid row); "exact tile" means the pressed world-space tile.

| Behavior | Notes |
|---|---|
| `life` | Conway's rules on a clipped, non-wrapping grid. |
| `brain` | Neighbors wrap around the edges: a cell on the left edge counts the right edge's cells beside it, and the top counts the bottom. The other cellular worlds clip. |
| `ant` | Ants wrap around the edges: one walking off the left edge comes back on the right, and off the top comes back at the bottom. |
| `sequencer` | A canvas of `Pages X` x `Pages Y` 8x8 pages; the grid is a viewport onto one page (`Page X`, `Page Y`) and shows, edits, and plays only that page, but with `Prepare` on. A page picked while playing, from the menu or any binding, takes over at [`Launch At`](play.md#launch), for `step` at the next step of the Step Rate; the menu rows show it at once, the grid when it plays, and picking the page that plays takes it back. Stopped or paused, it takes over at once; one picked before the pause waits on until Play goes on, or until another pick. The scan line goes on where it is, and a pick wins over an `Advance` turn, a new rate or a restart that comes in with it. With `Prepare` on, the grid keeps to a page of its own, at first the one that plays: `Page X` and `Page Y` turn only the page seen, at once, while `Advance`, a sync or a restart turns only the page that plays. Presses on a page that does not play are silent edits, also with Note Preview on, `Clear Grid` acts on the page seen, and the scan line shows only while the page seen plays. Switched off with `Advance` `Off`, the page seen takes over as a picked page does; with `Advance` on, the grid goes back to the page that plays. A page picked before `Prepare` went on still comes in, unless `Prepare` goes off first with `Advance` `Off`, as the page seen then counts. A smaller canvas moves a waiting page to the nearest one left, and drops it where that one plays. `Prepare` is never saved: a patch keeps every page's tiles and the page that plays, and a patch load, a behavior pick and a canvas of one page switch it off, while a `Restart Layer` keeps it. HDMI and Ghost Tiles show the page that plays. Pages never drawn on stay empty. `Advance` turns to the next page in reading order (along the row of pages, then up a row, wrapping) every `Advance` steps of the layer's Step Rate, counted from the behavior's start (Play, or a [restart](play.md#launch) on the Launch page), also when `Advance` is switched on mid-play: steps 1 to N play one page and step N + 1 turns. The `Page X`/`Page Y` menu rows follow the turns, so with `Prepare` off they show the page playing, or the one that waits to, and a settings edit keeps it. Link `Scan Unit` has no say in it: at Step Rate 1/8, Advance 8 turns on every bar and Advance 2 on every beat, however fast a scan line reads the page. For one page per pass of an 8-column scan, set both to the same value with Advance 8. Stop or reset restarts the count and, while `Advance` is on, turns back to page 1, 1. A new rate, `Restart Layer` and a behavior pick keep the count and, with `Advance` on, the page (also after one picked by hand) [in time](link.md#events-and-scanning). Changing these menu rows keeps the drawn pages and the count, also while the layer is paused; without a scan line, the next step plays only what differs between the old page and the new one; a scan line reads on, now from the new page. Saves from before pages load as page 1, 1. Each lit tile names a level, `Low`, `Med` or `High`, never a number, so the `Low`/`Med`/`High` menu rows move every tile at that level live; they and `Intensity` are mapping targets (Aux turn, Faders, XY, layer X/Y, MIDI CC In; not an LFO, which moves no layer setting). In `Levels` `low/med/high` each lit tile plays its level's intensity and shows in its level's color (green Low, yellow Med, magenta High, as in Sampler Assign and the probability map); in `on/off` every lit tile is plain yellow, plays `Intensity` and keeps its own level for switching back. The menu shows only the menu rows of the mode: `Intensity` in `on/off`, `Low`, `Med` and `High` in `low/med/high`. A change of `Levels`, from the menu or a mapping, swaps them at once, and a cursor whose menu row goes away ends its edit and stands on the next menu row; a hidden one keeps its value, saves it, and stays in the mapping pickers, and a mapping on it stays bound and still sets it. Each press steps its tile at once: in `low/med/high` from off to Med, High, Low and off again, in `on/off` on at Med and off, whatever its level. The release changes no tile. With `Note Preview` on, a press sounds the level it steps to (a MIDI key's press its own velocity instead, while the pattern keeps the level), and one that switches the tile off sounds at Med (`Intensity` in `on/off`). A note already sounding rings on over a change of level; the next event that strikes the tile plays the new one. A level or `Intensity` at 0 makes its tiles silent (a note-off for a tile still sounding). Saves keep `tiles` as booleans with a parallel `levels` array (0 off, 1 Low, 2 Med, 3 High) on the page that plays and each stored page, left out while every lit tile is at Med; a save without one loads every lit tile at Med. |
| `looper` | `Punch In/Out` toggles between overdub and play, keeps the recorded loop and live playback, and toasts `Looper: Overdub` or `Looper: Play`. Punching out with grid or keyboard keys still down records their releases then, while the keys stay lit and sounding until they are let up; a key already down at punch-in records no release. There is no editable mode menu row. Grid presses and keyboard notes record on the same step: while playing, a press in the first half of a step lands on that step and plays from the next pass; one in the second half lands on the next step, which skips it once on this pass so it does not hit twice; Stop forgets that skip. Step 1 sounds at Play, as on every layer. A new rate, `Restart Layer` and a behavior pick keep the loop [in time](link.md#events-and-scanning); a press that sounded just ahead of the step where the loop jumps is recorded where it jumps to, with its release and without a second hit, as also at a restart or sync on the Launch page, a resync and an accepted MIDI Start. An earlier press stays where it sounded, also when its release came just ahead. Stopped or paused, a press lands on the step the loop waits on (single-step moves it). While the Looper is paused on Play's Launch page a press sounds and is not recorded. A key held while the loop jumps, as at a new rate or a `Sync Layer`, is recorded with the length it had until then and sounds until it is let up. A release that would share its press's step moves one step later. On replay a recorded press strikes its tile again even when the tile is still lit from the step before, so taps on consecutive steps, or a tap at Length 1, play every hit, and a press sounds for its whole step: a release after it on the same step, as a wrap or a hand-made loop can leave, ends it at the next step, even one that step skips once because it sounded live. A recorded tile that no step within Length leaves released, as when a shorter Length cuts its last release off, goes dark for a step each pass instead of staying lit. A recorded keyboard key lights its tile from its press to its release as a held pad does, through Clear Loop and a Length turn, without striking it again; Stop ends it. Keys sharing a tile record its release at the last key-up, and a pad or key going down on a replayed tile Clear Loop just darkened ends that tile's Link note at once, before the key's own note sounds. A pad or recorded keyboard key held past the wrap stays down as it is, the replay of its press striking nothing, and goes dark at its release; a pad let up on the step that replays its press goes dark on the next step. A Length turn keeps the loop's place, held pads and sounding loop notes; a key held through a shorter Length whose press it leaves outside records no release, while one pressed inside still records its release. Clear Loop keeps the loop's place. Every recorded press keeps how hard it was played, a keyboard key its velocity and a grid press 96, and the replay plays its tile at that intensity through the layer's Link [Intensity](link.md#intensity) as it is then (Hold repeats too, until the tile's next press, live or replayed); presses of one tile that land on one step replay as one, at the loudest. |
| `bubbles` | Current, Drift, and Buoyancy use eighth-tile units per tick. `Add Bubble` spawns one bottom-origin rising bubble immediately. |
| `forest_fire` | Trees and burning cells render as visible, but events follow trigger types: tree-to-fire and manual ignition activate, burned-out cells deactivate, visible non-burning trees are stable, unrelated empty cells emit nothing. A forest with fewer than 4 empty tiles and no fire catches fire on a random tree, so even `Lightning` 0 keeps burning and regrowing instead of standing full. |
| `crystal_growth` | `cross` grows through cardinal neighbors, `diagonal` through diagonal neighbors, `snowflake` through cardinal neighbors plus parity-selected diagonals (even `x + y` uses NW/SE, odd uses NE/SW). A grid press seeds or refreshes the exact cell without toggling it off or changing its phase; scheduled/action seeding draws its cells from the layer's random stream. A crystal grows into its neighbors only for its first 8 ticks: a grown tile starts one tick older than the youngest growing tile it grew from, so a crystal dissolves outward from its seed. A crystal does not grow into a tile beside a finished crystal, scheduled seeds prefer tiles with no lit side neighbor, else any tile that was dark, and crystals grow and seeds land only in tiles that were already empty when the tick began, so a dissolved crystal leaves its hole open until a seed lands near it, and growth always leaves one tile open. Old crystals age out after `Cell Life` ticks. A nearly full grid (fewer than 4 empty tiles) breaks off one crystal at 1-in-3 odds each tick, and a grid a seed or press filled completely breaks one off at once, so with the default `Cell Life` about half the crystals that disappear have aged out. |
| `lightning` | Target edges: north `y=max`, south `y=0`, east `x=max`, west `x=0`; automatic strikes start from the opposite edge. On the connection tick every visible lightning tile activates once, then stays stable during decay and deactivates when cleared. |
| `kuramoto` | The starting phases and each step's jitter come from the layer's Build random stream, so Seed replays them and two layers or two unseeded starts do not flash in unison. Tiles are visible only near the sync/wrap window. Phase wraps activate, stable sync-window tiles stay quiet, a tile deactivates once it leaves the window (or on the next step when its wrap already landed past it), and a grid press sets the exact tile just before wrap and activates it. `Desync Pulse` perturbs phases without immediate activations. |
| `raindrops` | Drops fall from the top grid row and splash into rings on the bottom grid row. A press on the bottom grid row lights the pressed tile for a step and drops a raindrop from the top of that column, lit on the top grid row at once, as `Drop Now` drops one; a press anywhere else lights that tile at once, and from the next step a ring ripples outward from it, up to `Splash Radius`. |
| `wave` | Oscillating displacement/velocity, not ripple rings or diffusion. A grid press, `Drop Impulse` (the center tile) or a scheduled impulse strikes one tile and activates only that tile. A tile shows from a small swing and activates when its swing grows large; it deactivates when it goes dark, so a smaller swing that still shows keeps its note. `Interval` and `Step` schedule small impulses on a random tile that shows no swing and showed none when the step began, picked by the layer's random stream, so every impulse plays and the default patch keeps moving without repeating; while no tile is dark that impulse is skipped. It remembers which tiles actually played (not saved, so a loaded world starts with none): a tile that lit without playing sends no Off when it goes dark, and one that rises again while its note still sounds holds it instead of playing a second On. |
| `gravity` | Falling granular sand only. Moving into a new tile activates the destination and deactivates the origin, settled grains are stable. The far edge stops pouring while three quarters of the grid holds sand, a pile over half the grid lets each settled floor grain fall out with the `Spawn Rate` chance a step, so sand pours in and out at the same rate, and a pile where nothing moves drains one settled grain a step, so the grid never fills. Spawn and slide rolls come from a well-mixed per-tile hash, so grains no longer fall in bars. |
| `boids` | Many quantized flocking agents. Tile entry activates; a vacated tile deactivates only when no boid remains; scatter changes velocity without an immediate activation. Scatter Flock and a fresh flock (Build `Restart Layer` gathers one) pick random headings from the layer's Seed. A press moves the nearest boid onto the pressed tile, so the flock keeps its Flock Size. |
| `lava_lamp` | Soft moving metaball-like blobs that merge and split. Not flocking, orbiting, or passive diffusion. `Heat` warms the bottom third, so blobs there rise; the top third cools them so they sink, and in between a blob keeps drifting its way. A press adds a blob on the pressed tile while fewer than `Blob Count` blobs float, else moves the nearest one there; merges and splits change how many blobs float but not `Blob Count`. It remembers which tiles actually played (not saved, so a loaded world starts with none): a tile that lit without playing sends no Off when it goes dark, and one that rises again while its note still sounds holds it instead of playing a second On. |
| `orbit` | Particles orbit one moving attractor. Particle entry activates; a tile deactivates once it goes dark, with no particle and no attractor left on it. A tile lit by the attractor alone is stable, so it plays only the accent a press forces on the attractor's tile, and that note ends once the tile goes dark. It remembers which tiles actually played (not saved, so a loaded world starts with none): a tile that lit without playing sends no Off when it goes dark, and one that rises again while its note still sounds holds it instead of playing a second On. |
| `sand_ripples` | Wind-driven grain transport and migrating crests, with no water flow or gravity avalanche. `Deposition` is the chance that blown sand raises the crest it lands on to the height of the tile it blew from, so high values leave standing ridges downwind. Sand blown past the downwind edge leaves the grid, and while fewer than 16 tiles show sand a fresh dune drops in, so the field neither fills nor empties. |
| `ink` | Diffuses toward the cardinal-neighbor average and fades. Direct drops force activate, passive threshold crossings activate/deactivate, low pigment stays quiet. `Interval` and `Step` schedule full-strength drops on a random tile that shows no ink and showed none when the step began, picked by the layer's random stream, so every drop plays; while no tile is dark that drop is skipped. It remembers which tiles actually played (not saved, so a loaded world starts with none): a tile that lit without playing sends no Off when it goes dark, and one that rises again while its note still sounds holds it instead of playing a second On. |
| `ising` | Binary magnetic domains with temperature, noise, and field bias. Each tick updates one checkerboard half of the grid with the Metropolis rule, so domains grow and break instead of strobing; Temperature 0 is absolute zero, 1 the coldest the field still stirs, 24 sits near the critical point, Field Strength 100 pulls like three quarters of a neighbor, and Noise 100 flips half the spins it visits. Flips to +1 activate, flips to -1 deactivate, unchanged +1 tiles are stable, -1 tiles are quiet. `Seed Random` scatters a fresh random mix. |
| `reaction_diffusion` | Two-chemical Gray-Scott pattern formation. Each knob spans the band where an 8x8 grid keeps its spots, in two straight halves that meet at 50: Feed 0, 50 and 100 are feed rates of 0.020, 0.060 and 0.090, Kill kill rates of 0.056, 0.068 and 0.092, Diffusion chemical A's rate of 0, 0.4 and 0.8 (B diffuses a third as fast), and Reaction scales the reaction term 0.7, 1.0 and 1.08 times. The defaults are the rates 0.060 and 0.062. B concentration drives visibility; upward threshold crossings activate, downward visibility crossings deactivate. A grid press splashes chemicals into the exact tile plus its cardinal neighbors. `Interval` and `Step` schedule a small splash on a random tile that shows no B and showed none when the step began, so the splash always plays; while fewer than 8 tiles stay dark through the step that splash is skipped. It remembers which tiles actually played (not saved, so a loaded world starts with none): a tile that lit without playing sends no Off when it goes dark, and one that rises again while its note still sounds holds it instead of playing a second On. |
| `rivers` | Water flow over height with erosion/deposition, cardinal non-wrapping downhill movement, and visible-water threshold triggers. The terrain is high along the top grid row and falls toward the bottom grid row, where water with nowhere lower to go spills off the panel. A fresh world starts damp, just under visible, and only gathered water shows: the streams. Below `Rain` 10, rain falls as cloudbursts of `8 / Rain` raindrops' water (rounded up, so single raindrops from Rain 8) that much less often, the same water in all, so a light rain still runs as a visible trickle. `Rain Burst` rains on the top grid rows. It remembers which tiles actually played (not saved, so a loaded world starts with none): a tile that lit without playing sends no Off when it goes dark, and one that rises again while its note still sounds holds it instead of playing a second On. |
| `cracks` | Crack tips propagate through stressed tiles; new tips activate; stress-only tiles are stable/quiet. A tip with no open neighbor settles into the crack, so the next impact can land: with no tip left, an impact strikes the first unbroken tile from a point that steps one tile a tick, at any `Stress`. `Stress` above 0 always outweighs relief (below 20 stress eases less often, and at 1 and 2 never), so haze builds at every Stress, slowly at low ones, and a hazy tile breaks into a new tip with a chance that grows with its stress, so a slow `Propagation` still cracks and shatters the pane instead of holding it hazy. Shatter/replace removes visible pane tiles in bounded staged passes with deactivate triggers. |
| `coral` | Exposed cardinal colony surfaces grow (an empty tile touching only one tile of its colony skips growing with three quarters of the `Competition` chance, so high Competition keeps colonies to compact patches), adjacent opposing colonies become skeletons instead of converting, and living coral bleaches into skeleton after 32 ticks. Only living coral is lit: becoming skeleton deactivates a tile, and a skeleton blocks growth, dark and silent, until it breaks away after `Breakaway Age`. A reef with no living coral left is seeded again along the bottom edge. |
| `physarum` | Bounded agents follow trail and food and deposit evaporating memory; one step in sixteen each way an agent wanders off its course, so the swarm never settles into a loop. Food is stable/quiet; Regather Slime forces new agent-tile activate accents. It remembers which tiles actually played (not saved, so a loaded world starts with none): a tile that lit without playing sends no Off when it goes dark, and one an agent enters while its note still sounds holds it instead of playing a second On. |
| `vines` | Tendril tips grow into open space, an empty neighbor with at least two empty sides of its own, reaching for the light (the highest such neighbor) with the `Light Bias` chance and otherwise for the most open one; branches reserve empty tiles without wrapping. A tip with nowhere to grow becomes stem, stems turn to leaves after `Prune Age` and leaves fall after half that, and a vine with no tips left sprouts up to three new tips on random tiles of the lowest grid row that has room to grow; a grid with no such room waits for leaves to fall. Pruning deactivates removed vines; direct planting uses exact tiles. |
| `fractal_explorer` | Samples Mandelbrot/Julia regions with drift and zoom. A dive that zooms past 512, where the grid runs out of detail, flies on to a random other region and starts over from the wide view, as Jump Region does; a fresh world starts at a random region too, and both follow the layer's Seed. With `Zoom Rate` 0 the view pans one step a tick and keeps the direction of its last pan while it still finds detail there. Class increases activate, class disappearance deactivates, and a grid press moves the view so the point the pressed tile showed becomes its center, then activates the pressed tile once if it still shows something there. The mode action key is `toggleFractalMode`. |
| `maze_growth` | Carves one-tile corridors from frontiers and moves walkers over open corridor tiles (never onto a frontier), never wrapping. Frontiers and walkers pick their direction from the layer's random stream. Frontiers wait while three quarters of the grid is open, and a maze with no frontier opens one in a wall beside its open tiles. On a step where no frontier carved, each walker digs on into a neighboring wall with a 20 % chance (not while three quarters of the grid is open), so a maze that stopped growing, at `Carve` 0 or with corridors collapsing at `Collapse Age` 1, keeps changing. Corridors older than `Collapse Age` collapse at any `Carve`. Collapse/removal deactivates visible tiles. `Restart Layer` places up to 8 walkers around the starting corridor; whenever fewer than `Walker Count` walk (one was pressed into a wall, or the count went up), the missing ones appear on open corridor tiles picked by the layer's random stream (never on a frontier, which keeps carving). |
| `predator_prey` | Grass persistence and regrowth are visible, quiet `Stable` background events. Animals activate on entry, birth, and reseed, deactivate on move-out or death, and are stable while persisting. A predator eating a herbivore adds a one-tick trigger-only cardinal burst without changing neighbor tiles, so visible grass may briefly activate as accents; a burst tile with no animal on it deactivates on the next tick, so each accent is a one-step note. A herbivore or predator that dies out is reseeded on a random open tile. Animals take turns in a random order each tick and try their neighbors in a random order, so herds wander every way instead of drifting to the top grid row. |
| `twinkle` | Deterministic 1–5 star cap: births activate, deaths deactivate, persisting stars are stable, inactive tiles are quiet. A manual birth at the cap replaces one deterministic star. One tick performs at most one eligible fade and one birth. An empty sky births a star with at least a 20 % chance while `Birth Chance` is above 0. `Star Life` gates fading; `Cluster Bias` picks clipped, non-wrapping neighborhoods over global empty tiles. Missing saved tiles seed the deterministic default, while an explicit empty array stays empty. `Reseed Stars` and `Clear Grid` are its only actions; Build `Restart Layer` starts the world over quietly. |
| `cyclic` | Cells chase the next discrete state through a clipped Moore neighborhood where every neighbor counts once: a cell with at least `Threshold` neighbors (4 times `Threshold` at `Range` 2, whose 24 neighbors outnumber Range 1's 8 three times over) in its next state moves on, and one with fewer but at least one moves on with the chance (neighbors / that many). Only state 1, the front a resting cell moves into, is lit: entering it activates, leaving it deactivates. A press sets its tile to the front and activates it, even if it already was one. `Seed Random` scatters every state at random; a world with no front left, one where no cell has a neighbor in its next state, or one where no cell has moved for 8 ticks scatters itself again. At `Threshold` 1 the spirals settle into turning with a period of `States` steps; the default `Threshold` 2 keeps the fronts ragged instead. |
| `pong` | Paddles fill `x=0` and `x=7`, `Paddle Size` tiles tall. The ball moves one column a step plus its slope (-1, 0 or +1) and turns at the top and bottom walls. The receiving CPU predicts where the ball lands and moves at most one tile a step toward the paddle tile it picked for that approach; with a `100 - CPU Skill` percent chance it means to miss. An end-tile hit sends the ball toward that end, a middle hit sends it back flat. A missed ball enters the empty paddle-column tile and scores for the other side (the OLED shows `left : right`), then leaves; after two empty steps the next ball serves from the middle toward the scorer. The ball's new tile activates and its old tile deactivates; paddles are stable, a paddle step activates its new end tile and deactivates the old one, and on a hit the struck paddle tile activates again while it stays lit. A press in a paddle column (`x=0` or `x=7`) moves that paddle one tile toward the pressed grid row. A press in the court (`x=1..6`) puts the ball on that tile, keeping its direction and slope; a ball out of play (a missed ball or the serve pause) serves from there toward the nearer paddle. The ball's new tile activates and its old tile deactivates, like a normal ball step. `Color` only changes the colors: `classic` is white on black, `lawn` and `sandcourt` put a yellow ball and white paddles on a dark green or reddish-orange court. |
| `blockout` | A 3-tile CPU paddle on the bottom grid row and `Start Rows` full grid rows of blocks at the top. The ball moves one grid row a step plus its sideways slope, turns at the side and top walls, and breaks the block it would enter and turns back. While the ball rises the paddle follows its column; while it falls the paddle aims like pong's CPU (`100 - CPU Skill` percent miss chance), and an end tile angles the ball while the middle sends it straight up. A broken block stays lit in its grid row color for one more step and activates, then deactivates as it clears (unless the tile is still a block after a grid row drop). A grid row broken clear leaves the wall and a full grid row drops in at the top, pushing the grid rows above the cleared one down a grid row: pushed blocks make no events, and the new grid row activates (`Row Spawn` `new`) or arrives as stable tiles (`stable`). The ball's path and the paddle's ends activate and deactivate like pong's, the struck paddle tile activates again on a hit, and the rest of the paddle and the wall are stable. Each grid row keeps its own color (red, orange, green, cyan, blue, violet, cycling as grid rows arrive) with a white paddle and a yellow ball on dark blue. A dropped ball enters the bottom grid row, leaves, and after two empty steps serves from just above the paddle. A grid press on an empty block inside the wall grid rows fills it (activate); a press below the wall moves the paddle one tile toward the pressed column. `New Wall` rebuilds the starting wall and serves; Build `Restart Layer` also zeroes the count of cleared grid rows (OLED `B:<blocks> R:<rows cleared>`). |
| `dla` | Each spawn releases a random walker from a free rim tile (any free tile once the rim is full) that wanders until it sits next to the cluster and sticks; up to 8 walkers try per spawn. A cluster of 50 cells releases no walker until a cell breaks off, except that once its oldest cell has outlived `Cell Life` that cell breaks off first and a walker then sticks to what remains (never on the tile just lost), so a long `Cell Life` or a short `Interval` stops short of filling the grid. Every step each aggregate cell breaks off with a 1-in-`Cell Life` chance, so a cluster lives that many steps on average and keeps renewing even when full, more slowly the longer the life; `Off` disables aging/removal, and then a cluster that reaches the rim starts over from the starter cluster at the next spawn. A cell never breaks off on the step it stuck. If aging or presses empty the grid, DLA reseeds its small starter cluster on a random tile at the next step, at any `Cell Life`, so a `Cell Life` of 1 wanders instead of freezing in the middle. |
| `spectrum` | Eight bars, bass on the left: below 90, 200, 440, 980, 2200, 4900 and 10800 Hz and everything above. At each step a bar takes the loudest its range has been since the layer's last step, so a short hit between two steps counts. After a pause it goes on with what sounds now. At very slow tempos a short hit can go unheard. Each grid row is another 7 dB up to full level, and 54 dB below it the bar is dark. Events, presses and silence as below. |
| `volumes` | One bar per instrument, I1 on the left, or with Listen To `buses` B1 to B4 in the first four columns and the master in the sixth, where the [Mix](play.md) page has them. Volume and mute count; a MIDI instrument makes no sound here and stays dark. Bars rise and fall as in `spectrum`. |
| `waveform` | One lit tile per column: the newest 5 ms of the sound, held still on its rising edge, with the middle line on the fifth grid row from the bottom. A flat line is silence, and dark. |

The three listening behaviors hear the sound that has just played, so a layer that plays into what it
listens to feeds itself. A tile that lights activates, one that stays lit is stable and one that goes
dark deactivates. A press moves its column to the pressed tile, plays it and keeps it there for the
next step. Nothing sounding for a quarter of a beat reads as silence. A paused or stopped song hears
nothing, and Play starts from silence; a layer whose behavior is paused by itself keeps its picture and
goes on listening. They save no grid state, follow no Seed, and have nothing for Restart Layer or Sync
to bring back but the empty picture.
