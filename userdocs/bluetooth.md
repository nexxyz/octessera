# Bluetooth keyboards and speakers

Play from the sofa: a Bluetooth keyboard can control the instrument, and a
Bluetooth speaker or pair of headphones can play what it's playing. Both work on
the Raspberry and the Orange, but not in the desktop simulator.

## Turn it on

Bluetooth starts off. Go to `System > Connections > Bluetooth` and set
**Bluetooth** to On. More menu rows appear below it: **Audio Out**, **Devices**,
**Pair New** and **Forget**.

## Pair a keyboard

1. Put the keyboard into pairing mode. Usually you hold a Bluetooth key until a
   light blinks; its manual knows the exact trick.
2. Open `System > Connections > Bluetooth > Pair New` and wait a few seconds.
   The keyboard shows up as `name [kbd]`.
3. Click it.
4. If the screen shows six digits, type them on the keyboard and press *Enter*.
   *Back* cancels.

`Connected …` means you're done. The arrow keys turn *Main*, *Enter* clicks it,
*Space* is *Play*, and part of the keyboard plays the grid. The [controls
reference](controls-reference.md#usb-host-keyboard) shows every key.

Only one keyboard is in charge at a time, wired or not.

## Listen on a Bluetooth speaker

1. Put the speaker into pairing mode.
2. Open `System > Connections > Bluetooth > Pair New` and click the speaker,
   shown as `name [audio]`.
3. Set **Audio Out** to On.

The wired outputs keep playing as well.

**Use it for listening, not for playing.** Bluetooth sound arrives a couple of
hundred milliseconds late, which makes playing in time hopeless. And when the
board gets busy, the Bluetooth sound is the first to stutter, so that the wired
outputs don't have to.

## Next time

Paired devices are remembered. A keyboard usually reconnects by itself when you
wake it, and a connected speaker plays along as long as Audio Out is on.

- To connect or disconnect something by hand, click it under **Devices**.
  Connected ones end in ` - on`.
- To remove one for good, use **Forget**.
- To switch the radio off, set **Bluetooth** back to Off.

## If it doesn't work

- **The keyboard connects but does nothing.** Set `System > Display > HDMI Video
  > Mode` to anything but `Terminal`. This matters even without a screen plugged
  in.
- **It says `Pairing failed`.** Put the device back into pairing mode and try
  once more. Keyboards are a bit picky about timing.
- **Your device isn't in the list.** The search stops after a minute. Click
  **Search Again**.
