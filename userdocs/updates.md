# Updates

An update brings you new features and fixes without touching your presets,
samples or recordings. If the new version misbehaves, you can go back.

## Update a board

The board needs Wi-Fi for this.

1. Octessera restarts. [Save your patch](saving.md) first.
2. Choose `System > Maintenance > Updates > Check` to see if there's something
   new.
3. Choose **Apply** and confirm. The board downloads the update, checks that it
   arrived intact and restarts. Give it a minute.

**Don't pull the power while it restarts.** If the new version doesn't come up
properly, the board goes back to the old one by itself. If the power does go
during that minute and the board acts oddly afterwards, use **Rollback**, or
flash a fresh image if that doesn't help.

## Update the desktop simulator

**Check** opens the release page. Download the new package and install it like
the first time.

## Go back to the version before

**Rollback**, right below **Apply**, returns to the version you had before the
last update. Choose it again to go forward.

Your presets, samples and recordings stay where they are. Your settings and the
patch the instrument starts with are kept separately for each version:

| You choose | Your settings and startup patch |
|---|---|
| **Apply** | Come along to the new version |
| **Rollback** | Go back to how they were on the old version |
| **Rollback** again | Go back to how they were on the new version. But if you changed any setting or saved your patch on the old one, you keep the old version's settings and patch instead |

**Octessera restarts.** Playing something you'd hate to lose? Save it as a preset
first.

### Presets from the newer version

They stay safely on the card, but the older version may not be able to load them.
The same goes for saved copies (Recovery Copy or Bak). Don't worry if one refuses:
go forward again and it plays as before.

## Coming from 0.10.0 or older

If you put a knob or another control on **Scan Unit**: it used to change the speed
of the whole scanning layer, and now it only changes the scan line's. Put **Step
Rate** on a control too if you want both.

## Coming from a version before 0.10.0

Since 0.10.0 every tile has its own
[intensity](link.md#intensity-how-hard-a-tile-plays). A few older settings had
no place in that and start at their defaults:

- the Low and High levels stamped on tiles
- the global **Vel Scale** and **Vel Curve**; each instrument now has [its
  own](sound.md#vel-scale-and-vel-curve)
- **Prob Note Off**

Two more settings are gone in versions after 0.10.0:

- **Live Inst**: tiles you press by hand now play the instrument set for Tile On
- **Notes Thru**: outside gear now [plays through a
  layer](midi.md#play-outside-gear-from-your-keyboard)

Everything else comes along.

### Presets from before 0.9.7

Versions after 0.10.0 can't open a preset, a saved copy or settings that were
last saved before 0.9.7. It's the save that counts, not the instrument: a board
that runs 0.10.0 today can still hold a preset from back then. So do this
**before you update**, while you're on 0.10.0:

1. Switch `System > Saves > Auto Save` off for now. Otherwise every preset you
   load replaces the patch you start with.
2. Save the patch you start with, before you load anything else: `System > Saves
   > Save Default`.
3. Load each old preset you care about and choose `System > Presets > Save`.
   That writes it in the new form.
4. Save your settings: `System > Saves > Save System`.

Already updated? Nothing is lost, the old files stay as they are. Use
**Rollback** to get back to 0.10.0, save them there, and go forward again.

## When you need a fresh image instead

An update replaces Octessera, but not the operating system underneath. For that
you [flash a new image](hardware/flash-and-first-boot.md). **Flashing erases the
card, so [make a backup](data-backup-restore.md) first.**

You need one if:

- your image is older than 0.8.15. It can't take updates until you've flashed a
  newer one.
- your Raspberry shows a burst of random dots before the logo, and it bothers
  you. Images older than 0.9.7 do that. It's harmless.
