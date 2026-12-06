# Data backup and restore

Octessera keeps two kinds of data apart:

- **Music:** the patch (layers, Link, instruments, FX, Play setup) and your
  named presets.
- **System settings:** device preferences such as brightness, Auto Save, USB
  role, audio outputs and MIDI ports.

Saving, autosave and rolling backups all work on one or the other, never
both. The board's `Backup / Restore` export carries your music plus a few
portable preferences off the board so you can reflash without losing anything.

## Saving music

| Menu | What it does |
|---|---|
| `System > Saves > Default > Save Patch` | Saves the current patch as this instrument's default patch. |
| `System > Saves > Default > Load Patch` | Loads it back, after asking. With Auto Save on it's already your current patch, so this doesn't undo anything. |
| `System > Saves > Default > Auto Save` | Saves patch edits automatically. A preset you load, `Factory Patch` and a preset you **Save As** become the saved patch too, and the one it replaces is gone unless you saved it as a preset. Off by default. |
| `System > Saves > Default > Backups` | Keeps rolling backups of the patch. |
| `System > Saves > Library` | Named presets: **Save As**, **Load**, **Rename**, **Delete**, **Save Current**. |
| `System > Load Preset` | Shortcut to load a named preset. |

A confirmed load stops and rewinds playback and silences held notes. If a save
is still being written (or, with Auto Save on, an edit hasn't been saved yet),
Octessera shows `Saving, then loading`, finishes that save and then loads. If
the save fails, nothing is loaded. With Auto Save off, loading throws away
unsaved changes, so save first if you care. After a load the menu stays on the
row you loaded from.

Patches remember their samples by path, including your own and SD-card
samples.

Now and then a patch holds a behavior setting Octessera can't make sense of,
say a word where a number belongs after some hand editing. It loads anyway,
puts that one setting back to its default, and tells you so in a
`Loaded leniently` popup that names the layer, behavior and setting. It also
switches Auto Save off, so your file stays exactly as it was while you look
around. When you're happy, save it, or switch Auto Save back on under
`System > Saves > Default`, and the defaults are written over the odd bits. The
popup reminds you of that, too.

## Saving system settings

Most System settings save themselves once when you finish editing the row
(with *Main* or *Back*), not on every turn, and only if the value actually
changed. Perf. Mode, the one setting that needs an app restart, saves only
after you confirm **Apply**.

You can also use `System > Saves > System > Save System` and **Load System**.
Load System asks first, but doesn't stop the music or reboot. While a System
save is still being written, **Reboot** and **Shutdown** refuse with
`Still saving. Try again in a few seconds.`; press again once it's done.

Changing Auto Save is itself a System setting. It saves the preference, not
the patch.

## Back up a board

Backup and restore run on the Raspberry and Orange boards over Wi-Fi. The
desktop simulator doesn't have it.

1. On the board, choose `System > Maintenance > Backup / Restore`.
2. The OLED shows the board's `IP`, `PORT 8081`, a 10-character `CODE` and how
   long is left (15 minutes). The code is case-sensitive and leaves out
   look-alikes (`0`, `1`, `5`, `6`, `8`, `B`, `G`, `I`, `O`, `S`, `l`, `o`), so
   what you read is what you type. If the board has no network address, it
   can't start.
3. On a computer on the same network, download the backup:

   ```sh
   URL="http://<board-ip>:8081"
   CODE="<10-character code shown on the OLED>"
   curl -fL -H "X-Octessera-Transfer-Code: $CODE" \
     -o octessera-user-data.oct "$URL/export"
   ```

   On Windows, type this in PowerShell or Command Prompt (say `curl.exe`, not
   `curl`, since PowerShell's `curl` is something else), with your own address
   and code filled in:

   ```bat
   curl.exe -fL -H "X-Octessera-Transfer-Code: <code>" -o octessera-user-data.oct "http://<board-ip>:8081/export"
   ```

   Use `$URL/export?media=1` instead to include media: samples you added to
   the board (folders too, up to four levels deep) and your recordings. The
   bundled library and samples on the SD2 card stay where they are.

   If a saved patch or preset on the board is damaged, the export leaves it out
   rather than giving up. The OLED tells you how many it left out (for
   example `Export: 2 items skipped`), and the response names each one in an
   `X-Octessera-Export-Warning` header. Add `-D -` to the curl line to see
   them.

4. Keep `octessera-user-data.oct` somewhere safe, and don't erase or reuse the
   old card until a restore from it has worked.

*Back* hides the OLED card while the service keeps running. Choose
**> Stop service** when you're finished; the code also expires on its own.

## Restore onto a board

Restoring replaces the destination's user data, so export it first if there's
anything on that board you want to keep.

1. Flash the matching Raspberry or Orange image and finish its normal
   [first boot and network setup](hardware/flash-and-first-boot.md).
2. Choose `System > Maintenance > Backup / Restore` on the fresh board and
   note its new address and code.
3. Upload the backup:

   ```sh
   curl -f -X POST --data-binary @octessera-user-data.oct \
     -H "X-Octessera-Transfer-Code: $CODE" "$URL/restore"
   ```

   On Windows, in PowerShell or Command Prompt, with your own address and code
   filled in (keep the quotes around the `@` file name; PowerShell has its own
   plans for a bare `@`):

   ```bat
   curl.exe -f -X POST --data-binary "@octessera-user-data.oct" -H "X-Octessera-Transfer-Code: <code>" "http://<board-ip>:8081/restore"
   ```

4. The upload only prepares the restore. The OLED asks `Restore backup?`:
   click *Main* to apply it or press *Back* to cancel. Leave it alone for two
   minutes and it cancels itself. While it runs, the OLED shows
   `Restoring...` and `Please wait`, and other input is blocked.
5. Wait for the final result before stopping the service or powering down.

A broken upload, or a failure before applying, leaves the board's data as it
was. A broken archive comes back as HTTP 400; a board without room for the
restore answers 507 instead, so free some space and try again. The restore
first keeps a copy of everything it replaces, so it needs room for the backup
plus about as much again as the board's current data, and a big one can take
half a minute. If something fails while the restore runs, the instrument puts the old
data back, cleans up after itself, reports the failure and carries on saving
as before. Still, keep the source card and the downloaded file until you're
happy.

Before it swaps anything, the restore saves the board's old data as a
pre-restore archive. If an old patch or preset is too damaged for that
archive, the restore still goes ahead, but first it copies the old `patches`
folder, `current.json` and `recovery-save.json` as they are into
`backups/pre-restore-<session>` in the board's store folder. Later restores
keep that folder, so nothing vanishes just because it was a bit broken.

If a restored patch uses a sample that isn't on the new board, that slot stays
silent and shows `N/A-<name>`, and a popup lists what's missing. Copy the WAVs
across (or restore a `media=1` export) and the slots come back, or pick
replacements.

A restore leaves the SD2 card alone: whatever is on it stays there, and it
stays mounted.

Never pull the power or either microSD card during a transfer or restore. If the power does go mid-restore, the board finishes the swap at the next start, so you end up with the restored data and your old data stays in the pre-restore archive.

## What the backup doesn't carry

The `.oct` file is portable by design, not a clone of the instrument. These
stay with whichever board you restore onto:

- USB role, MIDI and audio device choices, and favorite sample folders.
- Any other System settings beyond the few portable preferences (such as
  brightness) the archive carries.
- Anything on the SD2 card. It only holds samples, so copy those off the card
  yourself if you want a spare. Your saves never live there: they sit on the
  instrument and come out with this download.

Rolling patch backups (`System > Saves > Default > Backups`) protect the patch
only, not System settings.
