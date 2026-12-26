# Desktop simulator

The simulator is Octessera on your computer. It has the same grid, the same
menu and the same sound as the instrument, so you can find out whether you like
it before you pick up a soldering iron.

## Get it running

1. Open the [release page](https://github.com/nexxyz/octessera/releases).
2. Download the package for your computer:
   - **Windows:** the installer, or the portable ZIP if you'd rather not install
     anything.
   - **Linux:** the `.deb` or the AppImage.
3. Install and start it like any other app. For the portable ZIP, extract it to
   a folder and run `octessera.exe`.

## Your first minute

1. Press **Space**. A demo patch starts: a few small worlds, each playing its
   own instrument.
2. Look at the grid. You're watching Layer 1, a colony of cells that live and
   die by simple rules. What happens there is what its synth plays.
3. Click a few tiles while it runs. You've just interfered with the colony, and
   the melody changes with it.
4. Press **Space** again to stop.

That's the whole idea: set a world going, nudge it, listen. [Your first ten
minutes](first-ten-minutes.md) takes it from there, and every step in it works
in the simulator.

## Keyboard and mouse

You can use the mouse or the keyboard. On screen, SW1 is *Main* and SW2 to SW4
are *Aux 1* to *3*. Point at a knob and scroll, or drag it, to turn it; click
**Push** to click it.

| On your computer | On the instrument |
|---|---|
| Arrow keys, or the mouse wheel over SW1 | Turn *Main*, the big knob |
| *Enter* | Click *Main* |
| *Backspace* or *Escape* | *Back* |
| *Space* | *Play* |
| *Shift* | *Shift* |
| *Ctrl* | *Fn* |
| *1 2 3*, *Q W E*, *A S D* | *Aux 1*, *2*, *3*: turn left / click / turn right |
| Four lines of eight keys, with left *Alt* for the top half | The grid tiles |

The keys go by position, so your keyboard layout doesn't matter. The [controls
reference](controls-reference.md#usb-host-keyboard) shows which key plays which
tile. Button combos work as on the instrument, so the [controls cheat
sheet](controls-cheat-sheet.md) applies here too.

## What's different from the instrument

- Sound comes out of your computer's default audio output. To use another one,
  pick it in `System > Audio > Audio Out`; the simulator remembers it. If you
  unplug your pick, the default takes over by itself, and Play goes back to your
  pick once it's plugged in again. If the default itself goes away, press Play to
  carry on through the new one.
- Whatever needs the real boards is missing from the System menu: Wi-Fi,
  Bluetooth, the second SD card, the USB and HDMI settings, Perf. Mode, Live
  Show Mode and Backup / Restore.
- `System > Maintenance > Updates > Check` opens the download page instead of
  installing anything.

## Where your files are

| | Windows | Linux |
|---|---|---|
| Patches, presets, settings | `%APPDATA%\xyz.nex.octessera` | `~/.local/share/xyz.nex.octessera` |
| Your own [samples](samples.md) | `%APPDATA%\octessera\samples` | `~/.local/share/octessera/samples` |
| [Recordings](recording.md) | The `Octessera` folder in your Music folder | The `Octessera` folder in your Music folder |

Copy the first folder to back up your patches. Only one simulator runs at a time;
starting it again brings the open one to the front.
