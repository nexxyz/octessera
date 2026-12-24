# Saving your music

Auto Save starts off, so your edits live in memory until you save them. The
next start loads your saved patch, so save before you switch off if you want
to keep your edits.

What you save is the [patch](README.md#glossary). Device settings save
themselves; see [saving system settings](data-backup-restore.md#saving-system-settings).

## Keep it, throw it away, start over

- **Keep it:** `System > Saves > Save Default` makes it the patch the
  instrument starts with. For a named copy, use `System > Presets > Save As`.
- **Throw it away:** there's no undo. `System > Saves > Load Default`
  goes back to your last save (it asks first). With Auto Save on, your last
  save is what you have right now, so there's nothing older to go back to.
- **Start over:** `System > Maintenance > Reset > Factory Patch` brings back
  the shipped patch. Your device settings stay. If it's the device settings
  (display, MIDI, USB, audio) you want back to factory, `Factory System` next
  to it does that and leaves your patches and presets alone. It also forgets
your sample favorites and the MIDI ports you picked.
- **Blank canvas:** `System > Maintenance > Reset > Empty Patch` sets every
  layer to `none` and empties every instrument slot. Your device settings
  stay.

## Presets

A preset is a patch saved under a name. `System > Presets` has **Load**,
**Save** (over the preset you loaded), **Save As**, **Rename**, **Delete**,
and **Refresh List** for presets that changed on the card behind the
instrument's back.

A board holds up to 256 presets, because that's what one backup carries. At
256, **Save As** under a new name says `Not saved: 256 presets max. Delete
one first.`; saving over an existing preset still works. If you hit that,
you've been busy.

An instrument preset (`Preset` on a Synth, FM or Plucked) is a different
thing: it only swaps that one sound. See [factory sounds](sound.md#factory-sounds).

## Loading

A confirmed load stops playback and silences held notes. With Auto Save off,
loading throws away unsaved changes, so save first if you care. Patches
remember their samples by path, including your own and SD-card samples.

## Auto Save and backups

| Menu | What it does |
|---|---|
| `System > Saves > Auto Save` | Saves patch edits automatically. A preset you load, `Factory Patch` and a preset you **Save As** become the saved patch too, and the one it replaces is gone unless you saved it as a preset. Off by default. |
| `System > Saves > Backups` | Keeps rolling backups of the patch. On by default; it makes one at most every five minutes and keeps the latest 20. |

## Getting a copy back

Octessera keeps safety copies of your patch, and you can load one back without
a computer. `System > Maintenance > Saved Copies` lists the **Recovery Copy**
(what Reboot and Shutdown tuck away when you leave edits unsaved) and the
rolling backups, newest first, each named by when it was saved, down to the second
(`Bak 12-14 14:05:37`, in UTC, so it may differ from your clock). A board that doesn't know the
time yet can save several in the same second; the later ones get a `#2`, `#3` tacked on instead
of the `Bak` (`12-14 14:05:37 #2`), so you can still tell them apart. When the oldest of those
rotates out, the others shuffle down a number; otherwise a label never changes. Whatever the
label, the copy you pick is the one you saw.
Pick one and confirm: it replaces the patch you're playing, the same way loading
a preset does, and leaves your System settings alone. If you want to keep what's
playing, save it as a preset first. The list is read when you open the page. What you pick is the copy you saw, even
if a newer backup lands meanwhile; if it has been rotated out, you get a toast
and a fresh list. `Refresh List` at the bottom reads it again on demand.

## Loaded leniently

If a behavior setting in a patch holds something Octessera can't make sense of
(a word where a number goes or an option that doesn't exist, after some hand
editing, say), the patch loads anyway, puts that setting back to its default
and names it in a `Loaded leniently` popup. Only behavior settings get
this treatment. It also switches Auto Save off, so
your file stays as it was until you save. When you're happy, save it or
switch Auto Save back on under `System > Saves`.

## Off the board

To carry your patches and presets to another card or board, use
[backup and restore](data-backup-restore.md).
