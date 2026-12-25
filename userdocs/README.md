# Octessera user manual

Octessera is a collection of small algorithmic musical world-bubbles. Each
layer runs its own little world (a Game of Life colony, a flock of boids, a
slow-growing crystal, a step sequencer you poke by hand), and you set them up,
nudge them, anchor them with a bit of sequencing and probability, and play
along. Instead of writing notes into a piano roll, you co-write with a
handful of tiny worlds that sometimes have opinions.

This page is the front door. Everything else is linked from here, and the
[glossary](#glossary) explains the words the other pages take for granted.

Not built one yet? The [desktop simulator](desktop-simulator.md) runs the
same native engine as the hardware. It needs no PCB, board, OLED or soldering
iron, so it's the cheapest way to find out whether you like this sort of
thing.

## 1. Get it running

Pick a Raspberry Pi Zero 2 W or an Orange Pi Zero 2W, then use the matching
board image and enclosure top. Both work; if you're buying a board, the
[build manual](hardware/assembly-manual.md#1-safety-and-board-choice) explains
why I'd go for the Orange.

- [Build and assembly manual](hardware/assembly-manual.md)
- [Quick build](hardware/quick-build.md): the one-page checklist if you've built kits before.
- [Safety and power](hardware/safety-and-power.md)
- [Flash and first boot](hardware/flash-and-first-boot.md): the matching
  image, flashing, first boot and Wi-Fi setup.
- [Enclosure](hardware/enclosure.md) and the optional
  [protective case](hardware/protective-case.md).

You do this once (ideally). After that it's an instrument.

**Next:** [make music](#2-make-music)

## 2. Make music

The shipped patch is wired up and ready. [Your first ten
minutes](first-ten-minutes.md) walks you through it: press Play, touch the
grid, wake the stars, ride the faders, change a sound and the tempo, then keep
it or throw it away and switch off.

Then, in roughly the order you'll want them:

- [Controls cheat sheet](controls-cheat-sheet.md): the buttons and combos on
  one page, with the [controls reference](controls-reference.md) for the fine
  print.
- [Behaviors](behaviors.md): about 50 worlds, the Looper and seeds.
- [Play pages](play.md): Mix, Faders, the performance view and Play FX.
- [Changing the sound](sound.md): instruments, factory sounds, the mixer, FX
  buses and Global FX, and a patch to try. Tempo sync lives here (Vibrato and the bus
  effects, where Phase Lock keeps the LFO effects and Vibrato on the beat) and in the
  [Play FX](play.md) tiles: look for the **Rate Mode**, **Time Mode** and
  similar Mode rows.
- [Saving your music](saving.md): patches, presets, the startup patch and
  Auto Save.
- [Link: going deeper](link.md): which tile changes become notes, scanning,
  pitches, Delay Stamps, trigger probability, the Arp, tempo, swing and LFOs.

**Something wrong?** Start with [troubleshooting](troubleshooting.md). Power
down before opening the case or moving wiring.

## 3. Going further

None of this is needed to make music. It's here for when you want to plug in
other gear, record, bring your own sounds or take the thing on stage.

- [MIDI](midi.md): knobs, keyboards and outboard gear.
- [USB roles](hardware/usb-roles.md): what the USB port does with a computer,
  a keyboard or MIDI gear.
- [Bluetooth keyboards and speakers](bluetooth.md).
- [Recording](recording.md): capture audio or audio plus video.
- [Samples](samples.md): adding your own WAVs and using the second SD card.
- [Performance and live shows](performance-and-live.md): how many voices a
  patch can hold, how quick it feels, and Live Show Mode.
- [Desktop simulator](desktop-simulator.md): download, launch, and where it
  keeps your files.

## 4. Looking after it

- [Updates](updates.md): Check, Apply and Rollback, and what each one keeps.
- [Data backup and restore](data-backup-restore.md): carry your music off the
  board before a reflash, and back on again.
- [Setup portal](hardware/setup-portal.md): change Wi-Fi, password, SSH or
  hostname later.

## Reference

### Printables and on-instrument help

- **Printable sheets:** [Quick reference (PDF)](print/quick-reference.pdf),
  [Tile-to-audio flowchart](print/tile-to-audio-flow.svg) (the detailed one; the
  [simple one](print/flow-simple.svg) is on the cheat sheet). The
  [controls cheat sheet](controls-cheat-sheet.md) also prints fine.
- **On the instrument:** `System > Basic Help` shows the core shortcuts, and
  *Shift* + *Fn* + click *Main* opens help for whatever row is highlighted.

### Glossary

| Word | What it means here |
|---|---|
| Patch | Everything that makes the music right now: layers, Link, instruments, effects and Aux bindings. Device settings (display, MIDI, USB, audio) aren't part of it. |
| Preset | A patch saved under a name in `System > Presets`. An instrument preset (`Preset` on a Synth, FM or Plucked) only swaps that one sound. |
| Behavior | The rules a layer runs, picked under `Build > Lx > Beh.`: `life`, `bounce`, `sequencer` and about 50 more. Each one makes its layer a little world of its own. |
| Layer | One of eight little worlds, L1 to L8, each with its own behavior and its own Link settings. *Fn* + the left grid column picks one. |
| Link | The menu that turns a layer's tile changes into notes: which instrument they go to, at what pitch, and what a tile's position steers. |
| Scanning | A playhead line that sweeps a layer's grid at its Scan Unit rate and plays the lit tiles it crosses. Set up under `Link > Lx > Scanning`. |
| Trigger Gate | A layer's trigger mode: `100%` lets every trigger through, `0%` blocks them, and `custom` rolls the dice per tile from a painted map. Set under `Link > Lx > Trigger Prob.` or live on the Trigger Gate Play page. Your live presses always get through. |
| Slot | A numbered place for something: instrument slots I1 to I8, three effect slots per FX bus, eight sample slots per Sampler. |
| Main, Aux | *Main* is the big knob that moves through menus. *Aux 1* to *3* are the three smaller ones; each turn and click does whatever is bound to it on that page. |
| Bus | One of four shared FX chains (B1 to B4). Any instrument routed to it goes through its three slots. |
| Duck | An effect that turns its bus down whenever another sound gets loud: the pumping trick. |
| Gate | The Duck's opposite: an effect that lets its bus through only while another sound is loud. Not the same as an instrument's **Gate**, which is its note length, or the Trigger Gate. |
| Vocoder | The robot voice: an effect that makes the notes on its bus speak with another sound's voice. |
| Stamp | Something written onto one tile that the tile then always uses: a Drum voice or Sampler sample, a MIDI Drum note, a Note stamp (Tile Note), or one of the four Delay Stamps. |
| Toast | A short message that pops up on the screen for a moment. |
| Detent | One click of a knob as you turn it. |
