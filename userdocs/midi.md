# MIDI: knobs, keyboards and other gear

Plug in a keyboard and play along with your worlds. Turn a real knob instead of
a menu. Or let the worlds play the synth that's been gathering dust on your
shelf. MIDI does all three, and keeps everyone in time.

## Connect

First switch on `System > MIDI > MIDI Active`. The rest depends on where you're
plugging in:

| You have | You connect to | Then |
|---|---|---|
| Orange, with MIDI gear | The left USB port, one dot | Set `System > MIDI > MIDI To` to `MIDI Gear` and [pick your device](#pick-your-device) |
| Orange, with a computer | The right USB port, two dots | Set `System > MIDI > MIDI To` to `Computer`. Octessera appears in your DAW |
| Raspberry, with MIDI gear | The USB data port, through an OTG adapter | Set `System > Connections > USB To` to `USB Gear` and [pick your device](#pick-your-device) |
| Raspberry, with a computer | The USB data port | Set `System > Connections > USB To` to `Computer`, then `System > MIDI > MIDI To` to `Computer`. Octessera appears in your DAW |
| The desktop simulator | Your computer's MIDI ports | [Pick your device](#pick-your-device) |

[USB roles](hardware/usb-roles.md) has the cables, and which ports never to mix
up.

### Pick your device

Under `System > MIDI > MIDI Gear`, choose:

- **MIDI Out:** the gear Octessera sends MIDI to (e.g. a synth).
- **MIDI In:** the gear Octessera receives MIDI from (e.g. a keyboard).

They can be two different devices, side by side on a USB hub, and both work at
the same time. A `▸` marks your choice.

Octessera remembers it. You can unplug the device and it reconnects when it
comes back.

## Play a keyboard

Your keyboard's MIDI channel decides which layer you play: channel 1 plays L1,
channel 2 plays L2, up to channel 8. You hear the layer's **Tile On Inst**,
the instrument it uses for [playing by hand](link.md#playing-by-hand). Channels 9 to
16 do nothing.

A key presses a tile, just as your finger would. In a `keys` layer you play notes; in
`life` you drop in living cells; in a `sequencer` you put steps in the pattern. How
hard you play sets the tile's [intensity](link.md#some-tiles-louder-than-others), so soft keys sound soft. If
the layer has an Arp, hold a chord and the Arp joins in.

Which tile? The one whose note is nearest to your key. Say the layer's scale is C
major: C plays C, and C# lands on C as well, so you can't hit a wrong note.
Keys below the layer's lowest tile or above its highest stay quiet.

Want a proper keyboard, black keys and all? Under `Link > Lx > Note Mapping`, set
**Scale** to Chromatic, **X Steps** to 1, **Y Steps** to 8 and **High Note** all
the way up. The grid then holds 64 notes in a row, starting at **1st Note**.

The demo patch has one ready: Layer 7 is an electric piano with a tile for every
key from C2 to D#7 (MIDI notes 36 to 99, middle C is C4). Set your keyboard to
channel 7 and play. On channel 1 you'd be dropping cells into the `life` colony
instead, which is fun too, but not a piano.

Some instruments treat keys differently:

- **Drum** plays its kit on the standard drum notes: kick 36, snare 38, closed
  hat 42 and so on.
- **Sampler** plays its eight sample slots on notes 36 to 43.
- **MIDI Drum** plays the notes you've set on its tiles.

On all three, a key only plays a sound you've put on a tile, with that tile's
tuning and level. No kick on the grid, no kick on the keyboard.

If the keys light tiles but make no sound, switch on **Note Preview** under
`Link > Lx > Events`. Without it, most worlds wait for their next step to play
what you pressed.

**Pedal.** Hold the sustain pedal and let go of the keys: their tiles stay down
until the pedal comes up. It holds tiles under your fingers too, and drums as
well, which is a fine way to grow a third hand.

**Pitch wheel.** The wheel bends everything the layer plays by each instrument's
**Bend Range**, 2 semitones to start (`Shape > I<n> > Bend Range`).

**Mod wheel and pressure.** You choose what these do, layer by layer: open the
filter, play harder, or turn any setting you can map. The pitch wheel can do all
that too. See [Wheels](link.md#wheels-steer-with-your-left-hand).

**Settings for the keyboard**, all under `System > MIDI`:

- **Notes In** off ignores the keys but keeps the knobs working.
- **In Transp.** on makes the keys move with Play's Transpose page: at +12, the C
  key sounds an octave up.

### Recording a keyboard into a Looper

Set a layer to `looper`, click its **Punch In/Out** until the toast says
`Looper: Overdub`, and play on that layer's channel. Your keys land in the loop.

The Looper records which tile your key pressed, how long you held it and how
hard you hit it, but not the note itself. So if you change the layer's scale
later, the loop follows. Add an Arp and one key becomes a whole phrase. Handy,
or a happy accident, depending on the day.

[Looper recording](behaviors.md#looper-recording) has the timing.

## Knobs and faders: MIDI CC In

Give a setting you keep reaching for its own hardware knob. There are eight
slots, **CC1** to **CC8**, in `Link > Mappings > MIDI CC In`.

1. In a slot, press **Learn** and wiggle the knob. The slot picks up its number
   and channel. *Back* cancels, and so do ten seconds without a wiggle.
2. Pick a **Target**: the setting you want to control.
3. If the full sweep is too much, open **Target** again and narrow it with
   **Range Min** and **Range Max**. **Invert**, back in the slot, turns the knob
   around.

You can also set **CC** and **Channel** by hand. **CC** has two extras at the
end of the list: **PB** is the pitch wheel and **AT** is key pressure, so those
can steer a target too. Switch off `Link > Lx > Pitch Wheel > Bend` if the wheel
shouldn't bend notes at the same time.

Knobs and the values they set are saved with the patch. Loading a patch doesn't
make anything jump: a knob takes over once you touch it.

If you see `Already on another control. Clear that first.`, that switch or list
already belongs to another knob or the XY pad. Those take one at a time.

## Play outboard gear

A `MIDI Inst.` sends its notes to another synth instead of making sound.

1. In `Shape`, set an instrument's **Type** to `MIDI Inst.`
2. Set **Channel** to the one your synth listens on.
3. Switch on **Enabled**. Any layer that plays this instrument now plays your
   synth.

**Velocity** sets how hard a normal note goes out, 100 to start. Accents and
quiet tiles go out louder or softer in proportion, up to 127. If accents all
sound the same, lower Velocity to give them some headroom.

Give each MIDI Inst. its own channel, or their notes may cut each other off.
Octessera's own effects don't apply, since the sound is made elsewhere. Choose
the sound on the synth itself, too: Octessera sends no program changes.

### MIDI Drum tiles are stamps too

A `MIDI Drum` plays a drum machine. As with a [Drum
kit](sound.md#drum-and-sampler-tiles-are-stamps), you stamp a sound onto each
tile:

1. Set **Note**. It shows the usual drum name with it, like `38 D2 Snare`.
2. Set **Pad Vel** for how hard it hits.
3. Click **Assign** and press tiles. *Shift* stamps the whole grid row,
   *Shift* + *Fn* the whole grid column. *Back* finishes.
4. Switch on **Enabled**.

Tiles without a stamp stay quiet. It sends on **Channel** 10, the usual one for
drums; if you hear nothing, check that your drum machine listens there.

Each hit lasts as long as its **Gate**, 100 ms to start. Some drum machines
don't like being told when a hit ends: for those, turn Gate all the way down to
`Off`.

### Send the internal sounds too

You can double an internal instrument on outside gear, or record its notes in
your DAW. Set `System > MIDI > Send MIDI` to `All`: every instrument then sends
what it plays, on the channel with its slot number, and still sounds here.
Filter moves (CC 74 and 71) and bends go along.

Drums send the standard drum notes, and Sampler slots notes 36 to 43. Muting an
instrument in Play Mix mutes its MIDI copy too.

### Play outside gear from your keyboard

Your keyboard plays outside gear through a layer with a MIDI Inst. or MIDI Drum:
keys go in on the layer's channel, press its tiles, and the notes go out on the
instrument's channel. Switch off the thru on whatever you're playing, or its
notes can come back around in a loop.

The pitch wheel goes along, so a MIDI Inst. bends your synth as you bend. The mod
wheel and key pressure go through Link first: with their **Filter Cutoff** on, your
synth gets filter moves (CC 74), not the wheel itself. The pedal stays here. Hold
it and your synth simply hears longer notes.

## Clock

Two machines, one tempo. The settings are in `System > MIDI > Sync / Clock`.

**Octessera leads:** switch on **Clock Out** and leave **Sync** on `internal`.
Your gear gets the tempo, Start, Stop and Continue. The clock keeps running
while Octessera is stopped, so a drum machine already knows the tempo when you
press *Play*. Swing isn't sent.

**Octessera follows:** set **Sync** to `external`. The other machine sets the
tempo, and Octessera's own BPM, with any knob or LFO on it, no longer matters.
`Link > BPM` shows both, as in `120bpm (98)`: yours first, then in brackets the
tempo that is coming in. No brackets means no clock is arriving.
*Play* waits for the first clock.

**Follow S/S** decides whether the other machine's Start and Stop buttons work
here too. It starts on.

If nothing plays while you follow a clock, a toast tells you why:

| Toast | What to do |
|---|---|
| `No clock: MIDI is off` | Switch on `System > MIDI > MIDI Active` |
| `No clock: no MIDI In` | Pick a MIDI In, or set **MIDI To** to Computer if the clock comes from there |
| `No clock: MIDI In unplugged` | Plug the device back in |
| `No clock: MIDI In failed` | Pick it again. On Windows, another app may be using it |

After a pause, Continue picks up where Octessera stopped, even if your DAW has
moved its playhead (Song Position Pointer is ignored).

## When something's off

**A note hangs.** Choose `System > Panic`. It silences every channel here and on
your gear, and resets bends and pedals. *Stop*, loading a patch and unplugging
the keyboard also end the notes you're holding. *Pause* doesn't.

**`MIDI Out failed` or `MIDI In failed`.** Octessera couldn't open that device.
Check the cable and pick it again.

**`MIDI Out lost` or `MIDI In lost`.** The device came back but the connection
didn't. Unplug it and plug it in again. For a computer, it means the USB
connection went away.

**You own two of the same device.** Many have no serial number, so Octessera
can't always tell them apart after you unplug or restart. If it chose the wrong
twin, or neither, pick yours again.

**A key you play now and then stays silent.** When MIDI In and MIDI Out are the
same device or a computer, Octessera ignores any note that comes back within a
quarter of a second of sending it. That stops echoes, but it also swallows your
key if you hit the same note at that moment. Two keys that play the same tile,
like C and C# in C major, can do that too.

**You were hoping for program changes, bank select or SysEx.** Octessera
doesn't act on them.
