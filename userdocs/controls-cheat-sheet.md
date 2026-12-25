# Controls cheat sheet

Keep this beside the instrument while you learn where everything lives. The
[printable quick reference](print/quick-reference.pdf) is the one-sheet
version, and the [controls reference](controls-reference.md) has the fine
print: the keyboard map, the Aux encoders and every mark on the OLED.

Octessera has regular controls and a few temporary modes (Play pages, tile
assignment, the probability painter, context help). When in doubt, look at
the OLED. It always shows what the controls are acting on.

## Learn these five first

| Control | What it does |
|---|---|
| Turn *Main* | Move through menus, or change the value you're editing. |
| Click *Main* | Select, enter, edit or confirm. |
| *Back* | Leave an edit, an overlay or a menu level. |
| *Play* (*Space* in the simulator) | Start or pause. |
| Hold *Fn*, press a grid edge tile | Left column picks a layer, right column picks a Play page. Hold *Shift* + *Fn* for the other page bank. |

## Regular controls

| Control | What it does |
|---|---|
| Turn *Main* | Move through the menu. While editing a number, a plain turn moves in normal steps and an *Fn* turn in fine steps, with or without *Shift*. |
| Click *Main* | Select a row, enter a group, start or finish an edit, or run an action. |
| *Back* | Finish the current edit, leave the current overlay, or go up one menu level. On the main menu it opens the performance view (`System > Display > View on Back`). |
| *Fn* + *Back* | Same as *Back*, but never opens the performance view, so on the main menu it leaves the open Play page. |
| *Play* | Play or pause. Pause lets go of every note you aren't holding, so tails ring out; keys you still hold keep playing. In the sample browser it previews the highlighted sample instead. |
| *Shift* + *Play* | Stop: cut every sound and return to the start. Under external MIDI sync it resyncs at the next bar instead. |
| *Fn* + *Play* | Stop, always, even in the sample browser or under external sync. |
| *Fn* + turn *Main* right (not editing) | While paused or stopped, step the active layer's world forward one generation. |
| *Shift* + *Back* | Clear and re-initialize the active layer. Very useful, and you have to mean it. While editing text, it deletes a character instead. |
| *Shift* + *Fn* + click *Main* | [Context help](controls-reference.md#context-help) for the highlighted row. |
| *Fn* + click *Main* | Open the [Aux mappings](controls-reference.md#aux-mappings-modal) list. |
| *Fn* + click an Aux encoder | Bind the highlighted value or action to that encoder ([more](controls-reference.md#aux-encoders-and-auto-map)). |

## Grid navigation

| Control | What it does |
|---|---|
| Hold *Fn* | Preview: the left column shows the layers, the right column the technical Play pages. Hold *Shift* + *Fn* for the musical ones. ([Colors](controls-reference.md#grid-preview-colors)) |
| *Fn* + left column | Jump to that layer (bottom row is Layer 1). This also closes any open Play page. |
| *Fn* + right column | Open a technical Play page. From the bottom: Mix, Pan, Route, Tempo, LFO, Faders. |
| *Shift* + *Fn* + right column | Open a musical Play page. From the bottom: FX, XY, Transpose, Rate, Trigger Gate. |
| *Shift* + tile (a mappable row in the menu) | Hold *Shift* while a bindable row is highlighted and the bottom two rows and left two columns light up as lanes: rows 1 and 2 are X Slot 1 and 2, columns 1 and 2 are Y Slot 1 and 2. Press a lane tile to map the row there; press again for inverted, a third time to clear. |
| Hold a lit Sequencer tile, turn *Main* | With `Levels` at `low/med/high`: step its level through off, Low, Med, High (green, yellow, magenta). The OLED says `Tile 4,2: High`, and letting go keeps the tile on. At `on/off` *Main* just scrolls the menu as usual. A plain tap on a lit tile switches it off when you let go. |
| *Shift* + *Fn* + left column | Gate or ungate that layer's triggers without switching to it. Gating releases its held notes, and the layer turns magenta in the left column. |

The Play pages themselves are explained in
[Play pages](play.md).

## Assignment modes

These take over the grid until you press *Back*, except Play FX assignment and
the Faders Tile Map, which let go after one tile press. In the stamping modes,
*Shift* + tile applies to the whole row and *Shift* + *Fn* + tile to the whole
column. The Arp pattern takes the row (that tile in every step) but not the
column.

| Mode | Opened from | What a press does |
|---|---|---|
| Sample assignment | `Sampler > Assign` | Stamps the selected sample slot plus Tile Tune and Fine, and Tile Level while Vel Levels is on. Low, Medium and High tiles light green, yellow and magenta, the same soft-to-strong colors as the probability map; Base tiles gray; other slots dim gray. |
| Drum assignment | `Drum > Assign` | Stamps the selected voice plus the Tile values (Tile Level only while Vel Levels is on). The selected voice's tiles light bright white, other voices dim white. |
| MIDI Drum assignment | `MIDI Drum > Assign` | Stamps Note and Tile Vel. Tiles with that exact stamp light bright white, other stamped tiles dim white. |
| Trigger probability map | `Link > Lx > Trigger Prob. > Assign` | Cycles the tile through zero, low, high and full (dark, green, yellow, magenta). |
| Delay Stamps | `Link > Lx > Delay Stamps > Assign` | Cycles the tile through no stamp and stamps 1 to 4 (dark, blue, magenta, yellow, green). |
| Arp pattern | `Link > Lx > Arp > Pattern > Assign` (Mode `custom`) | A column per step, a row per degree up from the held key at the bottom. A tap steps the step through note, +octave, -1, both and rest (green, blue, yellow, magenta, dark); another row moves it; *Shift* + tap sets every step. The step playing shows white. |
| Note stamps | `Link > Lx > Note Mapping > Assign` (Mode `Stamp`) | Stamps Tile Note. Tiles with the current note light gray, other notes dim gray. For louder and softer tiles, see [Intensity](link.md#some-tiles-louder-than-others). |
| Play FX assignment | `Play > FX > Assign` | Stores the current momentary effect on the tile, then lets go. |
| Faders Tile Map | `Play > Faders > Tile Map > Assign` | Stores the Tile Map on one action-column tile, then lets go; another column keeps it waiting. |

When stamping, pressing a tile that already holds exactly that stamp clears it;
anything else gets overwritten. More in
[Drum and Sampler tiles are stamps](sound.md#drum-and-sampler-tiles-are-stamps).

## From tile to sound

Every note takes the same trip: a behavior lights tiles (Build), Link turns
them into notes, Shape makes them sound, and the Play pages lean in from the
side. The [detailed version](sound.md#the-whole-path-in-detail) has every stop.

![Simplified tile-to-sound flow, each area in its menu color](print/flow-simple.svg)

## Tiny survival notes

- The OLED is the truth. If the grid does something odd, you're probably on a
  Play page or in an assignment mode. Check the OLED, then press *Back* or
  jump away with *Fn*.
- Help is *Shift* + *Fn* + click *Main*. I made it a three-finger combo so you
  won't open it by accident (you also won't remember it the first week, which
  is why it pops up right after the startup screen).
- If a behavior gets too busy, try probability before you delete the pattern.
  Let it breathe.
