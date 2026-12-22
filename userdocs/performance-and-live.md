# Performance and live shows

How much a patch can hold, how quick the instrument feels, and how to keep the
board quiet in front of an audience.

## Practical performance

These are planning targets for dense patches: what each mode carries
comfortably with room to spare.

| Board and Perf. Mode | Synth voices | Sample voices | Bus FX | Global FX |
|---|---:|---:|---:|---:|
| Raspberry, Latency | 32 | 16 | 8 | 2 |
| Raspberry, Capacity | 48 | 32 | 8 | 2 |
| Orange, Latency | 48 | 24 | 8 | 2 |
| Orange, Capacity | 48 | 32 | 12 | 2 |

Voice counts are totals across all eight instrument slots, with some headroom
kept back. Behaviors, samples and effects all eat into it. The menu
will happily let you fill all twelve bus FX slots on either board; this table
is the polite suggestion.

A note has to get past two layers of limits before it sounds:

1. **Max Voices** on its instrument (Shape, 1 to 64, 8 to start). Eight
   is a full row of tiles, say a scanning line; 64 is the whole grid lit up.
   Eight synths at 8 each make 64, more synth voices than the table above
   plans for on any board, so when everything plays at once the next layer
   decides.
2. **System > Audio > CPU Guard**, the budget all instruments share
   (samples included). `Max 32` and `Max 64` are fixed counts that ignore
   the load. `Weak`, `Medium` and `Strong` play as many voices as the board
   keeps up with: when the load climbs past their start point they let the
   quietest voices fade, and once things calm down they let more back in.
   Strong starts earliest, so it is the safe pick for shows. Each board and
   Perf. Mode has its own start points, measured on the real thing. In
   Latency a sudden pile of notes gets trimmed almost at once, within a few
   milliseconds; Capacity watches the load over about a quarter of a second,
   so it trims a moment later. Effects count toward the load as well: if your
   FX alone keep the board above the start point, Weak to Strong stay at
   their minimum of 8 voices until you lighten the FX.

   Weak, Medium and Strong also learn from mistakes. If the board ever falls
   behind and you hear a crackle or a short dropout, the quietest notes are
   cut at once, whatever the load was. If the board was working close to the
   start point when it happened, CPU Guard also starts trimming a little
   earlier for that patch. One stray hiccup, even a stutter that runs for a
   second or two, only nudges it; if it happens again, CPU Guard from then on
   stays a bit below the load that tripped it, so the same hiccup does not
   keep coming back.
   What it remembers is a load, not a number of notes: lighten the patch and
   more voices fit under it again. Editing the patch keeps what it learned; it
   forgets when you load a patch, change CPU Guard or change Perf. Mode, and
   works it out again if it has to. The first time it
   happens after a patch load (not counting the first couple of seconds, since
   loading itself can cause a hiccup), an **Audio Overload** popup tells you: "CPU
   limit reached, so the quietest notes were cut. Try fewer effects or notes
   at once, or System > Audio > CPU Guard > Strong to cut earlier." On
   Strong it suggests lowering Max Voices in Shape > I1-I8 instead. On
   `Max 32`, `Max 64` or `Off` nothing gets cut for it, and the popup says
   so: "CPU limit reached. System > Audio > CPU Guard > Medium or Strong
   cuts the quietest notes to keep the sound clean." Turn the main encoder
   to scroll it, press Main or Back to close it; the music keeps playing
   meanwhile.

Behind both, the sound engine never plays more than 256 synth and 256 sample
voices; that's the very last line. `Off` switches CPU Guard off:
only Max Voices and that 256 hold, so a heavy patch can crackle and stutter.
The menu asks before it lets you pick it.

How quick does it feel? With `System > Audio > Perf. Mode` set to Latency, the
audio buffering (the output buffer plus one block of the sound engine) adds
about 4 ms on the Orange and 9 ms on the Raspberry. Capacity shares the work
across two cores and renders ahead, which makes it about 12 ms on the Orange
and 17 ms on the Raspberry: fine for most playing, though you may feel it on
fast finger drumming. Reading a pad press adds a couple of milliseconds on top
of either. Changing the mode restarts just the Octessera app, a few seconds of
silence.

## Playing in front of people

The board runs a few housekeeping jobs on a timer (log rotation, SD card
trim, temp-file cleanup). They don't disturb the sound, but before a show you
can postpone them with **System > Live Show Mode > Start 48h**:

- It asks first, because it also switches Wi-Fi off: no SSH, no updates, no
  setup portal, and nothing on the network can poke the board mid-song.
  Bluetooth keyboards and speakers keep working.
- It lasts 48 hours of switched-on time; a reboot doesn't cancel it and time
  switched off doesn't count, so a show packed into its case overnight picks
  up where it left off. Then Wi-Fi comes back by itself. **End** finishes
  early.

To keep Wi-Fi off for good, set **System > Connections > Wi-Fi > Wi-Fi** to
Off. It stays off through reboots (no SSH, no updates) until you switch it
back on or open the Setup Portal (outside a show).

Do maintenance before the show, not during it: updates, `apt` over SSH,
copying big files onto the board. On the Raspberry especially, heavy work next
to the music can cause crackles. Plug the HDMI screen in before you start
playing, too; on the Orange, plugging it in mid-song can nudge the timing for
a moment.

One more thing: don't run `apt upgrade` on the board. Octessera boots its own
tuned kernel, and a stock kernel or bootloader package sneaking in can leave
you with a board that makes no sound, or doesn't boot at all. The boards hold
those packages back; please don't go fishing with
`--allow-change-held-packages`. Octessera updates come through
**System > Maintenance > Updates** or a fresh image.
