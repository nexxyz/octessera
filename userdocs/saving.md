# Saving your music

**Octessera doesn't save by itself unless you ask it to.** Whatever you change
is gone when you switch off, until you save it. This page shows how to save, how
to get back to an earlier version, and how to start over.

What you save is the **patch**: your layers, instruments, effects and everything
else that makes the music.

## Save

- **To carry on next time:** `System > Saves > Save Default`. The instrument
  starts with this patch from now on.
- **To keep a patch under its own name:** `System > Presets > Save As`. You can
  have up to 256 of these presets. The instrument still starts with the patch
  you last saved as default.
- **To stop thinking about it:** switch on `System > Saves > Auto Save`, and
  every change is saved as you go, into the patch the instrument starts with.
  Your presets don't change until you choose **Save** or **Save As**.

> **Auto Save also saves over things.** With it on, loading a preset, a saved
> copy or the factory patch replaces your saved patch. If you want to keep what
> you have, use **Save As** first.

**Typing a name:** **Save As** suggests the date and time. To call the
preset something else, open **Name** under **Save As** and click *Main* to start.
*Shift* + *Back* deletes the letter before the cursor. Turn *Main* to pick a
letter and click for the next one. *Back* finishes, and then you choose **Save**.
Layers, instruments and FX buses have a **Name** too, and typing works the same
way there.

## Load

`System > Presets > Load` opens a named patch, and `System > Saves > Load
Default` goes back to your last save.

Loading stops the music and replaces the patch you're playing. **With Auto Save
off, any changes you haven't saved are lost.** Octessera asks before it does it.

There's no undo button, so **Load Default** is the closest thing. It can't help
you with Auto Save on, because then your last save is what you're hearing.

The rest of `System > Presets`:

- **Save** writes over the preset you loaded.
- **Rename** and **Delete** do what they say.
- **Refresh List** looks again, in case presets changed on the card.

The `Preset` list inside an instrument is something else: it swaps [that one
sound](sound.md#factory-sounds), not the patch.

## Get an older version back

Lost something? Octessera keeps safety copies of your patch. Open
`System > Maintenance > Saved Copies`:

- **Recovery Copy** is what you had at the last Shutdown or Reboot, or when you
  picked `Restart now` after changing a System setting. Forgot to save before you
  confirmed? It's in here. Load it before the next one of the three, because that
  one replaces it.
- **Bak** and a date are automatic backups, newest first. Octessera makes one at
  most every five minutes while you're changing things, and keeps the latest 20.

Pick one and confirm. It replaces the patch you're playing, so save that first
if you want it.

The times are in UTC, so they may be a few hours off your clock. To switch the
automatic backups off, use `System > Saves > Backups`.

## Start over

All of these are in `System > Maintenance > Reset`, and all of them ask first.
Your presets stay.

| Choose | You get |
|---|---|
| **Factory Patch** | The patch the instrument came with |
| **Empty Patch** | A blank canvas: no behaviors, no instruments |
| **Factory System** | Your device settings (display, audio, MIDI, USB) as they came. Your patch stays. Your favorite sample folders and chosen MIDI devices are forgotten. |

The first two replace your current patch, so save it first if you want it back.

## Saving system settings

Device settings like brightness, audio outputs and MIDI devices aren't part of a
patch. They save themselves as soon as you leave the setting, and loading a
patch doesn't change them. One exception: **Perf. Mode** saves when you confirm
**Apply**, because it restarts the app.

If you like to be sure, `System > Saves` also has **Save System** and **Load
System**.

## If you see "Loaded leniently"

One of the patch's behavior settings didn't make sense, which mostly happens
when a file was edited by hand. The patch loaded anyway, with that setting at
its default, and the popup names it.

Your file is unchanged so far, and Auto Save has been switched off to keep it
that way. If the patch sounds right, save it and switch Auto Save back on.

## Keep a copy somewhere safe

Everything above lives on the instrument's card, and cards don't live forever.
[Backup and restore](data-backup-restore.md) puts your patch and presets on your
computer.
