# Your first ten minutes

Octessera comes with a demo patch, so there's nothing to set up before you
start poking things. In ten small steps you'll play with it, change how it
sounds and learn how to keep what you made. It all works in the [desktop
simulator](desktop-simulator.md) too.

## 1. Find your way around the panel

<!-- PHOTO NEEDED: top-down photo of the finished instrument with Main, Aux 1-3, the OLED, Back/Play/Shift/Fn and the grid labelled. Replace the text sketch below with it. -->

```text
+--------------------------------------------------------------+
|              +--------+         |  . . . . . . . .           |
|   (Main)     |  OLED  |         |  . . . . . . . .           |
|              +--------+  [Back] |  . . . . . . . .           |
|                          [Play] |  . . 8 x 8 grid .          |
|          (Aux 1)        [Shift] |  . . . . . . . .           |
|                           [Fn]  |  . . . . . . . .           |
|   (Aux 2)       (Aux 3)         |  . . . . . . . .           |
|                                 |  . . . . . . . .           |
+--------------------------------------------------------------+
```

*Main* is the big knob: turn it to move through the menu, click it to choose.
You won't need it for the first few steps.

In the simulator, click the tiles with the mouse. *Space* is *Play* and *Ctrl*
is *Fn*. Here are [all the keys](desktop-simulator.md#keyboard-and-mouse).

## 2. Press Play

Press *Play*. Five little worlds start at once, each on its own layer with its
own instrument. A sixth is still asleep, and a seventh waits for your hands:

| Layer | Behavior | What you hear |
|---|---|---|
| 1 | `life` | A self-sustaining colony playing a dark saw-and-pulse synth with its own echo |
| 2 | `sequencer` | A beat on the Sampler: kick, clap and open hat |
| 3 | `looper` | A Kalimba |
| 4 | `sequencer` | A bass line on the Swell Bass FM voice |
| 5 | `twinkle` | A sky of stars on FM Glass, asleep for now |
| 6 | `raindrops` | Drops falling onto the synth drum kit, so a stray tom or rim shot lands whenever one hits the bottom |
| 7 | `keys` | Nothing until you play it: a soft electric piano, FM Tine EP |

## 3. Touch it

The grid shows one layer at a time. Hold *Fn* and press the bottom tile of the
left-hand column to make sure you're on Layer 1.

Now press a few tiles. Each one changes the `life` colony, and the synth line
follows whatever the colony makes of it. Some of your tiles die off, some start
something. That's the deal with `life`.

Want to start over? *Shift* + *Back* swaps the colony for three lonely cells.
(Step 9 gets the original back.)

Fancy playing something yourself? Hold *Fn* and press the seventh tile up in the
left-hand column. Layer 7 is a little electric piano spread over the whole grid.
Each tile to the right is the next note, black keys included, and every grid row
goes on where the one below it stopped. The bottom left tile is a low C, and
middle C is the leftmost tile of the fourth grid row up. It sounds for as long as
you hold a tile.

*Fn* and the bottom tile bring you back to Layer 1.

## 4. Wake the stars

Bringing layers in and out is the easiest way to give a piece some shape, so
let's bring in the sleeping one. Hold *Shift* + *Fn* and press the fifth tile up
in the left-hand column. The stars on Layer 5 wake up and start chiming. The
same again puts them back to sleep.

It works on any layer. Try it on the beat (the second tile up), then bring both
back for the next step.

## 5. Ride the faders

So far you've changed what gets played. The **Faders** page changes how it
sounds, with several settings under your fingers at once. Hold *Fn* and press
the sixth tile up in the right-hand column to open it.

The first five columns are sliders. Press higher or lower in a column to move
it:

| Column | What it changes |
|---|---|
| 1 | How bright the synth is |
| 2 | How long the kalimba rings |
| 3 | How much bite the bass has |
| 4 | How much reverb the kalimba and the stars get |
| 5 | How crunchy the bass gets |

The right-hand column is for the stars. The top tile scatters a fresh sky, and
the yellow ones below it nudge how the stars come and go. *Shift* + the top tile
clears the sky.

## 6. Throw in an effect

**Play FX** are effects that last as long as you hold a tile, good for a fill
or a dramatic pause. Hold *Shift* + *Fn* and press the bottom tile of the
right-hand column, then let go of the keys and hold down a tile. The top two
grid rows stutter, freeze, sweep a filter and jump in pitch. Below them you'll
find a tape stop, reverse, echoes and more. You can hold two different kinds at
once.

*Fn* + *Back* leaves the page and gives you the layer back. [Play
pages](play.md) has the rest of them.

## 7. Change a sound

Time for the menu. You should be looking at its five areas already; if not,
press *Back* until you are. (One big moving picture? That's a step too far.
Press *Back* again.)

- **Build:** what each layer does.
- **Link:** how tiles become notes, and the tempo.
- **Shape:** instruments and effects.
- **Play:** the performance pages and recording.
- **System:** saving, connections, updates and shutdown.

Now turn the kalimba into a koto: go to
`Shape > I3: Plucked B1 > Plucked > Preset > Koto` and confirm.

*Back* takes you up one level at a time, so you can go somewhere else from
there. For different drums, try
`Shape > I6: Drum direct > Drum > Kit > Hand Perc`.

You can swap a world just as easily. Open `Build > L1: life > Beh.` and change
`life` to `brain` (in `[Cellular]`) or `raindrops` (in `[Fields]`), and listen
to the same synth tell a different story.

## 8. Change the tempo

Press *Back* until you're on the main menu again. Then go to `Link > BPM`, click
*Main* and turn it. Click again when you're happy.

There's a quicker way while you play: hold *Fn* and press the fourth tile up in
the right-hand column. The **Tempo** page has tiles from slow to fast, and one
in the top left corner to tap along on. *Fn* + *Back* leaves the page and puts
you back on the main menu.

## 9. Keep it or throw it away

Your changes aren't saved until you say so. Three ways to end this, all from the
main menu:

- **Keep it:** `System > Saves > Save Default`. It'll be there next time you
  start.
- **Go back to your last save:** `System > Saves > Load Default`.
- **Go back to the demo patch:**
  `System > Maintenance > Reset > Factory Patch`. To start with it next time too,
  choose **Save Default** afterwards.

[Saving your music](saving.md) covers named patches and Auto Save.

## 10. Switch off

The next start loads whatever you saved last. Press *Back* until you're in the
**System** menu again, choose **Shutdown** and confirm. Wait until the grid
lights are out and the screen is dark before you pull the power.

In the simulator, just close the window.

## Where next

- Keep the [controls cheat sheet](controls-cheat-sheet.md) nearby while your
  fingers learn the combos.
- Pick new worlds for your layers from the [behaviors](behaviors.md).
- Go further with [the sounds](sound.md): instruments, the mixer and effects.
