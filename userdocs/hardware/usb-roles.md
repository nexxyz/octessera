# USB roles

With a USB cable, Octessera can be a sound card and MIDI device for your
computer, or work with MIDI gear and a USB keyboard of its own. This page shows
which port and cable to use for each.

On the **Orange Pi**, two USB-C ports sit on the long side nearest you (screen
and knobs on your left, grid on your right). Each has one fixed job, and the
dots on the case tell them apart:

| Port | Dots | What goes in |
|---|---|---|
| **Right** (nearer the grid) | Two | Your **computer**: USB Audio, MIDI, SD Card 2 transfers |
| **Left** | One | Your **MIDI gear**, or a USB keyboard. Never a computer |

The **Raspberry Pi** has one USB data port on that side, and you choose in the
menu what it connects to. Details for each: [Raspberry Pi](#raspberry-pi),
[Orange Pi](#orange-pi).

> **Power first:** a USB data cable is not a second power supply. Power comes
> in through the USB-C breakout; plug a cable into the compute board's own USB
> port only once the instrument is on, and ideally unplug it before a shutdown
> or power cycle. [Safety and power](safety-and-power.md#usb-data) has the
> details.

## Raspberry Pi

The Raspberry Pi's USB data port can do one of two jobs, and you can swap
between them while the music keeps going:

| USB To | What it does | Cable |
|---|---|---|
| **Computer** (default) | The instrument appears to your computer as a sound card, a MIDI device and, on request, the SD2 card. | The Pi's micro-USB data port to a computer's USB-A port, with a USB-A-to-micro-USB cable. |
| **USB Gear** | The instrument works with your MIDI gear or a USB keyboard. | Your gear through a micro-USB OTG adapter. |

For the computer connection, use a USB-A port on the computer or a hub. Avoid
USB-C-to-USB-C cables and USB Power Delivery chargers or ports for this.

### Switch to USB Gear

1. Unplug the computer's USB cable. Left plugged in, the computer and the
   instrument would both try to run the cable, and nothing on it gets recognized.
2. Open `System > Connections > USB To` and select **USB Gear**. USB Audio and
   MIDI to the computer switch themselves off on the way.
3. The OLED says `Applying...` and then `USB ready`, usually within a couple of
   seconds.
4. Connect your gear through the OTG adapter. For two devices, use a USB hub. A
   powered hub is fine only if it cannot back-feed power into the instrument.
5. For MIDI gear, pick your devices under `System > MIDI > MIDI Gear`, which
   shows up now.

At USB Gear, there's no USB Audio and no MIDI to the computer, and you can't
start an SD2 transfer. If a transfer is still running, stop it first; the instrument won't
switch in the middle of one.

### Switch back to Computer

1. Unplug the USB device.
2. Set `System > Connections > USB To` to **Computer** and wait for `USB ready`.
3. Connect the data port to a computer with the USB-A-to-micro-USB cable.
4. If you want sound or MIDI on the computer again, switch USB Audio on and set
   `System > MIDI > MIDI To` to **Computer**. Both stay off until you do.

If the OLED ever says `USB apply failed, reboot to apply`, the new setting is
saved anyway, and a reboot puts it in place.

## Orange Pi

Both USB-C data ports are on the long side nearest you, next to the video
opening. Look for the dots by the USB icons:

- **Right port, two dots (USB0):** your computer, with a USB-C-to-USB-C cable.
  Octessera shows up there as a sound card with USB Audio on, and as a MIDI
  device with **MIDI To** at Computer.
- **Left port, one dot (USB1):** your MIDI gear or a USB keyboard. For two
  devices, use a USB hub.

Never plug a computer into the left port: both ends would try to supply
power, and the cable can get hot.

`System > MIDI > MIDI To` picks which of the two ports MIDI uses:

- **Computer:** Octessera sends MIDI to your computer and receives MIDI from
  it, over the right port. It ignores MIDI gear on the left port meanwhile.
- **MIDI Gear:** Octessera sends MIDI to your MIDI gear (e.g. a synth) and
  receives MIDI from your MIDI gear (e.g. a keyboard), over the left port. Pick
  the devices under **MIDI Gear**, the next menu row. Your computer then sees no
  Octessera MIDI device; USB Audio still works.

The devices you picked stay saved while you're at Computer.

Two habits that keep the Orange happy:

- **Plug the computer into USB0 only once the instrument is on, and ideally
  unplug it before a shutdown or power cycle.** Like the Raspberry's data
  port, USB0 also feeds the board (not intentional, but there is no real way
  around it), so a computer plugged into a switched-off Orange half-powers it
  and it hangs on the way up. See [safety and
  power](safety-and-power.md#usb-data).
- **If a cable gets warm, or the instrument switches off when you plug it in,
  unplug it and bin that cable.** We lost a cable that way; it's not worth
  finding out what else it can do.

## Switch USB Audio and MIDI

Use `System > Audio > USB Audio` for sound and `System > MIDI > MIDI To`
for MIDI. On the Raspberry, **MIDI To** offers Computer and Off, and MIDI gear
comes with **USB To** at USB Gear. Both settings switch right away, without a
reboot. The instrument rebuilds its USB connection, which
takes a second or so, and your computer may notice it leave and come straight
back. The jack keeps playing the whole time. With no computer plugged in, USB
Audio waits and starts playing once one turns up.

**HDMI Audio** switches right away too.

## Plug and unplug while you play

Plug and unplug MIDI gear and computers whenever you like while the instrument
is running, even in the middle of a jam. Before boot, only the Orange's left port
(one dot) takes a device: the compute board's own port (the Raspberry's data port,
the Orange's USB0) waits until the instrument is on, as [safety and
power](safety-and-power.md#usb-data) explains. A MIDI device you picked stays
picked while it's unplugged and reconnects about a second after it comes back.
Notes sent while nothing is listening just go nowhere; no error pops up.

## Play from a USB keyboard

A USB keyboard can drive the instrument with the same controls as the
hardware. The key map is in the [controls
reference](../controls-reference.md#usb-host-keyboard).

- **Where to plug it in:** on the Raspberry Pi, set **USB To** to USB
  Gear (see above). On the Orange Pi, use the left port, the one with one dot.
- **When it works:** only while `System > Display > HDMI Video > Mode` is one of
  the graphical modes: `Live Grid`, `Plain Grid`, `Behavior` or `Cycle`.
  `Terminal` releases the keyboard and puts the Linux login prompt on the HDMI
  screen, so the keyboard types into the console instead (log in as `pi` on
  the Raspberry or `octessera` on the Orange). Switching back to a graphical
  mode picks the keyboard up again and brings the grid back.
- **One at a time:** the first keyboard gets the controls. A second one waits
  until the first is unplugged.

A [Bluetooth keyboard](../bluetooth.md) uses the same map and works on the
Raspberry whatever **USB To** says.

## What your computer calls it

Each instrument introduces itself by name, so two of them on one computer don't
blur into one: `Octessera (Raspberry 1a2f)` or `Octessera (Orange 1a2f)`. That
name is used for the USB device, its audio, and its MIDI port in your DAW. The
four characters at the end are the same ones the
[setup hotspot](setup-portal.md) shows as `Octessera Setup 1a2f`, so you
can check the OLED and know which box you're talking to.

If your computer met the instrument under an older name, it may keep showing
that one until you remove the old device entry and plug it back in.

## USB drives

These ports are for keyboards and MIDI gear. You can plug in a USB drive and
the system will notice it, but Octessera never mounts or reads it: samples
and saves live on the microSD card, and SD2 can hold more samples.
