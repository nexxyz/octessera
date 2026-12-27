# Setup portal

The setup portal is a small web page on the instrument itself. Use it to change
the Wi-Fi network, password, SSH access or name of an instrument that's already
running. Moved house, changed router, lost the SSH key down the back of the
sofa: same steps.

Setting up for the very first time? [Flash and first
boot](flash-and-first-boot.md#4-configure-wi-fi-and-access) walks through every
field.

## Steps

1. On the instrument, open `System > Connections > Wi-Fi > Setup Portal` and
   confirm **Open Portal**. This stops the music, and turns Wi-Fi back on if you
   had switched it off.
2. On a phone or computer, join `Octessera Setup <suffix>` as shown on the
   OLED, with the password on the line below it. Every portal gets a fresh
   password; type it exactly as shown, capitals and dash included.
3. The setup page often opens by itself. If it doesn't, browse to
   `http://192.168.42.1`.
4. Type your two-letter country code and press **Scan for networks**, then pick
   your network and enter its password. Set the local device password (you type
   it twice), choose the SSH access, and enter a device name if you like.
5. Press **Apply setup**. The browser may disconnect now. Leave the instrument
   powered and wait for the result on the OLED, which wakes up by itself
   whenever setup moves on.
6. On success, a Sys. Info popup shows the board's new Wi-Fi address. Press Main
   or Back to close it. No reboot is needed.

> **Heads-up:** Anyone who can read the OLED can join the setup hotspot and
> configure the instrument until setup finishes. Open it while you are there
> and finish promptly. The portal closes by itself after 10 minutes, or right
> away when you pick **Stop hotspot** on the OLED.

## What the portal sets

| Setting | Details |
|---|---|
| Wi-Fi | Country code, then a network from the scanned list and its password (open networks need none). For a hidden network, pick **Other network…** and type its name; tick **This network is open** if it has no password. |
| Local device password | For `pi` on the Raspberry Pi or `octessera` on the Orange Pi. At least 8 characters. Required even with SSH off. |
| SSH access | **SSH password** (the default; uses the local device password), **No SSH setup** (switches SSH off, also if it was on), or, under **Advanced**, **SSH key**. Root login is never allowed. |
| Device name (hostname) | Optional: letters, digits and hyphens, up to 63 characters, not starting or ending with a hyphen. Dots can join several such parts, up to 253 characters in all. Leave blank to keep the current name; a fresh card uses `octessera-rpi` or `octessera-opi`. |

Only here to change the Wi-Fi? The page starts on **SSH password** every time, so
pick your SSH access again. A key you saved earlier is removed unless you choose
**SSH key** and paste it again.

## If it doesn't work

- **The OLED reports a failure or a timeout:** close the message and open the
  portal again.
- **Your network is missing:** the list is scanned once, when the portal starts.
  Close the portal and open it again. A hidden network never shows up; use
  **Other network…** and type its name exactly.
- **Wrong Wi-Fi password:** the OLED shows a failure, and the instrument goes
  back to the network it was on before. Open the portal again and retype it.
- **`Wi-Fi chip stopped`:** restart the instrument before trying again. The
  Orange Pi's Wi-Fi chip occasionally crashes outright, and only a restart
  wakes it.

[Troubleshooting](../troubleshooting.md#wi-fi-setup-and-updates) has more.

## Logging in with SSH

You don't need this to make music. It's for looking at logs and other
maintenance.

From a computer on the same network, open a terminal (PowerShell on Windows) and
run:

- **Raspberry:** `ssh pi@octessera-rpi.local`
- **Orange:** `ssh octessera@<address>`

The address is the `IP:` line in `System > Maintenance > Sys. Info`. Use it on
the Raspberry too if the `.local` name doesn't work, or if you gave it another
hostname. Log in with your key or the local device password, whichever you
chose in the portal. The `root` account is locked; use `sudo -i` from the device
account instead.

## The first password on a fresh card

A fresh card has a throwaway password, which the portal replaces with yours:
`raspberry` for `pi`, or `octessera` for `octessera`. It never gets you in over
SSH, but it does work on a console login (an HDMI screen, a USB keyboard and
`System > Display > HDMI Video > Mode` on `Terminal`), where you have to pick a
new one on the spot.

So until setup has run, anyone with the instrument, a screen and a keyboard can
log in, pick their own password and have full admin rights. Run the portal soon
after the first boot, and don't leave a fresh card lying around at a party.
