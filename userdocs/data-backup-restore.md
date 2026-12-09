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
| `System > Saves > Save Default` | Saves the current patch as this instrument's default patch. |
| `System > Saves > Load Default` | Loads it back, after asking. With Auto Save on it's already your current patch, so this doesn't undo anything. |
| `System > Saves > Auto Save` | Saves patch edits automatically. A preset you load, `Factory Patch` and a preset you **Save As** become the saved patch too, and the one it replaces is gone unless you saved it as a preset. Off by default. |
| `System > Saves > Backups` | Keeps rolling backups of the patch. |
| `System > Presets` | Named presets: **Load**, **Save** (over the preset you loaded), **Save As**, **Rename**, **Delete**, and **Refresh List** for presets that changed on the card behind the instrument's back. |

A confirmed load stops playback and silences held notes. With Auto Save off,
loading throws away unsaved changes, so save first if you care. Patches
remember their samples by path, including your own and SD-card samples.

If a patch holds a setting Octessera can't make sense of (after some hand
editing, say), it loads anyway, puts that setting back to its default and
names it in a `Loaded leniently` popup. It also switches Auto Save off, so
your file stays as it was until you save. When you're happy, save it or
switch Auto Save back on under `System > Saves`.

## Saving system settings

System settings save themselves when you finish editing a row. Perf. Mode,
which restarts the app, saves once you confirm **Apply**. You can also use
`System > Saves > Save System` and **Load System**. Auto Save is itself a
System setting: switching it saves the preference, not the patch.

## Back up a board

Backup and restore run on the Raspberry and Orange boards over Wi-Fi. The
desktop simulator doesn't have it.

1. On the board, choose `System > Maintenance > Backup / Restore`.
2. The OLED shows the board's `IP`, `PORT 8081`, a 10-character `CODE` and how
   long is left (15 minutes). The code is case-sensitive and never uses
   look-alike characters, so what you read is what you type. The board needs
   a network address for this.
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

   A damaged patch or preset is left out rather than spoiling the export; the
   OLED says how many (for example `Export: 2 items skipped`).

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

The restore keeps a copy of everything it replaces, so it needs room for the
backup plus about as much again as the board's current data (a full board
answers HTTP 507: free some space and try again). If anything fails, the
board keeps or puts back its old data and tells you. Still, keep the source
card and the downloaded file until you're happy.

If a restored patch uses a sample that isn't on the new board, that slot stays
silent and shows `N/A-<name>`, and a popup lists what's missing. Copy the WAVs
across (or restore a `media=1` export) and the slots come back, or pick
replacements.

A restore leaves the SD2 card alone: whatever is on it stays there, and it
stays mounted.

Never pull the power or either microSD card during a transfer or restore. If
the power does go mid-restore, the board finishes the job at the next start.

## What the backup doesn't carry

The `.oct` file is portable by design, not a clone of the instrument. These
stay with whichever board you restore onto:

- USB role, MIDI and audio device choices, favorite sample folders, and most
  other System settings (a few portable ones, such as brightness, do travel).
- Anything on the SD2 card. It only holds samples, so copy those off yourself
  if you want a spare.
