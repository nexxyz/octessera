# Recording audio and video

Octessera can record what it plays, either as sound alone or as a little video
of the instrument with the sound attached. Takes start and stop under
`Play > Recording`, right next to the rest of your performance; how long one
may run is set under `System > Recording`.

## Start and stop

| Row | What it does |
|---|---|
| **Max Time** (System) | Upper limit for either kind of take, 1 to 120 minutes (default 10). The take stops and saves itself when it's reached. |
| **Rec Audio** | Records the final stereo mix as a WAV file: 44.1 kHz, stereo, 16-bit. |
| **Rec A+V** | Records an AVI with the same stereo sound plus a 272 x 128 picture at 20 fps. |
| **Stop** | Ends the take and finishes the file. |

Want to start a take without leaving the grid? Highlight `Rec Audio` (or any of
the three) and press Fn + click an Aux encoder, and that click runs it from
then on. A Faders action tile can hold them too.

The video is lossless: the OLED on the left, the four keys in the middle and
the grid on the right as chunky blocks, at full brightness whatever your
brightness settings, with picture and sound in step.

Watching a take in VLC? Set `Video > Deinterlace` to **Off**, or the tiny
pixel text comes out torn and smeared. Most other players get it right on
their own.

External MIDI instruments aren't in either recording; record the other device
separately. Want the notes rather than the audio? See
[Send the internal sounds too](midi.md#send-the-internal-sounds-too).

While a take runs, a small red disc pulses in the bottom right of the OLED.
Afterwards it says `Recording saved` when you stopped it, `Max time: saved` when
it stopped itself at Max Time, or `Recording incomplete` if audio was
dropped. `Max size: cut short` means an Audio+Video take hit the 3.5 GB file
cap; everything up to then is saved. Stop with no take running just says
`No recording to stop`.

The OLED still goes to sleep on its usual `System > Display > OLED Sleep`
timer during a take, and the video shows it asleep. Set OLED Sleep to 0
(always on) for a session where you want the screen in every frame and you're
there to play.

Press Stop before rebooting or shutting down. Never pull the power, the
recording storage or the board's microSD card while a take is running.

## Where files land

| Host | Audio (WAV) | Audio+Video (AVI) |
|---|---|---|
| Desktop | `Music/Octessera/recordings/` | `Music/Octessera/screen-recordings/` |
| Raspberry Pi | `/home/pi/recordings/` | `/home/pi/screen-recordings/` |
| Orange Pi | `/var/lib/octessera/recordings/` | `/var/lib/octessera/screen-recordings/` |

On the desktop, `Music` is your system's music folder. On the boards, the
[backup export](data-backup-restore.md) with media included carries your
recordings off the board too.

## Interrupted takes

Existing takes are never overwritten. An `.incomplete.wav` or `.incomplete.avi`
file finished, but with dropped audio. After a power cut, the next start
rescues the unfinished take as `.incomplete` too (a `.partial` file is one
still waiting for that); a long one can take a minute to turn up.

## Playing the result

WAV files open in Audacity, any DAW, VLC, `ffplay` and most everyday audio
tools. For an Audio+Video AVI, try VLC, mpv or `ffplay`. Some video editors
don't read PNG-frame AVIs; convert first with FFmpeg:

```sh
ffmpeg -i take.avi -c:v libx264 -crf 12 -pix_fmt yuv444p -c:a aac take.mp4
```

or keep it pixel-exact with `-c:v ffv1` instead.
