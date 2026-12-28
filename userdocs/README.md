# Octessera user manual

Octessera is a collection of small musical worlds. Each layer runs one of its
own: a Game of Life colony, a flock of boids, a slow-growing crystal, a step
sequencer you poke by hand. You set them up, nudge them and play along. Instead
of writing notes into a piano roll, you co-write with a handful of tiny worlds
that sometimes have opinions.

## Start here

- **Just curious?** The [desktop simulator](desktop-simulator.md) is Octessera
  on your computer, no soldering iron needed.
- **Want to build one?** Go to [Build your own](#build-your-own).
- **Got one running?** Spend [your first ten minutes](first-ten-minutes.md)
  with it. That works in the simulator too.

If a word stops you, the [glossary](#glossary) is at the bottom of this page.
If something isn't working, try [troubleshooting](troubleshooting.md).

## How it fits together

![The layer model: a behavior changes the tiles, a scan head can read them, Link turns that into notes, Shape turns notes into sound, and Play controls it all](print/layer-model.svg)

- **Build** is where a behavior lives on its 8x8 tiles. It moves at its **Step
  Rate** and does its own thing. It has never heard of a note.
- **Link** turns tiles into notes. Either you hear the behavior's own changes as
  they happen, or a scan head walks over the grid at its **Scan Unit** and plays
  the tiles it finds.
- **Shape** makes the sound.
- **Play** is your remote control while it all runs.

Build and Link together are a **layer**, and you have eight of them.

The behavior and the scan head never push each other around, and that's where
the fun starts. Let a Life take one step a bar while the head reads a column
every 1/8, and you hear each generation for exactly one bar.

## Make music

Once you've had your first ten minutes, roughly in the order you'll want them:

- [Controls cheat sheet](controls-cheat-sheet.md): the buttons and combos to
  keep beside you while you learn.
- [Behaviors](behaviors.md): about 50 worlds to choose from, and the Looper for
  recording your own playing.
- [Play pages](play.md): mix, ride faders and throw in effects while it all
  runs.
- [Saving your music](saving.md): keep what you like, and get back what you had.
- [Changing the sound](sound.md): instruments, factory sounds, the mixer and
  effects.
- [Link: going deeper](link.md): decide which tiles become notes, at what pitch
  and how often. Tempo, swing, the Arp and LFOs are here too.

## Build your own

You need a Raspberry Pi Zero 2 W or an Orange Pi Zero 2W. Both work; the
[build manual](hardware/assembly-manual.md#1-safety-and-board-choice) explains
why I'd go for the Orange.

1. [Safety and power](hardware/safety-and-power.md): a short read before you
   plug anything in.
2. [Build and assembly manual](hardware/assembly-manual.md): every step, from
   the parts list to the final check. Built kits before? The [quick
   build](hardware/quick-build.md) is the short version.
3. [Flash and first boot](hardware/flash-and-first-boot.md): put the software
   on a card, start it up and set up Wi-Fi.
4. [Enclosure](hardware/enclosure.md): print it a home, and a [protective
   case](hardware/protective-case.md) if it's going to travel.

Whenever you open the case or move wiring, power down first.

You do this once (ideally). After that it's an instrument.

## Connect, record and perform

None of this is needed to make music. It's here for when you want more.

- [Recording](recording.md): capture what you play, as audio or with video.
- [Samples](samples.md): bring your own sounds.
- [MIDI](midi.md): play Octessera from a keyboard or knobs, or let it play your
  other gear.
- [Bluetooth keyboards and speakers](bluetooth.md): for when you've run out of
  cables.
- [USB roles](hardware/usb-roles.md): what the instrument's USB port does with
  a computer, a keyboard or MIDI gear.
- [Performance and live shows](performance-and-live.md): how much a patch can
  hold, and how to get ready for an audience.

## Look after it

- [Updates](updates.md): get a new version, or go back to the last one.
- [Data backup and restore](data-backup-restore.md): get your music off the
  board before you reflash it, and back on again.
- [Setup portal](hardware/setup-portal.md): change the Wi-Fi, password, SSH or
  hostname later.

## Look something up

- [Controls reference](controls-reference.md): every mark on the screen, the
  Aux encoders and the computer keyboard map.
- [Quick reference (PDF)](print/quick-reference.pdf): the controls on paper.
- [Tile-to-audio flowchart](print/tile-to-audio-flow.svg): the whole path from
  a tile to your ears, or the [simple version](print/flow-simple.svg).
- On the instrument, `System > Basic Help` shows the core shortcuts, and
  *Shift* + *Fn* + click *Main* explains whichever menu row is highlighted.

### Glossary

| Word | What it means here |
|---|---|
| Tile | One square of the 8x8 grid. |
| Layer | One of eight little worlds, L1 to L8, each with its own behavior and its own Link settings. *Fn* + the left grid column picks one. |
| Behavior | The rules a layer runs, picked under `Build > Lx > Beh.`: `life`, `bounce`, `sequencer` and about 50 more. Each one makes its layer a little world of its own. |
| Patch | Everything that makes the music right now: layers, Link, instruments, effects and Aux bindings. Device settings (display, MIDI, USB, audio) aren't part of it. |
| Preset | A patch saved under a name in `System > Presets`. An instrument preset (`Preset` on a Synth, FM or Plucked) only swaps that one sound. |
| Link | The menu that turns a layer's tile changes into notes: which instrument they go to, at what pitch, and what a tile's position steers. |
| Scanning | A playhead line that sweeps a layer's grid at its Scan Unit rate and plays the lit tiles it crosses. Set up under `Link > Lx > Scanning`. |
| Trigger Gate | A layer's trigger mode: `100%` lets every trigger through, `0%` blocks them, and `custom` rolls the dice tile by tile, with odds you paint on the grid. Set under `Link > Lx > Trigger Prob.` or live on the Trigger Gate Play page. Your live presses always get through. |
| Slot | A numbered place for something: instrument slots I1 to I8, three effect slots per FX bus, eight sample slots per Sampler. |
| Main, Aux | *Main* is the big knob that moves through menus. *Aux 1* to *3* are the three smaller ones; each turn and click does whatever is bound to it on that page. |
| Bus | One of four shared FX chains (B1 to B4). Any instrument routed to it goes through its three slots. |
| Duck | An effect that turns its bus down whenever another sound gets loud: the pumping trick. |
| Gate | The Duck's opposite: an effect that lets its bus through only while another sound is loud. Not the same as an instrument's **Gate**, which is its note length, or the Trigger Gate. |
| Vocoder | The robot voice: an effect that makes the notes on its bus speak with another sound's voice. |
| Stamp | Something written onto one tile that the tile then always uses: a Drum voice or Sampler sample, a MIDI Drum note, a Note stamp (Tile Note), or one of the four Delay Stamps. |
| Toast | A short message that pops up on the screen for a moment. |
| Detent | One click of a knob as you turn it. |
