# Recording audio and video

Caught a good moment? Octessera can record what it plays, as sound alone or as a
small video of the screen and grid with the sound attached.

## Record a take

1. Open `Play > Recording`.
2. Click **Rec Audio** for sound, or **Rec A+V** for sound and video. A small
   red disc pulses in the bottom right of the screen while the take runs.
3. Play.
4. Click **Stop**. When the toast says `Recording saved`, the file is ready.

A take stops and saves itself after 10 minutes. Change that with
`System > Recording > Max Time`, from 1 to 120 minutes.

> **Stop the take before you switch off, reboot or shut down.** Never pull the
> power or the microSD card while a take is running.

**Keep your hands on the grid.** Highlight **Rec Audio**, **Rec A+V** or
**Stop**, then hold *Fn* and click an *Aux* knob. From then on, clicking that
knob does it. A [Faders](play.md) action tile can do the same.

**For video, keep the screen awake.** When the instrument's screen goes to
sleep, the picture goes black. Turn `System > Display > OLED Sleep` down to `Off`
for the session, and back up afterwards, because the screen can burn in.

## What gets recorded

| | Sound | Picture |
|---|---|---|
| **Rec Audio** | WAV: 44.1 kHz, stereo, 16-bit | None |
| **Rec A+V** | The same | AVI: the screen, the four keys and the grid at 272 x 128 pixels, 20 frames a second, lossless |

You get the final mix, exactly as it leaves the instrument. Synths you play over
MIDI aren't in it, so record those separately. If you want the notes instead of
the sound, [send them to your DAW](midi.md#send-the-internal-sounds-too).

## Where files land

| Playing on | Audio | Audio and video |
|---|---|---|
| Desktop simulator | `Octessera/recordings` in your Music folder | `Octessera/screen-recordings` in your Music folder |
| Raspberry | `/home/pi/recordings/` | `/home/pi/screen-recordings/` |
| Orange | `/var/lib/octessera/recordings/` | `/var/lib/octessera/screen-recordings/` |

To get them off a board, make a [backup that includes
media](data-backup-restore.md#back-up-a-board). A new take never overwrites an
old one.

## Play and edit the files

WAV files open in just about anything. For the video, try VLC or mpv. In VLC,
set `Video > Deinterlace` to **Off**, or the tiny pixel text comes out torn.

Some video editors can't read the AVI. Convert it first with FFmpeg:

```sh
ffmpeg -i take.avi -c:v libx264 -crf 12 -pix_fmt yuv444p -c:a aac take.mp4
```

To keep every pixel exact, use `-c:v ffv1` in place of
`-c:v libx264 -crf 12 -pix_fmt yuv444p` and name the result `take.mkv`.

## Interrupted takes

When a take ends by itself or something goes wrong, you still get a file:

| You see | What happened |
|---|---|
| `Max time: saved` | The take reached Max Time. It's complete. |
| `Max size: cut short` | A video reached the 3.5 GB limit. Everything up to then is saved. |
| `Recording incomplete`, and a file ending in `.incomplete.wav` or `.incomplete.avi` | Some sound was dropped along the way. The rest is there. |
| `Couldn't finish the recording. Going ahead anyway.` during a Shutdown, Reboot or restart | The SD card took too long or is full. What was written so far stays on the card as a `.partial` file, see below. |
| A file with `.partial` in its name | The power went, or the take couldn't be finished. The next start rescues it as an `.incomplete` file, which can take a minute for a long one. |
