# Safety and power

How to power the instrument without cooking a board. Read this before you
first power it, before you plug a computer or USB device into it, and before you
close the case. It's short, and it's the one page I'd rather you didn't skim.

Octessera is a hobby build on an open PCB. Nothing here is dangerous mains
work, but a reversed part or a second power source can still ruin a board.

## Power input

- **Power the instrument only through the enclosure's USB-C power opening.**
  That port is the USB-C breakout on the main PCB, and it feeds the shared
  `+5V` rail for the compute board, OLED, NeoKey, NeoTrellis grid and DAC.
- **Use a dedicated, regulated 5V/4A supply** of the kind made for Raspberry
  Pi 4-class boards. A GeeekPi 20W 5V/4A supply is a known-good example.
- **Do not plug a power supply into the compute board's own power connector.**
  On the Raspberry Pi, the micro-USB power connector is covered by the
  enclosure and is not an input for this build.
- **Never connect two power supplies at once,** and never rely on a cable or
  adapter to stop power flowing backwards (back-feed). The one known exception
  is a computer on the compute board's own USB data port, handled by the
  habits in [USB data](#usb-data).
- **Switch off with `System > Shutdown`,** and wait for the screen to go dark
  before you pull the power, so nothing gets cut off mid-save. The "Shutting
  down" screen stays lit until the disk is finished, so dark really does mean
  done.

`D1` soaks up short voltage spikes on the `+5V` rail. It does not isolate a USB
port or block reverse current.

## Stop conditions

Unplug the power and stop if:

- the OLED is blank, flickering or unstable;
- power is unstable, a board browns out or reboots, or any board or the
  breakout gets unexpectedly hot;
- something back-feeds power you didn't expect: the instrument stays lit while
  switched off, or a hub or anything other than a computer on the data port
  powers it;
- you are not sure about a connection or a connector's orientation; or
- the enclosure does not sit flat without force.

Carry on once you understand what went wrong.
[Troubleshooting](../troubleshooting.md) can help with that.

## Polarity

Two parts on the main PCB only go in one way round:

| Part | Correct orientation | If it is reversed |
|---|---|---|
| `C1`, `470uF` capacitor | The capacitor's stripe (with − signs) marks its negative lead: it goes into the round pad, on the shaded half of the `C1` outline. The longer lead (+) goes into the square pad beside the printed `+`. | An electrolytic capacitor fitted backwards can overheat, bulge or vent. |
| `D1`, `SA5.0A` TVS diode | Banded end on the square `K` pad (`+5V`), unbanded end on the round pad (`GND`). | The diode conducts straight across the rail, so the supply sees something close to a short. |

The NeoKey and the NeoTrellis cable are the other classic trap: both are easy
to plug in backwards. Before power, check that `INT` is on the [south
side](assembly-manual.md#which-way-is-north) and that each of the five
NeoTrellis leads lands on the matching label at both ends. The [pin and bus
reference](../../hardware/docs/pinout-and-connections.md) has all the wiring.

## Static, heat and hands

- Touch something grounded before handling the bare boards, and hold them by
  their edges. Static is invisible and the modules do not forgive it.
- Do all soldering with the instrument unplugged. A hot iron near a live rail is
  how small mistakes become expensive ones.
- Power down and unplug before moving wiring, reseating a module, or opening the
  case.

## USB data

USB data cables are optional. The compute board's own USB data port (the
Raspberry's micro-USB data port, or the Orange's USB0, the right one with two dots)
carries data, not the instrument's power. When you use it:

- **Plug it in only once the instrument is already on.**
- **Ideally, unplug it before a full shutdown or a power cycle.**

Why? On both boards that data port also lets the computer's power into the board
(back-feed). It isn't intentional, but neither board leaves a real way around
it. A computer plugged into a switched-off board half-powers it, so it can hang
on the way up, and a power cycle with the computer still attached may not fully
reset the board.

**On the Orange Pi:** the two USB-C openings behave differently. Plug a
computer only into the right one, with two dots. The left one, with one dot, is
for MIDI gear and USB keyboards; a computer there leaves both ends trying to
supply power, and the cable can get hot. If a cable gets warm or the instrument
switches off when you plug it in, unplug it and bin that cable.

[USB roles](usb-roles.md) has the right setting, port, cable and adapter for each
board.

## microSD cards and the enclosure

- Take the compute board's boot microSD card and the OLED microSD card out
  before fitting the boards into the enclosure or taking the case apart. They
  stick out, catch on the case and snap.
- Do not force a module, connector, top, pin or screw. If something resists,
  stop and find out what it is touching.
