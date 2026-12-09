# Octessera user manual

Octessera is a collection of small algorithmic musical world-bubbles. Each
layer runs its own little system (a Game of Life colony, a flock of boids, a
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
- [Behaviors and Play pages](behaviors-and-play.md): about 50 worlds and the
  performance pages.
- [Changing the sound](sound.md): instruments, factory sounds, the mixer, FX
  buses and Global FX, and a patch to try.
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

### Contents

- **Get it running:** [Assembly manual](hardware/assembly-manual.md),
  [Quick build](hardware/quick-build.md),
  [Safety and power](hardware/safety-and-power.md),
  [Flash and first boot](hardware/flash-and-first-boot.md),
  [Enclosure](hardware/enclosure.md),
  [Protective case (optional)](hardware/protective-case.md).
- **Make music:** [First ten minutes](first-ten-minutes.md),
  [Controls cheat sheet](controls-cheat-sheet.md),
  [Controls reference](controls-reference.md),
  [Behaviors and Play pages](behaviors-and-play.md),
  [Changing the sound](sound.md), [Saving your music](saving.md),
  [Link: going deeper](link.md), [Troubleshooting](troubleshooting.md).
- **Going further:** [MIDI](midi.md), [USB roles](hardware/usb-roles.md),
  [Bluetooth keyboards and speakers](bluetooth.md), [Recording](recording.md),
  [Samples](samples.md),
  [Performance and live shows](performance-and-live.md),
  [Desktop simulator](desktop-simulator.md).
- **Looking after it:** [Updates](updates.md),
  [Data backup and restore](data-backup-restore.md),
  [Setup portal](hardware/setup-portal.md).
- **Printable sheets:** [Quick reference (PDF)](print/quick-reference.pdf),
  [Tile-to-audio flowchart](print/tile-to-audio-flow.svg). The
  [controls cheat sheet](controls-cheat-sheet.md) also prints fine.
- **On the instrument:** `System > Basic Help` shows the core shortcuts, and
  *Shift* + *Fn* + click *Main* opens help for whatever row is highlighted.

### Glossary

| Word | What it means here |
|---|---|
| Patch | Everything that makes the music right now: layers, Link, instruments, effects and Aux bindings. Device settings (display, MIDI, USB, audio) aren't part of it, except three System rows that travel with the patch: `Audio > Polyphony` and `Controls > Vel Scale` and `Vel Curve`. |
| Preset | A patch saved under a name in `System > Presets`. An instrument preset (`Preset` on a Synth, FM or Plucked) only swaps that one sound. |
| Layer | One of eight little worlds, L1 to L8, each with its own behavior and its own Link settings. *Fn* + the left grid column picks one. |
| Slot | A numbered place for something: instrument slots I1 to I8, three effect slots per FX bus, eight sample slots per Sampler. |
| Main, Aux | *Main* is the big knob that moves through menus. *Aux 1* to *3* are the three smaller ones; each turn and click does whatever is bound to it on that page. |
| Bus | One of four shared FX chains (B1 to B4). Any instrument routed to it goes through its three slots. |
| Duck | An effect that turns its bus down whenever another sound gets loud: the pumping trick. |
| Stamp | Something written onto one tile that the tile then always uses: a Drum voice or Sampler sample, a MIDI Drum note, a Note stamp (Tile Note and Tile Level), or one of the four Delay Stamps. |
| Toast | A short message that pops up on the screen for a moment. |
| Detent | One click of a knob as you turn it. |
