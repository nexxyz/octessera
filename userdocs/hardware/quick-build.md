# Quick build

The whole build on one page, for people who have built a few kits. Through-hole
only, no surface-mount parts. Allow about two hours at the bench, plus printing.

First kit? The [assembly manual](assembly-manual.md) walks through the same
build one step at a time. Links below lead to the matching step there.

## Board and parts

- [Board](assembly-manual.md#1-safety-and-board-choice): Raspberry Pi Zero 2 W
  or Orange Pi Zero 2W. Buying new, get the Orange. Each needs its own image
  and its own enclosure top.
- Parts, printed parts and tools: full list in the manual. Some modules ship
  with their own headers; count before ordering. Print a test piece first; the
  enclosure fits are snug on purpose. You'll want a keyswitch puller.
- Cost: roughly €200–300 (about US$230–350) for parts before shipping,
  depending on where you buy, which board you pick and what you already have.

## Safety, short form

- [Safety and power](safety-and-power.md): read it once before you start.
- Power only through the USB-C breakout, from a dedicated regulated 5V/4A
  supply. Never the compute board's own power connector, never two supplies.
- Compute board USB data port: plug it in only once the instrument is on;
  ideally unplug it before a shutdown or power cycle. On the Orange, a computer
  goes only in the right port, the one with two dots.
- Solder unplugged. Ground yourself and hold bare boards by the edges. Power
  down before moving wiring, reseating a module or opening the case.
- `D1` and `C1` are polarized, and every module, the NeoKey and the NeoTrellis
  cable can go in backwards. See the next section.
- Both microSD cards out before enclosing or opening the case.
- Don't force a module, connector, top, pin, switch or screw.
- Unplug and stop if the OLED is blank, flickering or unstable, power browns
  out or reboots, anything gets unexpectedly hot, something back-feeds, you're
  unsure of a connection or orientation, or the top won't sit flat.

## Orientation and polarity

- [Compass directions](assembly-manual.md#which-way-is-north), controls up:
  west is power, audio and the boot SD; east is the grid; north is SD2; south
  is HDMI and the compute board's USB.
- [`D1`](assembly-manual.md#main-pcb) (`SA5.0A`): band on the square `K` pad
  (`+5V`), unbanded end on the round pad (`GND`). Backwards is a near-short
  across the rail.
- `C1` (`470uF`): stripe (with − signs) is the negative lead, into the round
  pad on the shaded half of the outline; long leg (+) into the square pad by
  the printed `+`. The meter can't catch a reversed `C1`.
- Module headers: pins point **into** the main PCB sockets with the module on
  its standoffs.
- Every module's pin labels match the labels printed next to its socket. The
  compute board's ports face south and its microSD is at the west end (pin 1,
  square pad, west). A reversed module can die at power-on.
- `J1`: right-angle pins point east; check the connector marking on the PCB.
- Check orientation before power: the NeoKey's `INT` pin must be on the south
  side; it plugs in backwards easily. On the grid cable, `INT` is the southmost
  pin at both ends, on `J1` and on the grid's header, so the five leads run
  straight across without crossing.
- NeoTrellis cable: match `INT`, `VIN`, `GND`, `SCL`, `SDA` by label at both
  ends. Don't trust cable colors.

## Solder the main PCB

1. [Main PCB](assembly-manual.md#main-pcb): encoders into `SW1` to `SW4`.
2. Low-profile sockets: compute board, OLED, DAC, USB-C breakout, NeoKey.
3. 1x5 right-angle header at `J1`, pins pointing east.
4. `D1`, band to `K`.
5. `C1`, stripe over the shaded half, long leg in the square `+` pad.

## Solder the grid

1. [NeoTrellis](assembly-manual.md#neotrellis-grid): the printed
   enclosure bottom is the jig (its inserts go in the top). Lay the four boards
   **face-down** on the eight tall east pillars. Positions from here are seen
   from the bottom.
2. All four boards face the same way: "Adafruit NeoTrellis 4x4" reads upright
   on each, and the edge pads line up label for label, `SDA` to `SDA` through
   `INT` to `INT`. A board turned 180° has its pads out of line and in
   reverse order (`VIN` would meet `SCL`). In the finished instrument the grid
   is turned over and the text no longer reads upright; that's fine. Then hold
   the boards down with the eight NeoTrellis top pins.
3. Bridge the five pads along each shared edge with short wires or the bare
   pins from a pin bar. Keep the iron off the printed pillars and top pins;
   PLA softens well below soldering heat. Work on the bridges between the
   pillars, not beside them. Boards flat and level.
4. 5 straight header pins at the top end of the right-hand edge of the
   top-right board (seen from the bottom), pins pointing out to the right,
   flat along the board, as in the manual photo. `INT` at the bottom end: the
   J1 connection.
5. NeoTrellis address jumpers, seen from the bottom: upper left A0 (`0x2F`),
   upper right none (`0x2E`), lower left A0 + A1 (`0x31`), lower right A1
   (`0x30`). Each closed jumper is one solid blob.
6. Hold the board down beside each top pin while you pull it out. Lift the
   grid with both hands flat under opposite sides so it spans both seams,
   turn it over like a page of a book, left to right, and lay it on a folded
   towel. The board that was top-right is now upper-left.

## Solder the NeoKey and headers

1. [NeoKey](assembly-manual.md#neokey-and-module-headers): close A0, A1, A2 and
   A3 (`0x3F`), before its headers. The OLED and DAC need no jumpers or solder
   bridges.
2. Male headers on the compute board and every module. Check compute board
   pins 1, 2, 4 and 6 for bridges: 4 to 6 is a dead short, and 1 to 2 puts
   5 V on 3.3 V, which the meter can't see. Don't plug them in yet.

## Open assembly and flash

1. [Diode check](assembly-manual.md#4-open-assembly), nothing plugged in: red
   on `D1`'s `K` pad, black on its round pad. `OL` or a climbing reading is
   right; near zero is a short; 0.5 to 0.8 V means `D1` is backwards. Then
   look at `C1` once more.
2. Plug in the compute board, OLED, DAC, USB-C breakout and NeoKey, every pin
   inside its socket. Check the labels (names on the module may be shortened)
   and the compute board orientation.
3. Wire `J1` to the upper-left NeoTrellis header (play surface) by label.
   Check `INT` south at both ends.
4. Repeat the diode check with everything plugged in and cabled. Climbing,
   then settling below `OL` is normal; the 0.5 to 0.8 V rule is for step 1
   only. Staying near zero (under about 0.05 V) is a short: unplug modules and
   the cable one at a time to find the bridge, and fix it unpowered.
5. Orange antenna (optional): connect now; fix it with non-conductive tape on a
   free PCB area, clear of pads and contacts, unpinched.
6. Audio to the DAC output.
7. [Flash and first boot](flash-and-first-boot.md) with the case open.
8. Hardware Test: click *Main* past the tile and key steps. Encoders turn and
   click, the OLED is readable, the cable looks seated (if anything needs
   pushing, shut down and unplug first). No `HARDWARE FAULT`, and the four
   NeoKey LEDs light magenta, green, blue and white. Test the grid or synth
   audio early if it's safe; the keys always wait for the top. Switches stay
   out.

## Enclosure

1. [Heat-set](assembly-manual.md#6-enclosure) 8 M3 inserts into the empty top
   from underneath; let it cool. Dry fit: screw the empty top to the empty
   bottom once (every screw bites and its head pulls down flat into its
   counterbore), then take it apart.
2. Shut down (`System > Shutdown`, wait for the screen to go dark). Unplug
   power, audio and USB. Leave the grid cable on the grid; unplug it only at
   `J1` if needed.
3. **Pull both microSD cards.** Orange antenna: peel the tape, lift the plug
   straight off.
4. Unplug the modules, easing each straight up a little at each end in turn.
5. Main PCB on the smaller west pillars, mounting holes over the pillar holes.
6. NeoTrellis on the taller east pillars; cable back on `J1` by label if you
   took it off. Fix with 8 top pins.
7. Silicone keypads on, flat.
8. Standoffs pin end down through the PCB into the pillars: 8 x 9.5mm ones
   under the OLED and DAC, 10 x 10mm under the compute board, USB-C breakout
   and NeoKey.
9. Modules on the standoffs. Orientation check again: labels match, compute
   board microSD west and ports south, NeoKey `INT` south, `J1` labels read.
10. Remaining 18 top pins, pressing only on the pin head, never on the OLED
    glass. Everything flat and fully seated.
11. Orange antenna: plug back in, tape down (non-conductive, clear of pads,
    unpinched).
12. Top on, west first, then east. No force.
13. Hold both halves together, turn over onto a folded towel, 8 x M3x8 screws
    from underneath, gently. Feet optional.
14. Encoder caps (friction fit): the larger Main cap on `SW1`, Aux 1, 2 and 3
    on `SW2`, `SW3` and `SW4`.
15. MX switches: pins straight, square, press straight down on the body until
    flat against the top. If one resists, pull it and check the pins. Keycaps
    on while holding the switch down; north to south: *Back*, *Play*, *Shift*,
    *Fn*.

## Final check

1. [Boot card back in](assembly-manual.md#7-final-check) (and SD2 if used),
   audio plugged in, power via the enclosure's USB-C opening.
2. Hardware Test again: the tiles step reaches `Seen 64/64`, all four keys show
   `ok`, and the test tone sounds from the DAC (`No internal synth`: start a
   synth and listen instead).
3. A key not `ok`: shut down, unplug, pull that switch, check its pins, refit.
   Open the case only if it still fails. Missing tiles or no tone: shut down,
   unplug and open up rather than pressing harder.
4. Boot SD, SD2, audio, USB-C power and video openings all reachable.

Stuck? See [common
mistakes](assembly-manual.md#common-mistakes-and-how-to-spot-them) and
[troubleshooting](../troubleshooting.md). If it all works, go and [make some
noise](../first-ten-minutes.md).

## Opening it again

1. [Shut down and unplug](assembly-manual.md#opening-it-again), then both
   microSD cards out.
2. Keycaps off, then switches out with a puller. Encoder caps off.
3. Turn it over onto a towel, eight screws out.
4. Hold both halves together, turn it back over, lift the top straight up.
5. Orange antenna plug off before the compute board comes out.
