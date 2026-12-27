# Samples

Samples are short recordings you play from the grid: a snare, a loop, someone
saying "Excuse me". About 300 come with Octessera, and you can add your own.

## Play a sample

1. Pick an instrument slot in `Shape` and set its **Type** to `Sampler`.
2. Under `Sampler`, choose a **Sample Slot**. A Sampler has eight, so it can
   hold a whole kit.
3. Open **Edit** and then **S1 Browse** (the number is your Sample Slot). Turn
   *Main* to look around, press *Play* to hear the highlighted sample, and click
   to load it.
4. Go back, click **Assign** and press the grid tiles that should play it.
   *Back* finishes.

Keep going back to the same folder? Open it in the browser and choose **Set
Favorite**. From then on the main samples folder, at the top of the browser, has a
shortcut to it, marked with a star.

Tuning, accents, loops and the rest are in [Changing the
sound](sound.md#drum-and-sampler-tiles-are-stamps).

## Add your own

Samples must be WAV files, up to about two minutes long in stereo or four in
mono. They play in mono either way.

Where to put them depends on what you play on:

- **Desktop simulator:** copy them into the samples folder. On Windows that's
  `%APPDATA%\octessera\samples`, on Linux `~/.local/share/octessera/samples`. In
  the sample browser you'll find them under `User data`.
- **Raspberry or Orange:** the easiest way is a [second SD
  card](#use-a-second-sd-card) in the instrument. You can also copy them [over
  the network](#copy-over-the-network).

## Use a second SD card

The OLED board has a microSD slot of its own, separate from the card the
instrument starts from. A card in there (the menu calls it SD Card 2, or SD2) is
only for samples.

1. Format it as FAT32 or exFAT, with a single partition.
2. Copy your WAVs into a folder called `octessera/samples` on the card.
3. Put the card into the OLED's slot. After a couple of seconds it shows up in
   the sample browser as `SD card`.

You can swap the card while you play. Samples already loaded carry on without
it, and the others come back when the card does. Just never pull it during a USB
transfer.

### Fill the card over USB

The card can stay in the instrument while you copy files from a computer. This
works on the Orange, over the right USB port (two dots), and on the Raspberry
with `System > Connections > USB To` at Computer. [USB
roles](hardware/usb-roles.md) has the cables.

1. Turn off `System > Audio > USB Audio` and set `System > MIDI > MIDI
   To` to MIDI Gear (Orange) or Off (Raspberry). Stop any recording.
2. Choose `System > Connections > SD Card 2 > Start Transfer`. The music stops,
   and the card appears on your computer as a drive.
3. Copy your files. It's slow, about 0.75 MB per second, so a big sample pack is
   a good moment for a cup of tea.
4. **Eject the drive on the computer first**, then press *Back* on the
   instrument to end the transfer.

Don't pull the cable while files are still copying, or you may lose them.

## Copy over the network

If you're comfortable with [SSH](hardware/setup-portal.md#logging-in-with-ssh),
you can put samples on the instrument's main card.

- **Raspberry:** copy them to `/home/pi/samples`.
- **Orange:** the samples folder belongs to the instrument itself, so copying
  straight into it is refused. Copy the files to your home folder first, then
  run this there. It asks for your device password.

  ```sh
  sudo install -m 0644 -o octessera-runtime -g octessera-runtime *.wav /var/lib/octessera/samples/
  ```

## If a sample is missing

A slot that shows `N/A-<name>` can't play its sample: the file isn't on this
device, is damaged, or is too long. Put the file back or pick another one. The
rest of the instrument keeps playing.

## Where the bundled samples come from

They're from the
[stargate-sample-pack](https://github.com/stargatedaw/stargate-sample-pack),
which is free to use without attribution. I'm mentioning it anyway, because it's
lovely.
