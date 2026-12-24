# Controls reference

The long version of the [controls cheat sheet](controls-cheat-sheet.md): the
fine print behind the buttons, the keyboard map, the Aux encoders and what
every mark on the OLED means.

## Stop, pause and curved steps

Stop cuts every sound, held keys included, and rewinds the transport, the
scan line, the pattern behaviors and the Looper's playback position (so does
an accepted MIDI Start or resync). It keeps
your evolved worlds, your settings and the recorded loop. Pause lets go of
every note so tails ring out, while keys you still hold keep playing; Play
picks up exactly where it left off.

**Curved steps.** Times, frequencies and decay amounts take smaller steps where
small changes matter. Millisecond times move 1 ms per detent below 20 ms, 5 ms
up to 100 ms, 25 ms up to a second and 100 ms beyond (with *Fn*, one notch
finer). Effect frequencies, rates and Q move about a quarter-tone per detent.
Reverb Decay and delay Feedback slow down near the top so long tails stay
settable. Instrument filter cutoffs keep their ordinary steps, and everything
else moves in plain even steps.

## Grid preview colors

Hold *Fn* and the edge columns light up as a preview:

- **Left column, layers:** bright blue for the current one, dim green for the
  other layers with a behavior, dim gray for empty ones. With a Play page open, every layer with a
  behavior shows blue. A gated layer shows magenta instead: bright for the
  current one, dim for the others.
- **Right column, Play pages:** the technical pages in dim yellow, with the
  open one in green. Hold *Shift* + *Fn* to see the musical ones.

## USB-host keyboard

A computer keyboard plugged into the instrument (or a paired
[Bluetooth keyboard](bluetooth.md)) acts as a second set of controls, not a
typing machine. The [desktop simulator](desktop-simulator.md) uses the same
map.

Keys count by where they sit, not by what's printed on them, so any layout
puts the same tiles under the same fingers. The tables show the German and
the US keycaps for each spot.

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
| Left *Alt* (hold) | Grid keys play the top half instead of the bottom. |

**The grid on your keyboard.** Four rows of eight keys are the bottom half of
the grid; hold the left *Alt* and the same keys are the top half. Left to
right is grid column 1 to 8:

| Keys (German) | Keys (US) | Grid row | With left *Alt* |
|---|---|---|---|
| *4 5 6 7 8 9 0 ß* | *4 5 6 7 8 9 0 -* | 4 | 8 (top) |
| *R T Z U I O P Ü* | *R T Y U I O P [* | 3 | 7 |
| *F G H J K L Ö Ä* | *F G H J K L ; '* | 2 | 6 |
| *C V B N M , . -* | *C V B N M , . /* | 1 (bottom) | 5 |

A key is a tile: press it, hold it, let go, just like a grid button.
*Shift*, *Control* or both plus a grid key work like the modifiers with a
tile, so *Control* with *4*, *R*, *F* or *C* (the left grid column) picks a
layer. Arrow and Aux-turn keys repeat when held; grid keys and buttons don't.

Two conditions apply. `System > Display > HDMI Video > Mode` has to be a
graphical mode, not `Terminal` (the shipped default `Live Grid` is fine). A
wired keyboard on the Raspberry also needs `System > Connections > USB Role`
set to Host; on the Orange, use the one-dot USB-C port. Only the first
keyboard picked up gets the controls. The
[USB roles page](hardware/usb-roles.md) has the wiring side.

## Context help

Highlight a row with *Main*, hold *Shift* and *Fn*, then click *Main*. Turn
*Main* to scroll; click *Main* or press *Back* to close it.

Help belongs to the highlighted row, whether it's a parameter, action,
selector or mode. For another row, close help, highlight that row and ask
again. Hold *Shift*, *Fn* or both for more than a second and the OLED reminds
you what they do (the Shift reminder stays quiet while a Play page is open,
because Shift + grid means something else there). `System > Basic Help`
shows the core shortcuts in one place.

## Aux mappings modal

| Control | What it does |
|---|---|
| *Fn* + click *Main* | Open the list from anywhere, stopped or playing. It stays open after you let go of *Fn*. |
| Turn *Main* | Scroll. |
| Click *Main*, *Fn* + click *Main*, or *Back* | Close. |

It shows all three Aux encoders' turn and click bindings in the normal and
*Shift* banks, with `-` for unbound. `Trn I1 Cutoff: 151` next to the
one-pip icon is Aux 1's turn, instrument 1's cutoff at 151, and
`Clk Assign FX` below it is Aux 1's click. The Aux encoders do nothing while
it's open, so you can't change anything by accident.

## Aux encoders and auto-map

Each Aux encoder has a **turn** binding (changes a value) and a **click**
binding (runs an action). Auto-map gives any turn or click you haven't bound
yourself the most useful control of whatever menu area you're in. Your own
bindings win, unless you set `System > Controls > Aux Prio.` to *Auto*: then
the page's auto-map wins and your bindings fill in wherever it has nothing.
`System > Controls > Auto Map` switches auto-map off.

- Bind your own: highlight a row and press *Fn* + click that Aux encoder. A
  value becomes its turn binding, an action its click binding. A behavior
  action or *Reset* stays with the layer you bound it on: bind L5's *Reset* and
  the click resets L5 even while you play L1. Bindings are for playing, so
  System rows stay out of it: binding one just says `That setting can't be
  assigned.`
- To see, change or clear your bindings in the menu, go to
  `Link > Mappings > Aux Mappings`: each Aux has its Turn, Click, S+Turn and
  S+Click rows.
- *Shift* + *Fn* + click an Aux encoder binds into the *Shift* bank instead.
  Hold *Shift* while turning or clicking to use it. Auto-map puts the three
  most-used controls on the plain encoders and the next three on the *Shift*
  bank. On any effect with a Mix (an FX bus or Global FX slot, or Play FX),
  Mix is the first row of its page and Aux 1's turn, so the wet/dry knob is
  always in the same place.
- On numbers, a plain Aux turn moves in normal steps and *Fn* + turn in fine steps; the same
  goes for *Shift* and *Shift* + *Fn* in the *Shift* bank. Lists and switches
  move one option per detent.

OLED markers:

| Marker | Meaning |
|---|---|
| A little cap left of a row | An Aux encoder turns or clicks this row, bound by you or by auto-map. One pip is *Aux 1*, two pips *Aux 2*, three *Aux 3*. |
| A bar under the cap | It's the *Shift* bank: hold *Shift* while you turn or click that encoder. |
| Bottom left of the screen | One cap per Aux encoder with what it does on this page: the turn label, and the click label with a `!` (the click sits above the turn when there are both). Hold *Shift* to see the *Shift* bank. Switch off `System > Controls > Auto Hints` or `Manual Hints` to drop the auto-mapped or your own hints there; the row caps stay. |
| `not active` toast | The binding still exists, but its target is hidden or inactive right now. |

## Sample browser

`..` goes up a folder, `[folder]` opens one, the other rows are samples, and
`(empty)` means there's nothing here. `(loading...)` shows for a moment while a
folder's list arrives. *Play* previews the highlighted sample,
and a little play triangle shows while the preview is sounding. Long names
scroll. The sampler's `Edit > S1: kick.wav >` row opens the browser in that
file's folder, with a little `▸` pointing at the file you have loaded.

## Status on the OLED

| Where | What it tells you |
|---|---|
| Top left | Where you are in the menu, in the area's color, with a line of the same color under it. Long paths lose their parents first (`../`), never the page you're on. On the main menu it names the layer you're playing, like `L3: raindrops`. |
| Top right, three bars | How hard the audio engine worked over the last second. One green bar is relaxed, two yellow bars are getting busy, three red bars mean you've reached *CPU Warn* (`System > Audio > Engine`). On the desktop it shows the simulator's own audio load. |
| Left of the bars | A green tick while a save happens. A red square for a few seconds when the audio engine missed a deadline (Capacity mode only). A red cross means saving keeps failing, usually a full card: your playing is fine, but the latest changes aren't on the card yet. Free up some space and save again. |
| Red `CLIP` before the icons | The output was too loud and got squashed flat at full scale. It stays two seconds after the last clipped bit, and the menu path steps aside for it. Turn down `System > Audio > Master Vol` or the instruments on the Mix page. |
| Caps left of a row, hints bottom left | The Aux encoders; see [the markers above](#aux-encoders-and-auto-map). |
| How a row reads | A value on the right (`Step Rate  1/8`) changes when you click and turn. `Beh.: life >` is picked from a list: click to open it. A plain `>` opens a page, and `!` does something right away. |
| `▸` in a list | The entry you have picked now. Lists open with the cursor right there. |
| Bars instead of numbers | `System > Display > Num Style` is on `bar`. Switch it to `numbers` if you'd rather read digits. |
| `May flicker/hang` toast | You turned `System > Display > Grid Bright` above 20. That can make the grid flicker and possibly hang; 20 or lower is what I tested as steady. It's your grid, so the full range is there anyway. See [troubleshooting](troubleshooting.md#hardware-and-on-screen-messages). |
| Letters look different | `System > Display > Main Font` and `Small Font` pick my redrawn glyphs (`Octessera`) or the original fonts (`Original`). |
| Watching one sound | `Signal` on an instrument, an FX bus or `Global FX` fills the screen with that sound while the transport plays. Click *Main* to flip between waveform, frequency bars and waterfall, and turn it to zoom. *Back* returns to the page you came from. |
| The performance view | *Back* on the main menu hands the whole screen to the master output (`System > Display > View on Back` turns that off). See [playing from the performance view](play.md#playing-from-the-performance-view). |
| A wiggly line on the home page | That's the master output, drawn live while the transport plays. `System > Display > Home Visual` swaps it for frequency bars (`spectrum`) or a scrolling `waterfall`, or turns it off. |
| Bottom right, red disc | A recording is running. It breathes once a second so you don't forget it's on. |
| Bottom right, icon | Play, pause or stop. It blinks yellow on beats and green on bar starts. |
| Bottom right, diamond | Lights for each event, stays bright while events keep coming, and fades out about half a second after the last one. |

Toasts cover the Aux hints for a moment and leave the recording disc, the
transport icon and the diamond alone.
