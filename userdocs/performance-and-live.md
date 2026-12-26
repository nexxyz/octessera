# Performance and live shows

Taking Octessera on stage, or building a patch that makes it sweat? This page is
about getting through both without crackles.

For the pages you play with your hands, see [Play pages](play.md).

## Playing in front of people

Before the show:

1. **Do your maintenance early.** Finish updates and big file copies well before
   you play. On the Raspberry especially, heavy work next to the music can cause
   crackles.
2. **Plug in the HDMI screen**, if you use one. On the Orange, plugging it in
   mid-song can nudge the timing for a moment.
3. **Set `System > Audio > CPU Guard` to `Strong`.** If a patch gets too heavy,
   it fades the quietest notes early.
4. **Start Live Show Mode**: `System > Live Show Mode > Start 48h`.

Live Show Mode postpones the board's own housekeeping and switches Wi-Fi off, so
nothing on the network can poke the board mid-song. Bluetooth keyboards and
speakers keep working, but there's no SSH, no updating and no setup portal until
it ends.

It lasts 48 hours of switched-on time. Restarting doesn't end it, and time in
the case doesn't count, so you can start it at home the night before. Wi-Fi
comes back by itself afterwards, or right away with **End**.

To keep Wi-Fi off for good, set `System > Connections > Wi-Fi > Wi-Fi` to Off.
It stays off until you switch it back on or open the Setup Portal.

## If it crackles

The board has more to do than it can manage. In this order:

1. Set `System > Audio > CPU Guard` to `Strong`.
2. Thin the patch out: fewer effects, fewer notes at once, or a lower
   [Max Voices](sound.md#max-voices) on the busiest instrument.
3. Set `System > Audio > Perf. Mode` to Capacity. It carries more but
   [reacts a little later](#how-quick-it-feels).

If the crackles come from the board itself, an **Audio Overload** popup tells
you so, and what to try. The music keeps playing meanwhile; click *Main* or
press *Back* to close it. You get it once after loading a patch, not at
every crackle.

## Practical performance

How much fits into a patch? This much runs comfortably, with some room to
spare:

| Board and Perf. Mode | Synth voices | Sample voices | Bus FX | Global FX |
|---|---:|---:|---:|---:|
| Raspberry, Latency | 32 | 16 | 8 | 2 |
| Raspberry, Capacity | 48 | 32 | 8 | 2 |
| Orange, Latency | 48 | 24 | 8 | 2 |
| Orange, Capacity | 48 | 32 | 12 | 2 |

A voice is one sounding note (with [Unison](sound.md#unison), each copy counts),
and the numbers are totals across all eight instruments. The menu will happily
let you fill all twelve bus FX slots on either board; the table is the polite
suggestion.

### Who decides which notes play

**Each instrument has a limit.** That's its **Max Voices** in Shape, from 1 to
64. It starts at 8, which is one full grid row of tiles.

**All instruments share a budget.** That's `System > Audio > CPU Guard`. It
starts on `Medium`; when there are too many notes, the quietest go first:

| CPU Guard | What it does |
|---|---|
| `Weak`, `Medium`, `Strong` | Plays as many voices as the board keeps up with, and lets more back in once things calm down. `Strong` steps in earliest, `Weak` latest. |
| `Max 32`, `Max 64` | A fixed number of voices, however busy the board is. |
| `Off` | No shared budget. A heavy patch can crackle and stutter, so the menu asks before it lets you. |

Effects count as work too. If your effects alone are too much, `Weak`, `Medium`
and `Strong` go down to 8 voices and stay there until you lighten the effects.

These three also learn. If the sound still drops out, they cut the quietest
notes at once and may step in a little earlier for the rest of that patch. They
forget it when you load a patch or change CPU Guard or Perf. Mode.

Whatever you set, there are never more than 256 synth and 256 sample voices.

## How quick it feels

`System > Audio > Perf. Mode` trades quick fingers (Latency) against big
patches (Capacity). The menu shortens them to `Lat` and `Cap`. This is the delay
the audio adds:

| Perf. Mode | Orange | Raspberry | Good for |
|---|---:|---:|---|
| Latency | about 4 ms | about 9 ms | Playing by hand, finger drumming |
| Capacity | about 12 ms | about 17 ms | Dense patches; you may feel it on fast finger drumming |

Reading a press on the grid adds a couple of milliseconds to either. Changing
the mode restarts the Octessera app, so expect a few seconds of silence.

## Please don't run `apt upgrade`

If you like to tinker over SSH: Octessera starts its own tuned kernel. A stock
kernel or bootloader package can leave you with a board that makes no sound, or
doesn't start at all. The boards hold those packages back, so please don't force
them with `--allow-change-held-packages`.

Use `System > Maintenance > Updates` or a fresh image instead; see
[Updates](updates.md).
