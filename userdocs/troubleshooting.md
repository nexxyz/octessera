# Troubleshooting

Something's not right? Find what you're seeing below and try the steps in
order. The most common problems come first.

- [No sound, or the wrong sound](#no-sound-or-the-wrong-sound)
- [Screen, lights and controls](#screen-lights-and-controls)
- [Wi-Fi, setup and updates](#wi-fi-setup-and-updates)
- [USB and MIDI](#usb-and-midi)
- [Cards, saves and backups](#cards-saves-and-backups)
- [Power and case](#power-and-case)
- [Messages on the screen](#messages-on-the-screen): look up the title you see

> **Before you open the case:** power down before moving wiring or reseating a
> connector, and take both microSD cards out. They catch on the enclosure and
> break.

Not sure whether it's the hardware or the patch?
`System > Maintenance > Hardware Test` walks you through the grid lights, every
tile, the four keys, the encoders and a test tone, then tells you what it saw.

## No sound, or the wrong sound

### No sound at all

1. Press *Play*, and check the cable and the volume of whatever it's plugged
   into.
2. Open the Mix page under `Play`. The instrument needs some level there, and a
   red bottom tile means it's muted.
3. Check that **Tile On Inst** under `Link > Lx > Events` points at an
   instrument, not at `None`.
4. Hold *Fn*. A magenta tile in the left column is a layer whose gate is
   closed; *Shift* + *Fn* + that tile opens it again. A red one is paused: press
   its first tile on the [Launch page](play.md#launch) to let it go on. No red, but
   still silent? Look for a red tile on that page: one part may be paused by itself.
5. Still quiet? Load a patch that's known to work:
   `System > Maintenance > Reset > Factory Patch`. It replaces what you're
   playing, so save that as a preset first if you like it.

More on [how tiles become notes](link.md#events-tiles-changing-state) and what
each [behavior](behaviors.md) does.

### A new build makes no sound

Run `System > Maintenance > Hardware Test`. It ends with a test tone.

- **No tone:** it's the hardware. Power down, reseat the DAC and make sure the
  cable is in the DAC's audio output. The [assembly
  manual](hardware/assembly-manual.md#4-open-assembly) shows how it goes in.
- **A tone, but no music:** it's the patch. Load
  `System > Maintenance > Reset > Factory Patch` and press *Play*.
- **`No internal synth`:** the patch has no Synth, FM or Plucked instrument to
  play the tone with. Load the Factory Patch and run the test again.

### Crackles or short dropouts

The patch is asking for more than the board can deliver. An `Audio Overload`
popup means the same thing.

1. Set `System > Audio > CPU Guard` to `Strong`. The instrument still feels as
   quick as before.
2. If that's not enough, thin out dense patches, or switch **Perf. Mode** to
   Capacity.
3. Don't run updates or SSH maintenance while you play.

More in [practical performance](performance-and-live.md#practical-performance)
and [playing in front of
people](performance-and-live.md#playing-in-front-of-people).

### Loud parts distort, and the header shows a red `CLIP`

The mix is louder than the output can go, so the peaks get cut off. Lower
`System > Audio > Master Vol`, or the instruments and buses on the Mix page,
until `CLIP` stays away. Stacked drive, resonance and gain add up faster than
you'd think. See the [mixer](sound.md#mixer).

### A note keeps ringing, or an Arp key never leaves

`System > Panic` silences the internal sounds and tells MIDI gear to let go of
its notes. To stop it from happening again, find out why the note never got its
note-off (`Lx` is the layer, `L1` to `L8`):

- Under `Link > Lx > Events`, **Tile Off** should be `note off`, and
  **Tile Off Inst** the instrument that keeps ringing.
- Under `Link > Lx > Trigger Prob.`, **Always Note Off** should be on.
  Otherwise the dice can drop a note-off too.

### A sample slot shows `N/A-<name>`

That WAV isn't on this device, can't be decoded, or is too long (about two
minutes of stereo at most). Copy it into the samples folder, trim it, or pick
another one. See [samples](samples.md) and [backup and
restore](data-backup-restore.md).

### A Bluetooth speaker lags or hiccups

That's expected. Bluetooth audio runs a couple of hundred milliseconds late, and
when the board gets busy the speaker gives way first, so the wired outputs never
have to. To play in time, listen on a wired output. See [Bluetooth
speakers](bluetooth.md#listen-on-a-bluetooth-speaker).

### The desktop simulator is silent

Open `System > Audio > Audio Out` and look at the marked menu row: that's where
the sound goes. Click the output you want to hear. If you changed your computer's
default output while the simulator was running, click `System Default` again.
Then press **Space** with the shipped patch loaded. See [your first minute](desktop-simulator.md#your-first-minute).

## Screen, lights and controls

### The screen is dark

OLED Sleep has probably switched it off so the menu doesn't burn in. Turn or
press any knob. That first press only wakes the screen, so press again to do
something. To keep it on longer, raise `System > Display > OLED Sleep`; `Off`
keeps the screen on.

If it stays dark, see the next entry.

### The screen stays blank, flickers or is unstable

1. Unplug the power. You can't shut down from a blank screen.
2. On a fresh build, check that the image matches your board and the card is
   pushed all the way in.
3. [Open the case](hardware/assembly-manual.md#opening-it-again) and check that
   the OLED sits fully in its socket, with its pins straight.

### The grid and key lights went dim

That's the Dim Timer, after a while without a touch. Touch anything and the
lights come back at once. That touch still counts, so there's no need to press
twice. To change the wait, use `System > Display > Dim Timer`; `Off` keeps
them bright.

### A setting is missing from the menu

Settings that do nothing right now stay out of the way. Nothing arpeggiates
while the Arp's **Mode** is `none`, so its **Speed** waits until you pick a mode,
and a mapping shows **Invert** once it has a target. Your values are kept, and
they come back with the setting.

### Controls or grid respond oddly

You may be on a Play page or in an assignment mode, where the grid does another
job. Look at the OLED, then press *Back*, or jump away with *Fn*. The [controls
cheat sheet](controls-cheat-sheet.md) shows the combos.

If one world stands still while the rest plays, look at the [Launch
page](play.md#launch): a red tile means it's paused. Press it to let it go on.

### The grid flickers or stops answering

**It flickers:** turn `System > Display > Grid Bright` down to 20. In my tests the
grid flickered above 20 and stopped flickering at 20.

**It stops answering:** switch the device off completely and on again. A reboot
isn't enough. If it happens again, suspect the grid cable. Shut down, unplug,
[open the case](hardware/assembly-manual.md#opening-it-again) and check that the
plug sits tight at both ends and no wire is loose in it. On my Raspberry, moving
a badly crimped cable was enough to hang the grid.

### One tile stays dark or ignores presses

It's usually the tile's silicone key or its LED. Shut down, unplug, [open the
case](hardware/assembly-manual.md#opening-it-again) and reseat the silicone
keypad flat.

### Quarters of the grid sit in the wrong place

Each 4x4 quarter is one NeoTrellis board, and address jumpers set from the wrong
side swap the quarters around. In the first step of
`System > Maintenance > Hardware Test` each corner shows its own color; a color
in the wrong corner means swapped quarters. Shut down, unplug, [open the
case](hardware/assembly-manual.md#opening-it-again) and check the jumpers
against the [bottom-view table](hardware/assembly-manual.md#neotrellis-grid).

A missing or doubled address, an open bridge between two boards or a loose grid
cable looks different: the grid doesn't start, and the OLED shows [`HARDWARE
FAULT`](#hardware-fault).

### Random dots on the Raspberry's screen at power-on

They're harmless: it's the panel's leftover memory, shown for a moment before
the first picture. Raspberry images older than 0.9.7 do it, and an update can't
change that early part of startup. If it bothers you, [flash a fresh
image](hardware/flash-and-first-boot.md), but [back up your
patches](data-backup-restore.md) first.

## Wi-Fi, setup and updates

### The setup hotspot or page doesn't appear

End Live Show Mode if it's on, then open
`System > Connections > Wi-Fi > Setup Portal` again. Keep the device powered,
and don't interrupt it while it applies settings. See [setup
portal](hardware/setup-portal.md).

### The setup page won't open on a phone

The hotspot has no internet, so the phone may keep using mobile data and never
reach the instrument.

1. Check that the phone has joined `Octessera Setup <suffix>`.
2. Switch mobile data off for a moment, or tell the phone to stay on the
   hotspot.
3. Browse to `http://192.168.42.1`.

### Setup finished and the hotspot vanished

That's how it should be. Reconnect to your normal network;
`System > Maintenance > Sys. Info` shows the instrument's new address.

### Wi-Fi won't connect

1. Check that `System > Connections > Wi-Fi > Wi-Fi` is On and Live Show Mode
   isn't running.
2. Open the setup portal again and retype the password.
3. Network missing from the list? Close the portal and open it again to rescan.
   For a hidden network, pick **Other network…**.
4. If the OLED said `Wi-Fi chip stopped`, restart the instrument before you try
   again.

More in [setup portal](hardware/setup-portal.md#if-it-doesnt-work).

### Forgotten hotspot or device password

- **Hotspot:** it's new every time. Read it off the OLED, on the line below the
  hotspot name.
- **Device:** that's the one you set in the portal. Open
  `System > Connections > Wi-Fi > Setup Portal` and set a new one; you don't
  need the old one.

### No SSH or updates

Check that `System > Connections > Wi-Fi > Wi-Fi` is On and Live Show Mode isn't
running. For SSH, also check that you turned it on in the [setup
portal](hardware/setup-portal.md#what-the-portal-sets).

### After an update, the old version is back

The new version didn't come up within a minute, so the board switched back by
itself. Nothing is lost. `System > Maintenance > Updates > Check` shows what's
installed; try **Apply** again later.

For the reason, [SSH in](hardware/setup-portal.md#logging-in-with-ssh) and run
`journalctl -u 'octessera-update-switch@*' --no-pager`. More in
[updates](updates.md).

### Power was cut during an update

If Wi-Fi setup or Live Show Mode now misbehaves, the board may be running a mix
of old and new system files. **Check** can still say `Up to date`, because it
only compares version numbers.

1. Choose `System > Maintenance > Updates > Rollback` and wait for the restart.
   This puts the old version's system files back.
2. Choose **Apply** to install the new ones.

## USB and MIDI

### The computer doesn't see USB audio or MIDI

1. Check the port and cable:
   - **Raspberry:** the micro-USB data port to a USB-A port on the computer, not
     USB-C to USB-C. `System > Connections > USB To` must be
     Computer.
   - **Orange:** the right USB-C port, the one with two dots.
2. For sound, switch `System > Audio > USB Audio` on. For MIDI, set `System >
   MIDI > MIDI To` to Computer.
3. Stop any SD2 transfer. While one runs, the computer sees the card instead.
4. Unplug the cable and plug it back in.

More in [USB roles](hardware/usb-roles.md) and [safety and
power](hardware/safety-and-power.md#usb-data).

### A computer keyboard does nothing

Set `System > Display > HDMI Video > Mode` to a graphical mode; `Terminal`
ignores the keyboard as a controller. On the Raspberry, a wired keyboard also
needs `System > Connections > USB To` at USB Gear; on the Orange, it goes
in the left USB port, the one with one dot. See the [key
map](controls-reference.md#usb-host-keyboard) and [Bluetooth
keyboards](bluetooth.md).

### A `MIDI Inst.` or `MIDI Drum` instrument stays silent

1. Switch on its **Enabled**, and `System > MIDI > MIDI Active`.
2. Check that the channel matches your gear.
3. A MIDI Drum only sends from tiles you stamped, so stamp a few.

See [playing outboard gear](midi.md#play-outboard-gear) and [USB
roles](hardware/usb-roles.md).

### Notes hang on external gear

`System > Panic` sends All Sound Off, Reset All Controllers and All Notes Off on
all 16 channels.

## Cards, saves and backups

### The SD2 card doesn't show up

It must be FAT32 or exFAT, with just one such partition. Give it a couple of
seconds after you insert it. See [samples](samples.md).

### The browser says `SD card needs repair`

The card was pulled mid-write and the quick automatic check couldn't fix it.

1. Put it in a computer and run its disk check: *Scan and fix* on Windows, Disk
   Utility *First Aid* on macOS, `fsck.vfat -a` or `fsck.exfat -y` on Linux.
2. If that fails too, copy off what you can and reformat the card as FAT32 or
   exFAT.

### Presets are missing

What happened just before?

- **You pulled the power:** edits you hadn't saved may be gone. Look in
  `System > Maintenance > Saved Copies` for an automatic backup. Next time, use
  `System > Shutdown` before you unplug.
- **You rolled back:** presets saved on the newer version are still on the card,
  but the older version can't open them. Press **Rollback** again to go forward.
- **You reflashed the card:** a fresh image has only the factory content.
  [Restore your backup](data-backup-restore.md#restore-onto-a-board).

See also [saving your music](saving.md) and [updates](updates.md).

### The card is full

Saves and recordings fail, or a restore answers `insufficient_space` (HTTP 507).
Recordings are the usual space hogs.

1. [SSH in](hardware/setup-portal.md#logging-in-with-ssh) and run `df -h /` to
   see how much is left.
2. Delete old recordings and samples you don't need. See [where files
   land](recording.md#where-files-land).
3. Save again. Until then a red cross stays in the header; Auto Save catches up
   by itself once there's room.

### A backup or restore answers an HTTP error

| Number | What it means | What to do |
|---|---|---|
| 400, 413 | On restore, the uploaded file is empty, too big or not an intact `.oct` backup. On export, a 400 means the address is off. | Download the backup again and retry. For an export, use only `/export` or `/export?media=1`. |
| 401 | The code is wrong (it's case-sensitive). Five wrong codes close the service. | Type the code exactly as the OLED shows it. After five wrong ones, start `Backup / Restore` again for a new code. |
| 410, or no connection | The 15 minutes are up, or the service was stopped. | Start `Backup / Restore` again. |
| 403 | The computer isn't on the board's own network, or the address isn't exactly the `IP` and `PORT` on the OLED. | Use those, from a computer on the same network. |
| 409, export | Usually `Stop playback to export`: the board was playing, and nobody clicked *Main* on its `Export backup?` card within a minute, or you pressed *Back*. | Ask again and click *Main*. |
| 409, export, other reasons | A damaged Default patch or System file, a problem sample, a `media=1` export that's too big, or a restore that's waiting or running. | Run curl without `-f` to read the reason (the `detail` line), then see [back up a board](data-backup-restore.md#back-up-a-board). |
| 409, restore | Another restore is running or waiting for its *Main* click. | Finish or cancel that one first. |
| 503 | The board hit a snag on its side. | Try again. If it keeps happening, restart the board and start `Backup / Restore` again. |

### A restore fails on a board full of samples and recordings

This is about backups made with `media=1`, ending in `Restore failed` /
`Nothing was changed.` Before such a restore replaces the board's samples and
recordings, it packs them into a safety copy. That copy can hold at most 256
media files and 16 GB in total, 4 GB per file.

Move some samples and recordings off the board first, or restore a backup made
without `media=1`, which leaves the board's media alone.

## Power and case

### The board reboots, browns out or gets hot

Unplug the power. Then check the supply (regulated 5V/4A, into the USB-C power
opening), the cables and the ventilation. [Safety and
power](hardware/safety-and-power.md) has the details.

### The case doesn't fit, or a port is blocked

Don't force it. Take the microSD cards out, then look for whatever is in the
way, often a cable. The [assembly manual](hardware/assembly-manual.md#6-enclosure)
and the [enclosure page](hardware/enclosure.md) show how it goes together.

## Messages on the screen

Some messages are explained further up:
[`Audio Overload`](#crackles-or-short-dropouts),
[`CLIP`](#loud-parts-distort-and-the-header-shows-a-red-clip),
[`No internal synth`](#a-new-build-makes-no-sound),
[`N/A-<name>`](#a-sample-slot-shows-na-name),
[`SD card needs repair`](#the-browser-says-sd-card-needs-repair) and
[`Wi-Fi chip stopped`](#wi-fi-wont-connect).

### `HARDWARE FAULT`

The grid, keys, screen or encoders stopped answering. If the grid or keys go
quiet while you play, the music stops after 5 seconds, your work is saved, and
the device restarts into this screen.

1. **Unplug the power, count to five, plug it back in.** A reboot isn't enough:
   the grid and key boards only reset when the power really goes away.
2. If it comes back, read the screen. The first line names the part: `Grid`,
   `Keys`, `Grid + Keys`, `Key signal`, `Screen`, `I2C bus`, `Encoders` or
   `Several parts`.
3. Below it, `not found` comes with something to check: `check grid cable,` (the
   grid's five-wire cable, both ends), `reseat the NeoKey,` or
   `reseat the screen,`. Shut down and unplug, [open the
   case](hardware/assembly-manual.md#opening-it-again) (both microSD cards out
   first) and do that. `not responding` has nothing to check.

**`Grid board` or `Grid boards`** means one or two of the four are missing. The
screen names each one by where it sits, seen from the play surface, plus its
address, like `lower right 0x31`. The others light up in their own colors: upper
left blue, upper right white, lower left magenta, lower right green. The dark
quarter is your suspect.

The message goes dark after 10 seconds to spare the OLED, unless the knobs
themselves are missing. Turn or press any knob to read it again.

On a Raspberry Pi this can also happen, very rarely, after days or weeks without
a break. The Orange Pi doesn't do that one.

### `CAN'T START`: my saved settings won't load

The instrument can't read one of its saved files. Right after an update, your
patch or settings may just be too old (last saved before 0.9.7): don't press
anything, and after a minute or two the board goes back to the old version by
itself. There, [save both again](updates.md#presets-from-before-097) before you
update. Otherwise:

1. The screen picks a choice for you: **Last backup** if a recent backup of your
   patch still loads, otherwise **Restore factory**. Turn a knob to change it.
2. Press to restore. Only the unreadable file is replaced, and the old one stays
   beside it as `….broken-<date>`. Presets, samples and recordings aren't
   touched.

If you'd rather look first, choose **Shut down** and check the SD card on a
computer.

- `Restore failed.` / `Check the SD card.`: the card wouldn't take the write.
  Shut down and check it.
- `Still won't load.`: the restored file doesn't load either. Try another
  choice.

The screen goes dark after 10 seconds, unless the knobs themselves are missing.
Turn or press any knob to wake it; that first turn or press does nothing else.
More in [backup and restore](data-backup-restore.md).

### `AUDIO NOT READY`

Give it a minute. Octessera retries about every 30 seconds, and a hiccup at
startup usually clears itself. If the screen stays for a few minutes:

1. Unplug the power, check that the DAC sits firmly in its socket, and plug the
   power back in.
2. If it still comes back, the audio setup on the card is the likely culprit.
   [Back up your patches](data-backup-restore.md), then [reflash the
   image](hardware/flash-and-first-boot.md).

### `STARTUP DELAYED`, `STARTUP FAILED` or `OLED NOT READY`

The instrument didn't finish starting. `STARTUP DELAYED` often clears by itself,
so give it a minute. If it stays, or you see one of the other two (Orange Pi
only), unplug the power and plug it back in.

If it keeps coming back, [SSH in](hardware/setup-portal.md#logging-in-with-ssh)
and run `journalctl -u octessera.service --no-pager`. The last lines say what
went wrong.

### `CAN'T SAVE`

Your patch, preset, settings or a backup copy weren't written, most often
because [the card is full](#the-card-is-full). If it says
`A preset with that name exists.`, pick another name.

### `CAN'T LOAD`

A preset, your saved patch or the settings file is damaged, or the preset is too
old, or a newer version saved it and you've rolled back since. What you're
playing hasn't changed.

- **After a rollback:** **Rollback** again takes you forward to the version that
  can open it.
- **A preset last saved before 0.9.7:** this version refuses it and leaves it
  as it is. It needs a save on 0.10.0, [before you
  update](updates.md#presets-from-before-097).
- **Damaged file:** [restore it from your
  backup](data-backup-restore.md#restore-onto-a-board). If other presets load,
  only this one is affected.

### `AUDIO TROUBLE`

The audio output stopped, usually because it went away. Check that the DAC sits
firmly (power down first if it needs pushing) and the cable is in its jack, or
for USB audio, the cable to the computer. Then press *Play*. If it keeps coming
back, use `System > Reboot`. If the board then says `AUDIO NOT READY`, see
[above](#audio-not-ready).

### Restore messages

| Message | What happened | What to do |
|---|---|---|
| `Restore failed`, `Nothing was changed.` | The restore went wrong, perhaps for lack of space. Your data is exactly as it was. | Press *Main* on **Close**, free some space and try again. |
| `Restore failed`, `Data may have changed. Old data kept as a backup.` | It got further before it failed. The copy it took of your data first stays on the card. | The same. Keep your downloaded backup file until you're happy. |
| `Restore blocked`, `Earlier restore unfinished.` | An earlier restore was interrupted, for example by a power cut. Nothing changed this time. | Press *Main* on **Close**, restart Octessera so it can tidy up, then try again. |

If the board is full of samples and recordings, see [this
entry](#a-restore-fails-on-a-board-full-of-samples-and-recordings). [Restore
onto a board](data-backup-restore.md#restore-onto-a-board) has the whole
procedure.

### Other messages

| Message | What happened | What to do |
|---|---|---|
| `SD card repaired` | The SD2 card was pulled, powered off or unplugged from a computer mid-write, and has been tidied up. Your [samples](samples.md) are back, but a file being written at that moment may be missing. | Nothing. Press *Main* to close it. |
| `SAMPLE TROUBLE` | The [sample](samples.md) is gone, can't be read or is too long (about two minutes), or the folder couldn't be read. | Check that the SD2 card is in and shows up. Put the file back, pick another, or trim it on your computer. |
| `MIDI TROUBLE` | The [MIDI](midi.md) device or cable went away, or the list of outputs couldn't be read. | Check the cable and the device's power, reconnect, and pick the device again under `System > MIDI > MIDI Gear`. Send `System > Panic` if notes hang. |
| `CAN'T RECORD` | The take couldn't be written, most often because [the card is full](#the-card-is-full). | Make room and record again. See [interrupted takes](recording.md#interrupted-takes). |
| `CAN'T DELETE` | The [preset](saving.md) couldn't be removed. The card is probably full, locked or failing. | Try again. If it keeps failing, back up with `System > Maintenance > Backup / Restore` and check the card on a computer. |
| `CAN'T RENAME` | Another [preset](saving.md) has that name, or the card refused the write. | Pick another name or delete the other preset. For the card, see [the card is full](#the-card-is-full). |
| `CAN'T RESET` | `Factory System` couldn't write the factory settings, so the old ones are still in use. | See [the card is full](#the-card-is-full), then try again. |
| `PRESET LIST` | The presets couldn't be listed just now. A preset named in the message did save. | `System > Presets > Refresh List`. If it keeps failing, see [the card is full](#the-card-is-full). |
| `SAVED COPIES` | The [saved copies](saving.md#get-an-older-version-back) couldn't be listed. | Check the SD card, then open the list again. |
| `SETUP PORTAL` | The hotspot or setup page couldn't start or finish. | Check that Live Show Mode isn't running, then open the [setup portal](hardware/setup-portal.md) again. |
| `UPDATE` | The board couldn't fetch or check the [update](updates.md), usually a network hiccup. You're still on the version you had. | Check that Wi-Fi is On and Live Show Mode isn't running, then try **Apply** again. |
| `DATA TRANSFER` | A [backup or restore](data-backup-restore.md) transfer stopped partway, usually a dropped Wi-Fi connection or a full card. Nothing changed on the board. | Start `Backup / Restore` again. If your computer shows a number, look it up [here](#a-backup-or-restore-answers-an-http-error). |
| `OOPS` | Something failed that has no message of its own. The bottom line names the operation. | Try again. If it repeats, note that name and check the log [over SSH](hardware/setup-portal.md#logging-in-with-ssh). |

Nothing here fits? If it's about the hardware, stop before you change any
wiring, and go back to [safety and power](hardware/safety-and-power.md), [flash
and first boot](hardware/flash-and-first-boot.md) or [USB
roles](hardware/usb-roles.md), whichever is closest.
