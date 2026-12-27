# Data backup and restore

This page is about getting your music off the board and onto your computer, and
back again. Do it before you flash a new image, when you move to another board,
or whenever you'd hate to lose what you've made.

To save a patch on the instrument itself, or get an older version back, see
[Saving your music](saving.md).

## What's in a backup

A backup is one file with the ending `.oct`. It holds:

- your patch and all your presets
- most of your device settings
- with **media** switched on: samples you added to the board, and your
  recordings

These are **not** in it, so take care of them yourself before you erase
anything:

- **Samples on the second SD card.** Copy them to your computer. Restoring never
  touches that card.
- **The automatic backups** under [Saved
  Copies](saving.md#get-an-older-version-back), the ones named `Bak`. Load any
  you want and save it as a preset first.
- **Your Wi-Fi.** You set it up again on [first
  boot](hardware/flash-and-first-boot.md).
- **The USB To setting, chosen MIDI devices and favorite sample folders**, plus **CPU
  Warn** and **Bus Idle**. The board you restore onto keeps its own.

Backup works on the Raspberry and the Orange. On the desktop simulator, [copy
the folder](desktop-simulator.md#where-your-files-are) instead.

## Back up a board

You need a computer on the same network as the board, and a terminal: PowerShell
or Command Prompt on Windows, Terminal on macOS or Linux.

1. Save first: `System > Saves > Save Default`. The backup only holds what
   you've saved.
2. On the board, choose `System > Maintenance > Backup / Restore`. The screen
   shows an `IP`, a `PORT` and a `CODE`. They work for 15 minutes.
3. On the computer, download the backup. Fill in your own IP and code; capital
   letters matter in the code.

   On Windows:

   ```bat
   curl.exe -fL -H "X-Octessera-Transfer-Code: <code>" -o octessera-user-data.oct "http://<board-ip>:8081/export"
   ```

   On macOS or Linux:

   ```sh
   URL="http://<board-ip>:8081"
   CODE="<code>"
   curl -fL -H "X-Octessera-Transfer-Code: $CODE" \
     -o octessera-user-data.oct "$URL/export"
   ```

   **To include your samples and recordings**, write `/export?media=1` instead
   of `/export`.
4. If music is playing, the board shows `Export backup?` and asks to stop
   playback. Click *Main* within a minute. The music has to stop while the board
   packs, and *Play* waits until the download is done.
5. When the download has finished, choose **> Stop service** on the board.

Check the board's screen for a message like `Export: 2 items skipped`. It means
that many damaged presets were left out of the backup.

Keep the file somewhere safe, and **don't erase or reuse the old card until a
restore has worked**.

## Restore onto a board

> **Restoring replaces what's on that board:** its patch, its presets and most
> settings. A backup with media also replaces the samples and recordings on it.
> If you want to keep any of that, back up that board first, **under another file
> name** (change the name after `-o`), or it overwrites the backup you want to
> restore.

1. If the board is new or freshly flashed, finish its [first boot and network
   setup](hardware/flash-and-first-boot.md) first.
2. Choose `System > Maintenance > Backup / Restore` and note the new IP and
   code.
3. On the computer, go to the folder with your backup and upload it.

   On Windows (keep the quotes around the file name):

   ```bat
   curl.exe -f -X POST --data-binary "@octessera-user-data.oct" -H "X-Octessera-Transfer-Code: <code>" "http://<board-ip>:8081/restore"
   ```

   On macOS or Linux, with `URL` and `CODE` set to the new values as above:

   ```sh
   curl -f -X POST --data-binary @octessera-user-data.oct \
     -H "X-Octessera-Transfer-Code: $CODE" "$URL/restore"
   ```

4. Nothing has changed yet. The board asks `Restore backup?`: click *Main* to go
   ahead, which also stops the music, or *Back* to cancel. After two minutes
   without an answer it cancels by itself.
5. Wait while it says `Restoring...`, until you see the result.

> **Never pull the power or a microSD card during a transfer or restore.** If
> the power does fail in the middle, the board finishes the job at the next
> start.

If a restore fails, the board tells you, and normally everything is as it was.
If it says `Data may have changed`, see [restore
messages](troubleshooting.md#restore-messages). Either way, keep the backup file
and the old card until you've seen and heard that everything is there.

Two things to know afterwards:

- If a patch uses a sample this board doesn't have, that slot is silent and
  shows `N/A-<name>`. [Copy the sample over](samples.md#add-your-own) or pick
  another.
- If a Raspberry has **USB To** at USB Gear, USB Audio and MIDI to the
  computer stay off, because the port is busy with your gear.

## When a transfer doesn't work

**The download or upload ends in an error.** `curl` shows a number. To see the
board's reason too, run the command again without the `-f`. The common ones:

- **401:** the code is wrong. After five wrong codes the service stops, and you
  start it again for a new one.
- **410, or no connection at all:** the 15 minutes are up. Choose
  `Backup / Restore` again. (A transfer that's already running gets to finish,
  for up to two hours.)
- **409 on a backup:** usually the music was playing and nobody clicked *Main*.
  Otherwise something can't be packed: a damaged saved patch or settings file,
  or more than 256 presets. With media, it can also be a sample more than three
  folders deep, a folder inside the recordings folder, a link, a file name that
  isn't safe to transfer, a file over 4 GB, or more than 256 files or 16 GB in
  all. Fix it or move it off the board, then try again.
- **507 on a restore:** the board is too full. It needs room for the backup and
  about as much again as its current data, for the safety copy.

[Troubleshooting](troubleshooting.md) has the full list.

**The card on the screen is gone.** *Back* only hides it. Choose
`Backup / Restore` to see it again, and **> Stop service** to end it. If a
transfer is running, the board asks before it stops.
