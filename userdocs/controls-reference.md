# Controls reference

This is where you look things up: what a mark on the screen means, how to set up
the Aux encoders, or which computer key plays which tile. For the everyday
buttons and combos, use the [controls cheat sheet](controls-cheat-sheet.md).

- [Status on the OLED](#status-on-the-oled)
- [Context help](#context-help)
- [Aux encoders and auto-map](#aux-encoders-and-auto-map)
- [Grid preview colors](#grid-preview-colors)
- [Stop and pause](#stop-and-pause)
- [Knob steps](#knob-steps)
- [Sample browser](#sample-browser)
- [USB-host keyboard](#usb-host-keyboard)

## Status on the OLED

### Along the top

| What you see | What it tells you |
|---|---|
| Menu path, top left | Where you are, in the color of the menu area. Long paths lose their beginning (`../`), never the page you're on. The main menu shows the layer you're playing instead, like `L3: raindrops`. |
| Three bars, top right | How hard the audio engine is working. All gray: hardly at all. One green: comfortable. Two yellow: getting busy. Three red: it has reached *CPU Warn* (`System > Audio > Engine`). In the simulator, this is your computer's load. |
| Red `CLIP` | The output is too loud and distorts. Turn down `System > Audio > Master Vol`, or the instruments on the Mix page. It disappears two seconds after the last clipped moment. |
| Green tick | Your work is being saved. |
| Red cross | Saving failed, usually because the card is full. You can keep playing, but your latest changes aren't on the card yet. Free up some space and save again. |
| Red square | The audio engine was late and you may have heard a dropout. Capacity mode only; it clears after a few seconds. |

### In the menu

| What you see | What it tells you |
|---|---|
| `Step Rate  1/8` | A value. Click, then turn to change it. |
| `Beh.: life >` | A choice from a list. Click to open the list. |
| `>` | Opens another page. |
| `!` | Does something right away. |
| `▸` in a list | The entry you're using now. |
| Bars instead of numbers | Easier to read at a glance. If you'd rather have digits, set `System > Display > Num Style` to `numbers`. |
| A little cap on the left | An [Aux encoder](#aux-encoders-and-auto-map) controls this menu row. |

You can change the lettering too: `System > Display > Main Font` and
`Small Font` switch between my redrawn letters (`Octessera`) and the original
fonts (`Original`).

### Along the bottom

| What you see | What it tells you |
|---|---|
| Caps with labels, left | What each [Aux encoder](#aux-encoders-and-auto-map) does on this page. |
| Red disc | You're recording. It pulses so you don't forget. |
| Play, pause or stop icon | What the transport is doing. While playing, it blinks yellow on beats and green at the start of a bar. |
| Diamond | Lights up whenever something triggers. |
| `Q` around the diamond | Queued: something you changed is waiting for its step, beat or bar. It goes away when the change comes in. |

Short messages cover the Aux labels for a moment. One you may meet is
`May flicker`: you've turned `System > Display > Grid Bright` above 20,
which can make the grid flicker. At 20 it stopped in my tests. If the grid stops
answering, it's more likely the grid cable. See [troubleshooting](troubleshooting.md#the-grid-flickers-or-stops-answering).

### Watching the sound

- **On the main menu,** the wiggly line is everything you hear, drawn live.
  `System > Display > Home Visual` swaps it for frequency bars (`spectrum`) or a
  scrolling `waterfall`, or turns it off.
- **Full screen,** press *Back* on the main menu for the [performance
  view](play.md#playing-from-the-performance-view).
- **One sound at a time,** open `Signal` on an instrument, an FX bus or
  `Global FX` while playing. Click *Main* to change the picture, turn it to
  zoom, and press *Back* to leave.

### On a big screen

Playing for other people? Plug a monitor or TV into the mini-HDMI port and it
shows your grid. `System > Display > HDMI Video > Mode` picks the view:

| Mode | What it shows |
|---|---|
| `Live Grid` | The grid as you see it on the instrument. This is the factory setting. |
| `Plain Grid` | Only the world of the layer you're on, without scan lines or Play pages. |
| `Behavior` | The same picture as `Plain Grid`. |
| `Cycle` | One layer's world after the other. **Bars per Cycle** sets how long each one stays. |
| `Terminal` | The Linux login instead of the grid. |

**Grid Lines** draws lines between the tiles.

## Context help

Every menu row has its own explanation. Highlight one, hold *Shift* and *Fn*,
then click *Main*. Turn *Main* to scroll; click it or press *Back* to close.

If you forget what *Shift* or *Fn* is for, hold it for more than a second and
the screen reminds you. (With a Play page open, *Shift* stays quiet, because
the page may use it for something else.) `System > Basic Help` has the core
shortcuts in one place.

## Aux encoders and auto-map

The three small knobs keep the settings you reach for most under your fingers,
wherever you are in the menu. Turning one changes a value, and clicking it runs
an action.

You don't have to set anything up. **Auto-map** gives each knob something useful
for the page you're on. Hold *Shift* for a second set: the three most-used
controls are on the plain knobs, the next three with *Shift*. If an effect has a
Mix, it's always on *Aux 1*. A setting whose menu row is hidden right now, like a
`sequencer`'s Page X while it has one page, leaves its knob free for your own binding.

Numbers move in normal steps, or fine steps with *Fn* held. Lists and switches
move one option at a time.

### Bind your own

- **Bind:** highlight a setting or an action and press *Fn* + click the Aux
  encoder you want. Add *Shift* to put it in the *Shift* set. A setting goes on
  the turn, an action on the click.
- **Change or clear:** go to `Link > Mappings > Aux Mappings`. Each Aux has
  Turn, Click, S+Turn and S+Click (*S* for *Shift*).
- **Choose who wins:** your own bindings beat auto-map. To turn that around, set
  `System > Controls > Aux Prio.` to *Auto*; yours then fill the gaps.
  `System > Controls > Auto Map` switches auto-map off.

A behavior's action, *Restart Layer* or a *Launch* action stays with the layer you picked it for: bind
Layer 5's *Restart Layer* and the click restarts Layer 5, even while you play Layer 1.
System settings can't be bound; you'll see `That setting can't be assigned.`

### See every mapping at once

*Fn* + click *Main* lists what all three encoders do, with and without *Shift*.
`Trn I1 Cutoff: 151` means turning that encoder changes instrument 1's cutoff,
now at 151. `Clk Assign FX` is what its click does, and `-` means nothing is
bound.

Turn *Main* to scroll; click it or press *Back* to close. The Aux encoders do
nothing while the list is open, so you can't change anything by accident.

### Aux marks on the screen

| Mark | Meaning |
|---|---|
| A little cap with dots | One dot is *Aux 1*, two *Aux 2*, three *Aux 3*. |
| A bar under the cap | Hold *Shift* while you turn or click that encoder. |
| A label at the bottom | What turning does on this page. |
| A label with `!` | What clicking does. |
| `not active` message | The binding is still there, but what it controls is hidden or switched off right now. |

Hold *Shift* to see the labels of the *Shift* set. To hide the labels, switch off
`System > Controls > Auto Hints` (auto-map's) or `Manual Hints` (your own). The
caps beside the menu rows stay.

## Grid preview colors

Hold *Fn* and the edges of the grid show where you can go.

| Left column | Layer |
|---|---|
| Bright blue | The one you're on. With a Play page open, every layer with a behavior is blue. |
| Dim green | Another layer with a behavior. |
| Red | A layer with everything paused on the [Launch page](play.md#launch): bright for the current one, dim for the others. With a Play page open, bright on all of them. |
| Magenta | A layer whose Trigger Gate is closed: bright for the current one, dim for the others. With a Play page open, bright on all of them. |
| Dim gray | Empty. |

In the right column, Play pages are dim yellow and the open one is green. *Fn*
shows the technical pages, *Shift* + *Fn* the musical ones.

## Stop and pause

**Pause** (*Play*) lets go of the notes and lets their tails ring out. Keys
you're still holding keep playing. *Play* again carries on exactly where you
left off.

**Stop** (*Shift* + *Play*) cuts every sound, held keys included, and goes back
to the start: the scan line, the pattern behaviors and the Looper all rewind. A
MIDI Start from other gear rewinds in the same way.

Neither one touches your settings, a recorded loop or what your worlds have
grown into.

## Knob steps

Small changes matter more at some values than at others, so the size of a step
isn't always the same. For any number, hold *Fn* for finer steps.

| Setting | One click of the knob |
|---|---|
| Times in milliseconds | 1 ms below 20 ms, 5 ms up to 100 ms, 25 ms up to a second, 100 ms beyond |
| Effect frequencies, rates and Q | About a quarter-tone |
| Reverb Decay and delay Feedback | Smaller and smaller near the top, so long tails stay easy to set |
| Everything else, instrument filter cutoffs included | Even steps |

## Sample browser

This is where you pick a sound for a Sampler slot. A slot's menu row under
`Edit`, like `S1: kick.wav >`, opens the browser in that file's folder, with
`▸` beside the file you have loaded.

| What you see | What it means |
|---|---|
| `..` | Go up a folder. |
| `[folder]` | Open this folder. |
| A name | A sample. Press *Play* to hear it before you choose; a small triangle shows while it sounds. |
| `[* folder]` | A favorite: a shortcut in the main samples folder. |
| `Set Favorite`, `Remove Favorite` | Adds the folder you're in to the favorites, or takes it off again. |
| `(loading...)` | The list is on its way. |
| `(empty)` | Nothing here. |

## USB-host keyboard

Plug a computer keyboard into the instrument and it becomes a second set of
controls: grid, knobs and buttons. A [Bluetooth keyboard](bluetooth.md) works
the same way, and so does your own keyboard in the [desktop
simulator](desktop-simulator.md).

### Connect it to the instrument

- **Raspberry:** set `System > Connections > USB To` to USB Gear and use
  an OTG adapter in the USB data port.
- **Orange:** use the left USB-C port, the one with one dot.
- **Either board, Bluetooth too:** `System > Display > HDMI Video > Mode` can
  be anything but `Terminal`. The factory setting, `Live Grid`, is fine.

Use one keyboard at a time; a second one is ignored. The [USB roles
page](hardware/usb-roles.md) has the wiring.

### Knobs and buttons

Keys count by where they sit, not by what's printed on them, so your layout
doesn't matter. The tables show German and US keycaps for each spot.

| Key (German / US keycap) | Instrument control |
|---|---|
| *←* / *↑* and *→* / *↓* | Turn *Main* left / right. |
| *Enter* or the number pad's *Enter* | Click *Main*. |
| *1* / *2* / *3* | *Aux 1* left / click / right. |
| *Q* / *W* / *E* | *Aux 2* left / click / right. |
| *A* / *S* / *D* | *Aux 3* left / click / right. |
| *Backspace* / *Escape* | *Back*. |
| *Space* | *Play*. (The letter *S* is the *Aux 3* click.) |
| *Shift* | *Shift*. |
| *Control* (*Strg*) | *Fn*. |
| Left *Alt* (hold) | The grid keys play the top half instead of the bottom. |

### The grid

Four lines of eight keys play the bottom half of the grid. Hold the left *Alt*
and the same keys play the top half. From left to right they are grid columns 1
to 8:

| Keys (German) | Keys (US) | Grid row | With left *Alt* |
|---|---|---|---|
| *4 5 6 7 8 9 0 ß* | *4 5 6 7 8 9 0 -* | 4 | 8 (top) |
| *R T Z U I O P Ü* | *R T Y U I O P [* | 3 | 7 |
| *F G H J K L Ö Ä* | *F G H J K L ; '* | 2 | 6 |
| *C V B N M , . -* | *C V B N M , . /* | 1 (bottom) | 5 |

Press, hold and let go of a key just like a tile. Combos work too: *Control*
with *4*, *R*, *F* or *C* (the left grid column) picks a layer. Arrow and
Aux-turn keys repeat when held; the others don't.
