# MIDI: knobs, keyboards and other gear

Octessera talks MIDI both ways. A controller's knobs can steer parameters, a
keyboard can play the layers, and MIDI slots can play synths and drum
machines on the other end of a cable.

## Connect

1. Switch on `System > MIDI > MIDI Active`.
2. Pick your device under `System > MIDI > MIDI Host > MIDI In` (and
   `MIDI Out` for gear you want to play). On the Raspberry that row only
   appears with `System > Connections > USB Role` set to Host; on the Orange,
   plug into the one-dot port and keep `System > MIDI > USB MIDI` off. For a
   computer instead, switch on `System > MIDI > USB MIDI` and use the
   computer port. [USB roles](hardware/usb-roles.md) has the wiring.

A pick shows a toast with the port's name (`MIDI Out: <name>`), and the list
marks the picked port with `▸`. If the board can't open it, you get
`MIDI Out failed` (or `MIDI In failed`) instead and no mark in that list. A device you
picked stays picked while it's unplugged and reconnects when it comes back; if that
reconnect fails, `MIDI Out lost` (or `MIDI In lost`) pops up and the mark stays, so you
know which device to wiggle. Got two identical devices? Once the board has seen them side by
side, unplug the picked one and it waits for it rather than grabbing its twin. But if only one
of them is plugged in at boot, or you unplug and replug the twin while the picked one is away
(wherever it lands), the board takes that one as the pick, because without serial numbers it
can't tell the two apart. If both turn up at the same moment at addresses neither had before
(a hub re-enumerating, say, or other USB gear grabbing their old ones at boot), neither
connects; just pick yours again. If one shows up a beat before the other, that early bird
becomes the pick. If they swap addresses, the one sitting at your saved address wins. Switching `USB MIDI` on works like a pick too: if the computer
port hasn't shown up after about ten seconds, you get `MIDI Out failed` (or `MIDI In failed`).
If the computer port goes away later and isn't back within about ten seconds, you get
`MIDI Out lost` (or `MIDI In lost`).

## Knobs and faders: MIDI CC In

`Link > Mappings > MIDI CC In` has eight slots, **CC1** to **CC8**, that let a
controller's knobs and faders move parameters, much like the XY pad does.

1. In a slot, press **Learn** and wiggle the knob you want. The slot takes its
   CC number and channel (`CC1: learned CC 74 ch 1`). *Back*, or ten seconds
   of silence, cancels. You can also set **CC** and **Channel** by hand; `any`
   listens on every channel. The **CC** row also offers **PB** (pitch bend) and
   **AT** (channel pressure), for a bend wheel or a pressure-sensitive keyboard.
   PB is read at 14 bits, so a target with fine steps (a wide range like Bend or
   BPM) follows the wheel closely, while a stepped row still moves in its own
   steps.
2. Pick a **Target** and narrow it with **Range Min** and **Range Max**. The
   knob's full turn sweeps that range, and **Invert** turns it around.

The parameter stays where the knob left it. The mappings save with the patch,
but a freshly loaded patch keeps its saved values until you touch a knob, so
nothing jumps on load. Whatever a knob sets is saved with the patch, just
like turning the encoder. A "reset all controllers" button (CC 121), or
clearing the Target, lets go of the knob and leaves its parameters where they
are.

Switches and lists (on/off, a choice of modes) take one driver at a time. If
an XY slot or another CC already has one, you get
`Already on another control. Clear that first.`

## Keyboards: play the layers

A keyboard's MIDI channel picks the layer: channel 1 plays L1, up to channel 8
for L8, each on that layer's **Live Inst**. Channels 9 to 16 are ignored, so a
keyboard sending drums on channel 10 won't wander in by accident.

- Keys sound the moment you hit them, with your velocity as the layer's
  [Intensity](link.md#intensity-how-hard-a-tile-plays) (out of the box that is
  your velocity, untouched), shaped by the instrument's Vel Curve and Vel
  Scale like any other note. The key you play is the note you hear:
  the layer's scale and pitch steps stay out of it.
- The layer's Arp joins in while you hold a key, and the Retrig of the Delay
  Stamp on the tile your note maps to repeats it. Delay Stamps never make a
  key wait.
- Play's Transpose leaves the keyboard alone unless you turn on
  `System > MIDI > In Transp.`
- The Trigger Gate never gets in the way: a layer at `0%` still plays your
  keys, and closing the gate leaves the ones you hold ringing until you let go.
- `hold` and `oneshot` slots treat a key like a finger on the grid: see
  [playing by hand](link.md#playing-by-hand).
- A Drum slot plays the voice whose Sound has that General MIDI note (kick
  36, snare 38, closed hat 42 and so on). A Sampler plays its slots 1 to 8 on
  notes 36 to 43. Where a tile is stamped with that voice or sample, the key
  plays it as that pad, with its Tune and Level, just like a finger on it; with
  In Transp. on, Follow Transp. moves it too. One difference: the key picks the
  pad, not a pitch, so Follow Pitch leaves it at the pad's own pitch.
- The pitch bend wheel on a channel bends that layer's Live Inst: a synth, FM,
  plucked, sampler or drum slot moves by its **Bend Range** (`Shape > I<n> >
  Bend Range`, 2 semitones unless you say otherwise, up to 24; at 0 the wheel
  bends no pitch and is free to drive a target through a CC In slot listening
  to PB, and its MIDI copy stays straight), and a `MIDI Inst.` slot passes the wheel on to its own channel
  untouched while Notes Thru is on. The sustain
  pedal holds the keys you let go of until you lift it (drums ignore it).
  Reset All Controllers, Notes In off and MIDI Active off put the wheel back
  to center and lift the pedal. Panic and loading a patch also bring the Bend
  rows, the Transpose bend strip and a Link Bend lane's last bend home, so every slot (and any gear on a
  `MIDI Inst.` channel) is back at no bend (an LFO on a Bend row keeps
  swinging around 0, though); Stop leaves the wheel, rows and strip alone and
  only lets an internal instrument shake off a Link Bend lane's last bend,
  on its Send MIDI copy too (a `MIDI Inst.` keeps whatever it got, unless a Send MIDI copy shares its channel). Bend a `MIDI Inst.`
  while MIDI is off and the gear catches up once MIDI is back on. Panic also
  sends every bend again, in case your gear lost track of it, and tells all 16
  MIDI channels All Sound Off, Reset All Controllers and All Notes Off, so a
  stuck wheel, pedal or knob position on your gear gets cleared too.
- Stop, Panic, loading a patch and switching MIDI Active or Notes In off let
  go of every key still held. Pause doesn't: a key you're still holding keeps
  playing.
- Not in the mood? `System > MIDI > Notes In` off ignores the keys and keeps
  the knobs. It's a device setting, so it stays put when you load a patch.

If your keyboard sends Active Sensing (many do, quietly, several times a
second) and its cable comes out mid-chord, the held keys let go within about a
third of a second instead of droning on. A keyboard's All Sound Off, All Notes
Off or other channel mode message (CC 120, 123 to 127) lets its held keys go the
same way, and so does unplugging the keyboard or picking another MIDI In.

Gear that echoes notes straight back is handled for you: when MIDI In and
MIDI Out are the same device (or the USB cable to a computer), a note or CC
that comes back within a quarter of a second on a channel and key (or
controller, with the same value) Octessera just sent out is ignored; a bend
wheel or pedal you move yourself still gets through. The catch is that you won't
hear that very key if you play it inside that quarter second. With In and Out
on different devices nothing can echo, so every key you play counts.

### Recording a keyboard into a Looper

An overdubbing `looper` layer records the keys on its channel as tile presses,
on the tile its Link would play that note from. Drum, Sampler and MIDI Drum
slots use a tile stamped with the voice, sample or note you hit. A key no tile
can play still sounds; it just isn't recorded.

The Looper keeps the tile, how long you held the key and how hard you hit it,
not the note. That goes for drums too: a hit still rings out on its own, unless
the slot's **Note Off** is on `cut`, and then the loop cuts it where you let go. On replay
the tile goes through the layer's Link as it is then, so a chord note set or
an Arp turns one key into a chord or arpeggio, and a new scale moves the
recording to new notes. Handy, or a happy accident, depending on the day. See
[Looper recording](behaviors.md#looper-recording) for timing.

## Play outboard gear

A `MIDI Inst.` slot sends notes to external gear instead of making sound.
Switch on its **Enabled**, then set **Channel** and **Velocity**. A plain note
from the layers goes out at that **Velocity**. A tile that plays harder or
softer (a Sequencer tile at High or Low, a behavior with
[strengths of its own](link.md#intensity-how-hard-a-tile-plays), the layer's Intensity rows, an X/Y
Velocity lane) goes out louder or softer in proportion. The yardstick is 96 and
the ceiling is 127, so with **Velocity** at 96 or more the hardest tiles already
send the maximum. The slot's own **Vel Scale** and **Vel Curve** have the last
word, just like the internal instruments. Binding **Velocity** to an Aux or a
fader works too. Keys passed on with **Notes Thru** keep the velocity you played them with
(the layer's Intensity and the slot's Vel Scale still apply). A slot sends
nothing until both **Enabled** and `System > MIDI > MIDI Active` are on, and
MIDI never passes through the internal effects. Two slots on one channel share
the synth on the other end, so give each slot its own channel if their notes
trip over each other.

### MIDI Drum tiles are stamps too

A `MIDI Drum` slot works like a Drum kit whose sounds live in another box.
Set **Note** (it shows the note and General MIDI drum name, like
`38 D2 Snare`) and **Pad Vel**, click **Assign** and press tiles, with the
usual *Shift* row and *Shift* + *Fn* column tricks. *Back* finishes.

A stamped tile sends its note and velocity on the slot's **Channel** (10, the
usual drum channel, unless you change it) and lets go after **Gate**. Link's
Intensity, X/Y Velocity and the slot's Vel Scale nudge that velocity just as they do
a MIDI Inst.'s. Turn
Gate all the way down, past 10 ms, to `Off` for drum boxes that would rather
not hear note-offs, or set **Gate Mode** to `note` and the Gate becomes a note
length that follows the tempo, just like a MIDI Inst.'s.
Tiles you didn't stamp stay quiet, which makes it easy to leave holes in a
pattern. If nothing happens, check that the drum machine is listening on the
same channel.

### Send the internal sounds too

Out of the box only the MIDI slots talk to MIDI out. Set
`System > MIDI > Send MIDI` to `All` and the Synth, FM, Plucked, Drum
and Sampler slots send their notes, filter moves (CC 74 and 71) and bend too,
each on its slot's channel (slot 1 on
channel 1, and so on), while still playing here. Drums send the General MIDI
note of their voice and Sampler slots notes 36 to 43, as short 100 ms notes.
Handy for doubling a part on outboard gear, or for recording the notes in a
DAW. Muting a slot in Play Mix silences its MIDI copy too.

### Notes Thru

`MIDI Inst.` and `MIDI Drum` slots ignore the keyboard unless you turn on
`System > MIDI > Notes Thru`. With it on, enabled MIDI slots pass your keys on
to their own channel, and a MIDI Inst. gets your bend wheel, mod wheel, sustain
pedal and pressure too: handy for playing outboard gear without re-patching cables. Octessera isn't a MIDI thru box, so this is off by default, and it
has rough edges with gear that sends notes back. Keep thru off on the gear
you forward to. Turning Notes Thru off lets go of whatever it passed on: held
keys end, and the bend, mod wheel, pedal and pressure go back to rest. Moving
the Live Inst elsewhere, changing, resetting or loading a preset into the slot,
or loading a patch does the same for the channel you just left.

## Clock

To follow another device's tempo, set `System > MIDI > Sync / Clock > Sync`
to `external`. The other device then keeps the pace, so a tempo knob or LFO
no longer changes the speed. Swing and Delay Stamps snap to the incoming
clock pulses, which is a little coarser. Play then waits for the first clock;
if no clock can reach Octessera, a toast says why, so you're not left staring
at a silent grid: `No clock: MIDI is off` (MIDI Active off), `No clock: no MIDI In`
(no MIDI In picked and USB MIDI off), or `No clock: MIDI In unplugged` or
`No clock: MIDI In failed` when the picked MIDI In was last seen unplugged or
wouldn't open (on the Windows simulator, another app may be holding it). There used to be a separate Clock In
switch; it retired in 0.9.6, and `external` alone now listens for the clock.

**Clock Out** sends Octessera's tempo to other gear while Sync is
`internal`; on an external clock it stays quiet. The clock keeps ticking while
Octessera is stopped or paused, so a drum machine can hold the tempo before you
press play; Start, Stop and Continue still tell it when the transport moves,
and a tempo change reaches it right away. It sends a straight clock: your swing
stays here, so the other box won't shuffle along. Song Position Pointer is ignored both ways: Continue resumes
from wherever Octessera paused, even if your DAW moved its playhead.

## What MIDI doesn't do here

Octessera speaks notes, CC, pitch bend, pressure, clock and Start/Stop. A
keyboard's bend, pressure, mod wheel and sustain pedal come in, and Notes Thru
passes them on to a MIDI Inst.; Octessera's own bend (the Bend row, the
Transpose strip, a Link Bend lane) goes out to a MIDI Inst. too, but it never
makes a sustain, pressure or mod wheel of its own. Program Change is ignored
when it comes in, and a MIDI Inst. sends no program, so pick your outboard
sound on the gear itself. Bank Select (CC 0 and 32) is just an ordinary CC: it
switches no bank, but a CC In slot can listen to it like any other. SysEx
comes in and quietly goes nowhere.
