# Controls cheat sheet

Keep this beside the instrument while your fingers learn where everything
lives. There's a [printable version](print/quick-reference.pdf) too. For the
marks on the screen, the Aux encoders and the keyboard map, see the [controls
reference](controls-reference.md).

## Learn these five first

| Control | What it does |
|---|---|
| Turn *Main* | Move through the menu, or change the value you're editing. |
| Click *Main* | Open a menu row, start or finish an edit, or run an action. |
| *Back* | Finish the edit, or go up one level. |
| *Play* | Play or pause. |
| Hold *Fn*, press a tile at the grid's edge | Left column: pick a layer. Right column: open a Play page. |

## If you get lost

Look at the OLED: it always shows what the controls are acting on. If the grid
does something odd, you're probably on a Play page or in an assignment mode.
*Fn* + *Back* gets you out, sometimes after a press or two.

For help on the highlighted menu row, hold *Shift* + *Fn* and click *Main*. I
made it a three-finger combo so you won't open it by accident. You also won't
remember it the first week, so it pops up on the screen at startup.

## Playing and stopping

| Control | What it does |
|---|---|
| *Play* | Pause lets tails ring out, and keys you're still holding keep playing. In the sample browser, *Play* previews the highlighted sample instead. |
| *Shift* + *Play* | Stop: cut every sound and return to the start. When Octessera follows an external MIDI clock, it lines up again at the next bar instead. |
| *Fn* + *Play* | Stop, always, even in the sample browser or on an external clock. |
| *Fn* + turn *Main* right | While paused or stopped (and not editing), move the layer's world on by one step. What you paused on the Launch page stays put. |
| *Shift* + *Back* | Restart the layer: its world starts over, and steps you drew, loops and pressed pattern hits stay. Keys you're still holding keep playing. While editing text, delete a character instead. |

## Menu and knobs

| Control | What it does |
|---|---|
| *Fn* + turn *Main* while editing | Change a number in fine steps. |
| *Back* on the main menu | Open the [performance view](play.md#playing-from-the-performance-view). (`System > Display > View on Back` turns this off.) |
| *Fn* + *Back* | Same as *Back*, but never opens the performance view. |
| *Shift* + *Fn* + click *Main* | [Help](controls-reference.md#context-help) for the highlighted menu row. |
| *Fn* + click an Aux encoder | Put the highlighted setting or action on that encoder. Add *Shift* for its [second set](controls-reference.md#aux-encoders-and-auto-map). |
| *Fn* + click *Main* | See [what every Aux encoder does](controls-reference.md#see-every-mapping-at-once) right now. |

## Layers and Play pages

Hold *Fn* and the edges of the grid light up to show where you can go
([colors](controls-reference.md#grid-preview-colors)). Each [Play
page](play.md) turns the grid into something else to perform with.

| Control | What it does |
|---|---|
| *Fn* + left column | Go to that layer, with Layer 1 at the bottom. This also closes an open Play page. |
| *Shift* + *Fn* + left column | Silence that layer, or bring it back, without going to it. A silenced layer is magenta in the left column. Tiles you press yourself still sound. (This closes the layer's Trigger Gate and lets go of its held notes.) |
| *Fn* + right column | Open a technical Play page. From the bottom: Mix, Pan, Route, Tempo, LFO, Faders. |
| *Shift* + *Fn* + right column | Open a musical Play page. From the bottom: FX, XY, Transpose, Rate, Trigger Gate, Launch. |

## Two handy grid moves

**Make a sequencer step louder or softer.** With the Sequencer's `Levels` at
`low/med/high`, hold a lit tile and turn *Main*: off, Low, Med, High (green,
yellow, magenta). With `Levels` at `on/off`, *Main* scrolls the menu as usual.

**Let a tile's position steer a setting.** Notes on the right can be brighter
than notes on the left, for example. Highlight a setting in the menu and hold
*Shift*. If it can be steered this way, the bottom two grid rows light up for
left to right (X Slot 1 and 2), and the left two columns for bottom to top
(Y Slot 1 and 2). Press a tile in one to connect the setting, again to flip its
direction, and a third time to disconnect it. More under [X and
Y](link.md#x-and-y-position-steers-the-sound).

## Assignment modes

Some settings belong to a single tile, like which drum it plays or how likely
it is to sound. Choose **Assign** in the menu and you can paint them onto the
grid, tile after tile. Press *Back* when you're done.

Is a pattern too busy? Before you delete anything, try painting lower odds on
some of its tiles with Trigger probability. Let it breathe.

| Mode | Opened from | What a press does |
|---|---|---|
| Samples | `Sampler > Assign` | Gives the tile the selected sample slot, plus Pad Tune and Fine (and Pad Level while Vel Levels is on). Low, Medium and High tiles light green, yellow and magenta, tiles without their own level gray, and other slots dim gray. |
| Drums | `Drum > Assign` | Gives the tile the selected voice and its Pad values (Pad Level only while Vel Levels is on). Tiles with that voice are bright white, other voices dim white. |
| MIDI drums | `MIDI Drum > Assign` | Gives the tile Note and Pad Vel. Tiles with exactly those are bright white, others dim white. |
| Trigger probability | `Link > Lx > Trigger Prob. > Assign` | Steps the tile through never, low, high and always (dark, green, yellow, magenta). |
| Delay Stamps | `Link > Lx > Delay Stamps > Assign` | Steps the tile through no stamp and stamps 1 to 4 (dark, blue, magenta, yellow, green). |
| Notes | `Link > Lx > Note Mapping > Assign` (Mode `Stamp`) | Gives the tile the note set in Tile Note. Tiles with that note are light gray, others dim gray. For louder and softer tiles, see [Intensity](link.md#some-tiles-louder-than-others). |
| Arp pattern | `Link > Lx > Arp > Pattern > Assign` (Mode `custom`) | Draws the arpeggio: a column per step, and a grid row per note, counting up from the lowest key you hold. Tap a step for note, +octave, -1, both or rest (green, blue, yellow, magenta, dark). *Shift* + tap sets every step. The step playing is white. |
| Play FX | `Play > FX > Assign` | Puts the current effect and its settings on the tile. After *Back*, press the tile to play it. |
| Faders Tile Map | `Play > Faders > Tile Map > Assign` | Puts the Tile Map's action or setting on a tile in an action column. |

For samples, drums, MIDI drums, notes, Play FX and the Tile Map, pressing a tile that already has
exactly that setting clears it; anything else is overwritten. More in [Drum and
Sampler tiles are stamps](sound.md#drum-and-sampler-tiles-are-stamps).

To fill faster, *Shift* + tile paints its whole grid row and *Shift* + *Fn* +
tile its whole column. (The Arp pattern has no column fill, and the Tile Map
fills only the action columns.)
