# Octessera hardware assembly manual

Built a few kits before? The [quick build](quick-build.md) is a one-page
checklist of the same build.

Welcome to the workbench. By the end of this manual you will have a little box
of algorithmic musical worlds: an 8x8 light-up grid, four keys, four knobs, a
tiny OLED and a DAC, all driven by a Raspberry Pi Zero 2 W or an Orange Pi Zero
2W.

This is the step-by-step version. Every step is one action, and most steps end
with a **Check:** line saying what you should see before you move on. If this is your first instrument, good:
that's who it's written for.

**Time and difficulty:** through-hole soldering only, no surface-mount parts,
so a patient first-timer can do it. At the bench it takes about two hours if
you've built kits before, about four if you're new to this, plus the printer
time for the enclosure.

The build goes in this order, and the order matters:

1. [Pick a board and read the safety page](#1-safety-and-board-choice).
2. [Gather the parts and tools](#2-parts-and-tools).
3. [Solder the PCB, the grid and the NeoKey](#3-soldering).
4. [Put it together on the bench, case still open](#4-open-assembly).
5. [Flash the card and boot it while everything is still reachable](#5-flash-and-setup).
6. [Close it up in the enclosure](#6-enclosure).
7. [Do the final check](#7-final-check).

Keep the assembly open until [flash and first boot](flash-and-first-boot.md) has
passed. Finding a cold solder joint is much more fun before eight screws and a
lid are in the way.

## Which way is north

This manual and the [enclosure](enclosure.md) page give directions as compass
points. Look down on the instrument, controls up, with the screen and knobs on
your left and the grid on your right:

- **West** is the left end: USB-C power, the audio jack and the boot microSD.
- **East** is the right end: the grid.
- **North** is the long side away from you: the OLED's microSD (SD2).
- **South** is the long side nearest you: HDMI and the compute board's USB.

## 1. Safety and board choice

1. Choose one compute board before ordering parts:
   - Raspberry Pi Zero 2 W
   - Orange Pi Zero 2W

   **Which one?** If you already have a Raspberry Pi Zero 2 W lying around, use
   it. If you're buying one, I'd get the Orange Pi Zero 2W. Both are fully
   supported, but the Orange is easier to find and, at the time of writing,
   cheaper. The Raspberry also has a few silicon bugs and known quirks, such as
   how its I2C controller handles the button and LED boards. Octessera works
   around most of them, but not every last one: very rarely, after days or
   weeks of running without a break, the grid and keys stop answering until you
   unplug the power. So if I had to pick one board to recommend, it's the
   Orange.

2. Note what your choice changes. Everything else is shared, except two things:
   each board needs **its own image** (see [flash and first
   boot](flash-and-first-boot.md)) and **its own matching enclosure top** (see
   [enclosure](enclosure.md)).

3. Read [safety and power](safety-and-power.md) before you handle power, a host
   cable or the enclosure. It's short. The five rules for the bench:
   - Power comes in **only** through the USB-C breakout, from a dedicated,
     regulated 5V/4A supply. Never into the compute board's own power
     connector, and never two supplies at once.
   - `C1` and `D1` only go one way ([why](safety-and-power.md#polarity)).
   - The NeoKey and the NeoTrellis cable are easy to plug in backwards: `INT`
     goes on the [south](#which-way-is-north) side, and each lead lands on its
     matching label.
   - Solder unplugged, touch something grounded and hold bare boards by the
     edges, and power down before you move anything.
   - Both microSD cards come out before the boards go into the enclosure, or
     before you take it apart.

## 2. Parts and tools

Expect roughly €200–300 (about US$230–350) for parts, depending on where you
buy, which compute board you pick and what you already have. That's a rough
guide from current list prices, before shipping. Compute board prices have
moved a lot lately, so check them before you order.

### PCB and electronics

| Qty | Item | Part | Notes |
|---:|---|---|---|
| 1 | Custom PCB | Fabricate from [`../../hardware/pcb/gerber/gerber.zip`](../../hardware/pcb/gerber/gerber.zip) | Order it as a two-layer, 1.6 mm FR4 PCB; any finish works, HASL is fine. |
| 4 | NeoTrellis 4x4 driver PCB | [Adafruit `3954`](https://www.adafruit.com/product/3954), Mouser `485-3954` | Four of them make the 8x8 grid. |
| 4 | Silicone 4x4 keypad | [Adafruit `1611`](https://www.adafruit.com/product/1611), Mouser `485-1611` | One per NeoTrellis board. |
| 1 | NeoKey 1x4 QT | [Adafruit `4980`](https://www.adafruit.com/product/4980), Mouser `485-4980` | Holds the four Cherry MX keys. |
| 1 | Compute board | [Raspberry Pi Zero 2 W](https://www.raspberrypi.com/products/raspberry-pi-zero-2-w/) or [Orange Pi Zero 2W](http://www.orangepi.org/html/hardWare/computerAndMicrocontrollers/details/Orange-Pi-Zero-2W.html) | Choose one; buying new, I'd [pick the Orange](#1-safety-and-board-choice). The Orange comes with several memory sizes; mine is the 2 GB one. |
| 1 | Wi-Fi antenna (Orange Pi only, optional) | Orange Pi Zero 2W-compatible antenna | Connect it at open assembly; tape it down again after the modules are back in the case, before the top goes on. Fix it with non-conductive tape on a free PCB area where it cannot cover pads, touch exposed contacts, get pinched or strain its connector. |
| 1 | SSD1351 OLED breakout with microSD holder | [Adafruit `1431`](https://www.adafruit.com/product/1431), Mouser `485-1431` | SPI display. Its microSD slot is the optional second card (SD2). |
| 1 | PCM5102 I2S DAC | [Adafruit `6250`](https://www.adafruit.com/product/6250), Mouser `485-6250` | The 3.5mm line/headphone output. |
| 1 | USB-C power breakout | [Adafruit `4090`](https://www.adafruit.com/product/4090), Mouser `485-4090` | The instrument's only power input. |
| 4 | Rotary encoder with push switch | [RS `781-6811`](https://at.rs-online.com/web/p/mechanische-drehgeber/7816811), Bourns `PEC12R-4225F-S0024` | Fitted at `SW1` to `SW4`. |
| 1 | Polarized capacitor | [`470uF`, 16V, radial, about 8x12mm](https://de.aliexpress.com/item/1005010415990713.html) | `C1`, footprint `CP_Radial_D8.0mm_P3.50mm`. Any 470uF polarized radial capacitor with 3.5mm lead pitch and a rating above 5V will do. |
| 1 | 5V TVS diode | `SA5.0A`, axial DO-15 | `D1`, footprint `Diode_THT:D_DO-15_P10.16mm_Horizontal`. Required. |
| 1 | 1x5 right-angle male header, 2.54mm pitch | Any standard breakaway right-angle header | `J1`, the NeoTrellis connector. |
| 1 | 5-wire female-to-female Dupont cable, about 10cm | Any 2.54mm female-to-female jumper set | Five adjacent leads for the NeoTrellis array. |
| 25 pins | Straight male header, 2.54mm pitch | Any standard breakaway header strip | 20 bare pins pulled from the strip (or short pieces of wire) bridge the five pads along each shared edge of the four NeoTrellis boards; 5 pins, left on their plastic bar, make the connection point on the upper-left board (seen from the play surface). |
| 85 pins | Straight male header, 2.54mm pitch, for the modules | Any standard breakaway header strip | Soldered to the compute board and each module so they plug into the sockets below: 2x20 for the compute board, 1x11 for the OLED, 1x8 plus 1x6 for the DAC, 1x8 for the power breakout and two 1x6 for the NeoKey. Some modules ship with their own headers (the DAC and NeoKey do); count what you have before ordering. |
| 85 pins | Low-profile female header/socket strips, 2.54mm pitch | [Round-pin socket strip](https://de.aliexpress.com/item/1005006673257121.html) or [round-pin socket strip](https://de.aliexpress.com/item/4001122376295.html) | Cut to length, as the PCB footprints count them: 2x20 for the compute board, 1x11 for the OLED, 1x8 plus 1x6 for the DAC, 1x8 for the power breakout and two 1x6 for the NeoKey. Check the socket height before ordering. |
| 4 | Cherry MX-compatible key switches | [Cherry MX Black](https://www.amazon.de/-/en/CHERRY-Mechanical-Keyboard-Switches-without/dp/B0CBS4HJJR?th=1) or any MX-compatible switch | Fitted through the enclosure top into the NeoKey, after the case is closed. |
| 1 | MicroSD card for the compute board | 16GB or larger recommended | Holds the board image. Raspberry and Orange images are different. |
| 1 | USB-C power supply | Dedicated regulated 5V/4A supply for Raspberry Pi 4-class boards | A GeeekPi 20W 5V/4A supply works. Connect it only to the USB-C breakout. |
| 1 | USB data cable and adapter (optional) | Depends on what you want to connect | Read [USB roles](usb-roles.md) first. |
| 1 | Headphones, speaker or mixer | 3.5mm audio cable | So you can hear what the worlds are up to. |

### 3D-printed and mechanical parts

The enclosure is held together by printed standoffs and push-in top pins, plus
eight heat-set inserts and screws that join the two shells. The fits are snug
on purpose, so calibrate your printer or print a test piece before committing
to the full set.

The STEP, STL, single-material 3MF and multicolor 3MF folders each hold the
same complete 18-part set. The multicolor set is 12 two-material designs plus
six one-material support pieces. The set also contains the [protective
case](protective-case.md) and two friction-insert parts
(`friction_insert_expanding_plug_flat_sides`,
`friction_insert_spreading_pin_headed`); this manual uses heat-set inserts
instead and does not need them.

| Qty | Item | File/spec | Notes |
|---:|---|---|---|
| 1 | Enclosure top | Board-specific `../../hardware/enclosure/stl/case_top_two_level_cadquery_<board>.stl`, the matching single-material `../../hardware/enclosure/3mf-single-material/case_top_two_level_cadquery_<board>.3mf`, or the branded multicolor `../../hardware/enclosure/3mf-multicolor/case_top_two_level_<board>_multicolor.3mf` | `<board>` is `raspberry-pi-zero-2w` or `orange-pi-zero-2w`. Check the fit against your actual board before the final print. |
| 1 | Enclosure bottom | `../../hardware/enclosure/stl/case_bottom_plate_cadquery.stl` | Bottom plate with guide walls and screw holes. |
| 1 | Main encoder knob | `../../hardware/enclosure/stl/encoder_cap_main_knurled_dots.stl`, `../../hardware/enclosure/3mf-single-material/encoder_cap_main_knurled_dots.3mf`, or `../../hardware/enclosure/3mf-multicolor/encoder_cap_main_knurled_dots_multicolor_flush.3mf` | The multicolor version has a dot-ring marking. |
| 3 | Aux encoder knobs | `../../hardware/enclosure/stl/encoder_cap_aux*_ribbed_dot*.stl`, the matching `../../hardware/enclosure/3mf-single-material/encoder_cap_aux*.3mf`, or `../../hardware/enclosure/3mf-multicolor/encoder_cap_aux*_multicolor_flush.3mf` | Aux 1, 2 and 3 caps, marked with one, two and three dots. |
| 4 | MX keycaps | `../../hardware/enclosure/stl/mx_keycap_*.stl`, the matching `../../hardware/enclosure/3mf-single-material/mx_keycap_*.3mf`, the matching `../../hardware/enclosure/3mf-multicolor/mx_keycap_*_multicolor_flush.3mf`, or any MX-stem keycap | Back, Play, Shift and Fn/layer. Transparent filament for the cap body lets the key LEDs shine through. |
| 8 | 9.5mm standoff pillar | `../../hardware/enclosure/stl/standoff_pillar_9_5mm.stl` or `../../hardware/enclosure/3mf-single-material/standoff_pillar_9_5mm.3mf`, or compatible stackable PCB standoffs | Under the OLED and the DAC. |
| 10 | 10mm standoff pillar | `../../hardware/enclosure/stl/standoff_pillar_10mm.stl` or `../../hardware/enclosure/3mf-single-material/standoff_pillar_10mm.3mf`, or compatible stackable PCB standoffs | Under the compute board, power breakout and NeoKey. The NeoTrellis array sits on pillars built into the bottom instead. |
| 26 | Standoff top pin | `../../hardware/enclosure/stl/standoff_top_pin_thin_base.stl` or `../../hardware/enclosure/3mf-single-material/standoff_top_pin_thin_base.3mf`, or compatible stackable PCB standoff pins | 4 compute board + 4 DAC + 4 OLED + 4 NeoKey + 2 power + 8 NeoTrellis = 26. The eight NeoTrellis pins also hold the grid boards in place while you solder them. |
| 8 | Heat-set insert | M3x6x5, such as the M3 size in this [heat-set insert kit](https://de.aliexpress.com/item/1005012199553197.html) | Goes into the empty top from underneath; the smooth lead-in end locates in the `4.6mm` pilot hole. |
| 8 | Screws | M3x8 socket-head cap screw, DIN 912 / ISO 4762 style | Fitted from the bottom. The four corner counterbores are `5.8mm` wide (the others `6.4mm`), so the head must be no wider than `5.8mm`; a standard DIN 912 M3 head is `5.5mm`. |
| 8 | Rubber feet or screw-hole plugs | Small adhesive feet | Optional. Covers the screw holes and stops the instrument wandering off the table. |

### Tools and consumables

- Soldering iron and solder
- Flush cutters
- Multimeter, for the short-circuit checks before first power
- 2.5mm hex key for the M3 socket-head screws
- A 3D printer and filament for the enclosure, or a friend or print service
  with one
- BalenaEtcher or another image flasher
- Keyswitch puller, for taking the switches out if you ever open the case
- Nice to have: heat-set insert tool, small screwdriver, pliers, tweezers,
  helping hands, a folded towel and a magnifier

## 3. Soldering

### Before you heat the iron

1. Unplug everything. All soldering happens with the instrument unplugged; a
   hot iron near a live rail is how small mistakes become expensive ones.
2. Touch something grounded, then handle the bare boards by their edges. Static
   is invisible and the modules don't forgive it (more in [safety and
   power](safety-and-power.md#static-heat-and-hands)).
3. Lay out the PCB and every module, and mark which side of each module faces
   which way in the finished instrument. Headers soldered on the wrong side are
   miserable to undo, so this five-minute step pays for itself.
4. Have the printed enclosure bottom and the eight NeoTrellis top pins ready.
   The bottom is the jig for soldering the grid. The heat-set inserts all go
   in the top, so the bottom is free for this.

### Soldering habits

You don't need a soldering course. These habits are enough for this build:

- **Tack one pin first.** On any header, socket or switch, solder a single pin,
  then look at the part from the side. If it isn't flat and square, warm that
  one joint and nudge the part into place. Only then do the rest. Once two pins
  are soldered, straightening it gets much harder.
- **Heat the pad and the pin together, then feed the solder.** Hold the tip
  against both for a second or two, touch the solder to the joint (not the
  tip), and take the iron away once it has flowed. Lingering cooks pads and
  melts plastic headers.
- **Look at every joint.** A good one is shiny and smooth, shaped like a little
  cone around the pin. A dull, lumpy ball sitting on top is a cold joint:
  reheat it. Solder bridging two neighboring pins is a short: drag it off with
  a clean iron tip. A magnifier makes this much easier.

### Main PCB

1. Solder the four rotary encoders into `SW1` to `SW4`.
   **Check:** each sits flat on the board, shaft straight up.
2. Solder the low-profile sockets for the compute board, OLED, DAC, USB-C power
   breakout and NeoKey. Tack one pin of each strip first.
   **Check:** every socket sits flat and straight. A crooked socket makes the
   module sit crooked on its standoffs later.
3. Solder the 1x5 right-angle male header at `J1`, the NeoTrellis connection.
   The right-angle pins point [east](#which-way-is-north), toward the grid.
   The `INT`, `VIN`, `GND`, `SCL` and `SDA` labels printed next to `J1`
   decide the wiring later, so check the connector marking on the PCB.
   **Check:** the header sits flat and the pins point east, with every label
   still readable beside it.
4. Solder `D1`, the `SA5.0A` TVS diode: **banded end on the square `K` pad
   (`+5V`), unbanded end on the round pad (`GND`).** Keep the body and leads
   clear of nearby pads and metal.
   **Check:** look at it again before you trim the legs. A backwards `D1`
   conducts straight across the power rail, so the supply sees something
   close to a short.

   <!-- PHOTO NEEDED: close-up of D1 fitted, showing the banded cathode at K/+5V. soldered-pcb.jpg shows no D1. -->

5. Solder `C1`, the `470uF` capacitor. The capacitor's stripe (with − signs)
   marks its negative lead: it goes into the round pad, on the shaded half of
   the `C1` outline. The longer lead (+) goes into the square pad beside the
   printed `+`. You can leave the legs a little long so the capacitor can lie
   on its side; make sure the legs can't touch pads or metal.
   **Check:** stripe over the shaded half, long leg in the square `+` pad. An
   electrolytic capacitor fitted backwards can overheat, bulge or vent, and
   the meter check later can't see it, so this look is the one that counts.

![Main PCB with encoders, sockets, J1 header and C1 fitted](images/assembly/soldered-pcb.jpg)

This is one of my earlier boards, so its silkscreen still wears an old
project name. Trust the labels on your own PCB.

### NeoTrellis and NeoKey

The four NeoTrellis boards join up into one 8x8 grid. You solder them
face-down, on the enclosure bottom, and afterwards the finished grid is turned
over for the instrument. Turning it over swaps left and right, so the address
jumpers and the `J1` pins need a little care.

1. Put the empty enclosure bottom on the bench the way it sits in the
   instrument, [east](#which-way-is-north) half (with the eight tall NeoTrellis
   pillars) to your right. Lay the four NeoTrellis boards **face-down**, LED
   side down, two mounting holes on two pillars per board. From here on, every
   position is as seen **from the bottom**, the way you're looking at them now.
2. Turn the boards so all four face the same way: the printed "Adafruit
   NeoTrellis 4x4" reads upright on each, and the pads along every shared edge
   line up label for label, `SDA` to `SDA` and so on to `INT` to `INT`. Then
   push a standoff top pin through each of the eight holes into its pillar, so
   the boards can't slide.
   **Check:** read the labels across each of the four shared edges. A board
   turned 180° has its pads out of line and in reverse order (`VIN` would meet
   `SCL`). In the finished instrument the whole grid is turned over, so the
   text won't read upright any more, and that's fine.
3. Bridge the five pads along each shared edge with short wires or the bare
   pins from a pin bar. Keep the iron off the printed pillars and top pins;
   PLA softens well below soldering heat. Work on the bridges between the
   pillars, not beside them.
   **Check:** every bridge joins two pads with the same label and touches no
   neighbor, and the four boards lie flat and level with each other.
4. Still face-down, solder a 1x5 piece of straight male header to the top end
   of the right-hand edge of the top-right board (seen from the bottom), pins
   pointing out to the right, as in the photo below. This is where the cable
   to `J1` connects.
   **Check:** the five pins sit on the `SDA`, `SCL`, `GND`, `VIN` and `INT`
   pads, with `INT` at the bottom end.
   <!-- PHOTO NEEDED: the joined NeoTrellis boards face-down, with the 5 J1 header pins on the top-right board circled. -->
5. Still looking at the bottom, solder the address jumpers:

   | Position (seen from the bottom) | Jumpers | Address |
   |---|---|---:|
   | upper left | A0 | `0x2F` |
   | upper right | none | `0x2E` |
   | lower left | A0 + A1 | `0x31` |
   | lower right | A1 | `0x30` |

   Seen from the play surface, that works out as upper-left `0x2E`, upper-right
   `0x2F`, lower-left `0x30` and lower-right `0x31`. See the [NeoTrellis
   address jumper photo](images/assembly/neotrellis-address-jumpers.jpg).

   ![NeoTrellis address jumpers, seen from the bottom](images/assembly/neotrellis-address-jumpers.jpg)

   **Check:** each jumper you meant to close is one solid blob across both
   halves of its pad, and the others are still open. Jumpers set from the
   wrong side show up later as quarters in the wrong place: in step 1 of
   Hardware Test the corner colors land in the wrong corners. A missing or
   doubled address, or an open bridge between two boards, stops the grid from
   starting at all: the OLED shows `HARDWARE FAULT` with `Grid`, then
   `not found` and `check grid cable,`, or `not responding` if the bus hangs.
   When only one or two boards are missing it says `Grid board` instead and
   names each one by position and address, like `lower right 0x31`.

6. Pull the eight top pins, holding the board down beside each top pin while
   you pull it out. Lift the grid with both hands flat under opposite sides so
   it spans both seams, turn it over, and lay it on a folded towel. Turn it
   like a page of a book, left to right, so the upper boards stay at the top.
   This is how it sits in the instrument.
   **Check:** the board that was top-right is now upper-left, with the five
   `J1` pins on its left-hand edge and `INT` at the bottom end.
7. On the NeoKey, solder jumpers A0, A1, A2 and A3, before its headers. Its
   address is `0x3F`. See the [NeoKey address jumper
   photo](images/assembly/neokey-address-jumpers.jpg).
   **Check:** all four jumpers are closed.
8. Solder male pin headers onto the compute board and each plug-in module. The
   OLED and the DAC need no jumpers or solder bridges, only their headers. The
   pins must point **into** the main PCB's sockets when the module sits on its
   standoffs. Tack one pin, check, then do the rest. Do not plug the modules in
   yet.
   **Check:** hold each module over its socket the way it will sit. The pins
   should point down into the socket and the header should be square to the
   board. On the compute board, look closely at pins 1, 2, 4 and 6 at the
   square-pad end. `+5V` and `GND` sit next to each other there (pins 4 and
   6), and pin 1 is 3.3 V right beside pin 2's 5 V. A bridge between 4 and 6
   is a dead short; one between 1 and 2 kills the board, and the meter check
   can't see it.

![Pi Zero 2 W with its header pins fitted](images/assembly/pi-zero-2w.jpg)
![OLED breakout with header pins and standoffs](images/assembly/oled.jpg)
![DAC breakout with header pins and standoffs](images/assembly/audio-breakout.jpg)
![USB-C power breakout with its header fitted](images/assembly/power-breakout.jpg)

## 4. Open assembly

Now put it together on the bench, case still off.

1. Before anything is plugged in, check `+5V` against `GND` with the
   multimeter in diode mode. Go by the PCB, not the diode's band: red probe on
   `D1`'s `K` pad (the square one, `+5V`), black on its round pad (`GND`).
   **Check:** open (`OL`), or a reading that climbs while `C1` charges, is
   right. Near zero means a short; a diode drop of about 0.5 to 0.8 V means
   `D1` is the wrong way round. Fix either before you ever connect power.
   The meter can't see a reversed `C1`, so look once more: stripe toward the
   shaded half.
2. Plug the compute board, OLED, DAC, USB-C power breakout and NeoKey into their
   sockets.
   **Check:** every pin is inside its socket and every header goes all the way
   in. Every module's pin labels match the labels printed next to its socket
   (names on the module may be shortened). The socket labels run OLED:
   `GND`…`MOSI`; DAC: `VIN`, `GND`, `WSEL`…; USB-C: `CC2`…`GND`; NeoKey:
   `VIN`, `3`, `-`, `C`, `D`, `INT`. The compute board sits with its
   ports facing south and its microSD at the west end, so header pin 1 (square
   pad) is at the west end. A module plugged in the wrong way round can be
   destroyed at power-on.
3. Connect `J1` on the main PCB to the five-pin header on the upper-left
   NeoTrellis board (seen from the play surface; the top-right one when
   face-down) with five female-to-female Dupont leads. Match `INT`, `VIN`,
   `GND`, `SCL` and `SDA` by their labels, using the [J1 pin
   reference](../../hardware/docs/pinout-and-connections.md#other-connections).
   Do not trust cable colors.
   **Check:** trace each lead with your finger and read the label at both
   ends.
   <!-- PHOTO NEEDED: the J1 cable connected at both ends, labels visible. -->
4. Check orientation before power: the NeoKey's `INT` pin must be on the
   [south](#which-way-is-north) side; it plugs in backwards easily. On the grid
   cable, `INT` is the southmost pin at both ends, on `J1` and on the grid's
   header, so the five leads run straight across without crossing.
   <!-- PHOTO NEEDED: the open assembly from above with every module plugged in, showing module orientation. -->
5. Repeat the step 1 meter check at `D1`'s pads, with every module plugged in
   and the grid cabled.
   **Check:** a reading that climbs and then settles somewhere below `OL` is
   normal with the modules fitted. Only a reading that stays near zero (under
   about 0.05 V) and doesn't rise is a short. The 0.5 to 0.8 V rule belongs to
   step 1 only, with nothing plugged in. A short here means a bridge on a
   module header or between the grid boards: unplug the modules and the
   cable one at a time until it clears, and fix that joint.
6. If your build has the optional Orange Pi antenna, connect it now and fix it
   with non-conductive tape on a free PCB area, clear of pads and contacts,
   where it can't get pinched or strain its connector.
7. Connect headphones, a speaker or a mixer to the DAC's audio output.
8. Leave the case open and continue with [flash and first
   boot](flash-and-first-boot.md).

## 5. Flash and setup

Work through [flash and first boot](flash-and-first-boot.md) now, with
everything still reachable. Power goes in through the USB-C breakout only. If
you use a USB data cable on the compute board's own port, plug it in only once
the instrument is already on (see [USB data](safety-and-power.md#usb-data)).

Before you close anything, check:

- [ ] Run `System > Maintenance > Hardware Test` (it asks first). It walks you
      through the grid LEDs, tiles, keys, encoders and a test tone. Click *Main*
      past the tile and key steps: they need the keypads and switches, so they
      run in the final check.
- [ ] All four encoders turn and click.
- [ ] The OLED is readable.
- [ ] The OLED shows no `HARDWARE FAULT` (a missing NeoKey shows `Keys`), and
      during Hardware Test the four NeoKey LEDs light magenta, green, blue and
      white. That proves the NeoKey's power, I2C joints and address; its keys
      wait for the switches.
- [ ] The NeoTrellis cable looks seated at both ends, with the five signals
      matched as in [open assembly](#4-open-assembly). Check it by eye; if
      anything needs pushing, shut down and unplug first.

If any of these fails, do not close the case. Fix it while you can still reach
it. Unplug the power first, and stop straight away if anything gets
unexpectedly hot or the OLED is blank, flickering or unstable (the full list is
in [safety and power](safety-and-power.md#stop-conditions)).

If you can safely test the grid or the synth audio earlier, go ahead; the keys
always wait for the top. The switches stay out until the top is on, because
the top guides their pins straight into the NeoKey's sockets and holds them.

## 6. Enclosure

### Prepare the case

1. Heat-set the eight M3 inserts into the wall pillars of the **empty top**,
   from its underside, and let it cool.
2. Dry fit: screw the empty top to the empty bottom once with the eight M3
   screws, then take it apart again.
   **Check:** the empty shells sit flat together, and every screw bites and
   its head pulls down flat into its counterbore.

### Take the open assembly apart

1. Shut down with `System > Shutdown` and wait for the screen to go dark.
2. Unplug power, audio and any USB cable. Leave the NeoTrellis cable attached
   to the grid; unplug it only at `J1` if it's in the way.
3. **Take out the compute board's boot microSD card and the OLED microSD
   card.** They stick out, catch on the case and break. Don't ask me how I
   found that out. Twice.
4. If you fitted the Orange antenna, peel its tape off and lift its plug
   straight off before you take the compute board out.
5. Unplug the modules from their sockets. Ease each module straight up, a
   little at each end in turn.

### Build it up

1. Put the enclosure bottom on the bench. Seat the main PCB on the smaller west
   pillars, mounting holes over the pillar holes.
2. Put the joined NeoTrellis array on the taller built-in pillars on the east
   half. If you unplugged the cable at `J1`, plug it back in now, matching
   `INT`, `VIN`, `GND`, `SCL` and `SDA` by label. Keep the cable clear of posts
   and pin holes.
3. Fix the NeoTrellis array to the taller pillars with eight top pins. Use
   gentle pressure. If a pin is loose, gently squeeze its ball end with pliers
   or print a new one rather than crushing it.
4. Lay one silicone 4x4 keypad on each NeoTrellis board. Seat all four flat to
   make the 8x8 playing surface.
5. Push the 18 loose standoffs, pin end down, through the main PCB mounting
   holes into the smaller west-side pillars: eight 9.5mm standoffs for the OLED
   and DAC, and ten 10mm standoffs for the compute board, USB-C power breakout
   and NeoKey.
   **Check:** the shorter 9.5mm ones are under the OLED and DAC positions.
6. Set the modules on those standoffs, guiding their header pins into the
   matching sockets. Do not bend or force the pins.
   **Check:** the same orientation check as in open assembly: every module's
   pin labels match the labels next to its socket (names on the module may be
   shortened), the compute board's
   microSD is at the west end and its ports face south, and the NeoKey's `INT`
   is south. Read the `J1` labels at both ends of the cable once more.
7. Push the remaining 18 top pins through the modules' mounting holes into the
   loose standoffs. Press only on the pin head, never on the OLED glass.
   **Check:** every module sits flat and its header is fully seated.
   <!-- PHOTO NEEDED: side view of one standoff stack: pillar, module, top pin. -->
8. If you fitted the Orange antenna, plug it back in and tape it down again
   with non-conductive tape, clear of pads and contacts, where it can't get
   pinched.
9. Lower the top onto the assembly west side first, so the ports find their
   openings, and then the east side. Do not force it.
   **Check:** the top sits flat all the way round. If it doesn't, something is
   in the way. Find it rather than pressing harder.
10. Hold top and bottom pressed together with both hands and turn it over onto
    a folded towel, so nothing rests on the encoder shafts. Fasten the bottom
    to the top with the eight M3 screws from underneath. Tighten gently. Add
    the optional rubber feet or screw-hole plugs, then turn it back over.
11. Press the encoder caps onto their shafts; they are a friction fit. The
    larger Main cap goes on `SW1`, the Main encoder. The smaller Aux 1, 2 and 3
    caps (one, two and three dots) go on `SW2`, `SW3` and `SW4`.
12. Fit the four Cherry MX switches into the NeoKey through the top openings.
    For each one, check that its two pins are straight, line it up square and
    press straight down on the switch body until it sits flat against the top.
    If it resists firmly, pull it out and check the pins; never force it. Then
    press each keycap on while holding the switch down.
    From [north to south](#which-way-is-north) they go *Back*, *Play*, *Shift*,
    *Fn*, so *Fn* ends up nearest you.

### Opening it again

1. Shut down with `System > Shutdown`, wait for the screen to go dark, and
   unplug every cable.
2. Take out both microSD cards.
3. Pull the keycaps, then the four switches with a switch puller, straight up.
4. Pull off the encoder caps.
5. Turn it over onto a folded towel and remove the eight screws.
6. Hold top and bottom pressed together with both hands, turn it right side
   up again, then lift the top straight up.

If you take the compute board out, lift the Orange antenna's plug off first.

To close it again, reverse these steps, and repeat the module orientation
check from [build it up](#build-it-up) step 6 before the top goes on.

## 7. Final check

1. Put the compute board's boot microSD card back in, and the OLED microSD card
   if you use one.
2. Plug headphones or a mixer back into the audio jack.
3. Connect power through the enclosure's USB-C opening and wait for the boot.
   Then run `System > Maintenance > Hardware Test` again, this time letting it
   see all 64 tiles and the four keys.
   **Check:** the tiles step shows `Seen 64/64`, the keys step shows `ok`
   for all four keys, and the test tone sounds from the DAC.
   If a key isn't `ok`, shut down, unplug, pull that switch with a puller,
   check its pins and refit it; open the case only if it still fails. If tiles
   are missing or the test tone is silent, shut down, unplug and [open the
   case](#opening-it-again) rather than leaning on the playing surface. If
   Hardware Test says `No internal synth`, start a synth and listen instead.
4. Check that the enclosure has not blocked any control or opening. If closing
   the case disturbed a connection, [open it again](#opening-it-again) and
   repeat the [flash and setup checks](#5-flash-and-setup).
5. Check that the boot microSD, OLED microSD, audio, USB-C power and video
   openings are all reachable. See [enclosure](enclosure.md) for which opening
   is which.

All good? Congratulations: you now own a small herd of musical world-bubbles.

<!-- PHOTO NEEDED: the finished instrument, closed and powered, from above. -->
Head to the [user manual](../first-ten-minutes.md) and make some noise.

If something is unclear or misbehaving, stop and check
[troubleshooting](../troubleshooting.md) before carrying on.

## Common mistakes and how to spot them

Anything that needs the case open starts with [opening it
again](#opening-it-again).

| What you notice | Likely cause | What to do |
|---|---|---|
| The multimeter reads about 0.5 to 0.8 V across `D1`'s pads | `D1` is in backwards | Unplugged, desolder it and fit it banded end on the square `K` pad. |
| The multimeter reads near zero across `D1`'s pads | A short on the `+5V` rail, for example a solder bridge | Unplug the modules and the grid cable one at a time until it clears, then fix that joint unpowered, before you ever connect power. |
| `C1`'s stripe sits on the unshaded half, next to the `+` | `C1` is in backwards; the meter can't see this | Unplugged, desolder it and refit it: stripe over the shaded half, long leg in the square `+` pad. |
| The OLED shows `HARDWARE FAULT` with `Grid` (or `Grid board` and a position), then `not found` and `check grid cable,`, or `not responding` if the bus hangs | A NeoTrellis board can't be found or hangs the bus: a missing or doubled address, an open bridge between two boards, or the grid cable loose at `J1` or at the grid | Shut down and unplug. Check the cable by label at both ends and the jumpers against the [table](#neotrellis-and-neokey), and reflow the bridges between the boards. If the screen says `Grid board` and names a board like `lower right 0x31`, the other boards light up in their Hardware Test corner colors and the dark one is where to look first. |
| Corner colors in the wrong corners in step 1 of Hardware Test, or quarters swapped | Jumpers set from the wrong side | Check them against the bottom-view [table](#neotrellis-and-neokey). |
| A single tile stays dark or ignores presses | Its silicone key or its LED | Reseat the keypad flat. |
| A module sits crooked or won't seat | A header soldered crooked, or a bent pin | Don't force it. Straighten the pin, or reheat the tacked pin and square the header. |
| The top won't sit flat | Something is in the way: a cable, a pin, a microSD card | Find it rather than tightening harder. |
| A key doesn't respond after closing | The switch isn't fully seated, or a pin is bent | Shut down and unplug, pull the switch with a puller, check its pins and refit it. Open the case only if it still fails. |

For anything else, [troubleshooting](../troubleshooting.md) has the full list.

## Source and manufacturing references

- Gerbers: [`../../hardware/pcb/gerber/gerber.zip`](../../hardware/pcb/gerber/gerber.zip)
- Schematic: [`../../hardware/pcb/octessera.kicad_sch`](../../hardware/pcb/octessera.kicad_sch)
- PCB layout: [`../../hardware/pcb/octessera.kicad_pcb`](../../hardware/pcb/octessera.kicad_pcb)
- Pin and bus reference: [`../../hardware/docs/pinout-and-connections.md`](../../hardware/docs/pinout-and-connections.md)
- Enclosure: [`enclosure.md`](enclosure.md)
- Standoff attribution: [Stackable PCB Standoff by theduckom](https://www.printables.com/model/163087-stackable-pcb-standoff), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
