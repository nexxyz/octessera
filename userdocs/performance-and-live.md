# Performance and live shows

How much a patch can hold, how quick the instrument feels, and how to keep the
board quiet in front of an audience.

## Practical performance

These are planning targets for dense patches: what each mode carries
comfortably with room to spare. The hard limit the mode sets is higher: the
Raspberry plays at most 64 synth voices in Latency and 80 in Capacity, the
Orange 96 and 128 (the desktop simulator plays as an Orange in Latency).
Sampler voices have their own pool with the same limit, since a sample voice
costs only a fraction of a synth voice, though Polyphony's fixed and Auto
budgets count both pools together: only with None can each fill up on its own.
Any one instrument gets at most a quarter of its pool, whatever the Polyphony
setting.

| Board and Perf. Mode | Synth voices | Sample voices | Bus FX | Global FX |
|---|---:|---:|---:|---:|
| Raspberry, Latency | 32 | 16 | 8 | 2 |
| Raspberry, Capacity | 48 | 32 | 8 | 2 |
| Orange, Latency | 48 | 24 | 8 | 2 |
| Orange, Capacity | 48 | 32 | 12 | 2 |

Voice counts are totals across all eight instrument slots, with some headroom
kept back. Behaviors, samples and effects all eat into it, and
**System > Audio > Polyphony** can steal the quietest voices (samples included) as load rises. The menu
will happily let you fill all twelve bus FX slots on either board; this table
is the polite suggestion.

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
