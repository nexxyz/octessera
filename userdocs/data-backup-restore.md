# Data backup and restore

Octessera keeps two kinds of data apart:

- **Music:** the patch (layers, Link, instruments, FX, Play setup) and your
  named presets.
- **System settings:** device preferences such as brightness, Auto Save, USB
  role, audio outputs and MIDI ports.

Saving, autosave and rolling backups all work on one or the other, never
both. The board's `Backup / Restore` export carries your music and most
System settings off the board so you can reflash without losing anything.
Saving and loading patches and presets, Auto Save and the rolling backups
are on [Saving your music](saving.md).

## Saving system settings

System settings save themselves when you finish editing a row. Perf. Mode,
which restarts the app, saves once you confirm **Apply**. You can also use
`System > Saves > Save System` and **Load System**. Auto Save is itself a
System setting: switching it saves the preference, and switching it on also
saves any patch edits you haven't saved yet.

## Back up a board

Backup and restore run on the Raspberry and Orange boards over Wi-Fi. The
desktop simulator doesn't have it.

1. On the board, choose `System > Maintenance > Backup / Restore`.
2. The OLED shows the board's `IP`, `PORT 8081`, a 10-character `CODE` and how
   long is left (15 minutes). When time is up the board takes no new
   requests, but a download or upload already running gets to finish (for
   up to two hours), and a restore you just uploaded still waits for you
   to confirm it. Choosing `Backup / Restore` again after the 15 minutes
   are up, while that transfer runs or that restore still waits or runs,
   gives you a fresh 15 minutes with the same code; choosing it before then
   just shows the card again, and the clock keeps counting. The code is case-sensitive and never uses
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
   the board (in folders too, up to three deep) and your recordings. The
   bundled library and samples on the SD2 card stay where they are.

   An export carries up to 256 presets. The instrument won't save more than
   that, but if extra presets land on the card from a computer, the download
   fails with HTTP 409 until you delete a few. A 409 comes with a reason in its
   answer; leave the `-f` off `curl` to see it.

   An export runs with playback stopped. It's a big job for a small board, so the
   board lets go of its memory lock while it works and hands the memory back
   afterwards, and that only works when the music isn't playing. If it is
   playing, the OLED shows `Export backup?` and asks `Stop playback and export?`: click *Main* to stop playback and
   export, or press *Back* to cancel. Without an answer for a minute, your
   `curl` gets a 409 with `Stop playback to export` in it. If you hit Ctrl-C on the `curl` while the question is up, the board drops the question and leaves the music alone. If the board is
   already stopped it just gets on with it. Play, MIDI Start and MIDI Continue are refused while it runs and just say
   `Backup running...` until the download finishes; press it again afterwards.

   A damaged preset is left out rather than spoiling the export; the OLED
   says how many (for example `Export: 2 items skipped`). A damaged Default
   patch or System file stops the export. In a `media=1` export, so does a
   problem sample (a link, a name that isn't safe to transfer, a sample more
   than three folders deep, or a file over 4 GB) or a problem recording (a
   folder inside the recordings folder, or a name that isn't safe to
   transfer). The download then fails with HTTP 409. Fix the file (or move
   it off the board) and try again.

4. Keep `octessera-user-data.oct` somewhere safe, and don't erase or reuse the
   old card until a restore from it has worked.

*Back* hides the OLED card while the service keeps running. Choose
**> Stop service** when you're finished; the code also expires on its own.
If a download or upload is still running, the board asks first: Main stops
it anyway, Back lets it finish. If it finishes while you're still deciding,
the board takes that as a yes and stops the service, unless an upload just
finished and is ready to restore: then it asks **Restore backup?** instead,
and that answer counts.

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
   click *Main* to apply it or press *Back* to cancel. If the music is playing,
   applying it stops playback first, and Play says `Backup running...` until
   the restore is done. Leave it alone for two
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

## What travels and what stays

The `.oct` file is portable by design, not a clone of the instrument. Along
with your music it carries most of your System settings, and a restore puts
them on the board you restore onto:

- **Travels:** master volume, display settings and brightness, fonts, screen
  timers, Auto Save and Backups, the Aux settings, MIDI options (but not
  which ports), USB MIDI on/off, Bluetooth on/off and Audio Out, HDMI, which
  audio outputs are on, Perf. Mode, CPU Guard and recording length.
- **Stays with the board you restore onto:** its USB role, MIDI ports,
  favorite sample folders, Wi-Fi, and the engine's CPU Warn and Bus Idle.
- **Stays on the SD2 card:** everything on it. It only holds samples, so copy
  those off yourself if you want a spare.

If the board you restore onto is in USB Host mode, the restore switches USB
MIDI and USB Audio off, since a host can't use them.
