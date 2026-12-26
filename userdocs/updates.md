# Updates

With Wi-Fi on, **System > Maintenance > Updates > Check** tells you whether a
newer Octessera is out for your board. **Apply** downloads it, checks that the
download arrived intact (if it didn't, nothing changes), and restarts the
instrument on the new version. Give it a minute. If the new version doesn't
come up properly, the board switches back to the one you had by itself, so a
bad update costs you a restart, not an evening.

The desktop simulator has **Check** too, but it just opens the release page:
you update it by downloading and installing the new package.

**Rollback** goes back to the version you had before the last update, and
pressing it again goes forward again. Each version keeps its own copy of your
settings and startup patch:

| Action | Program | Settings and startup patch | Presets, samples, recordings |
|---|---|---|---|
| Update | Switches to the newer version | Carried over (see below for 0.10.0) | Untouched |
| Rollback | Switches back to the previous version | Back to how they were on that version | Untouched |
| Rollback again (forward) | Switches to the newer version again | Back to how they were on the newer version, unless you changed something on the older one; then those changes come along | Untouched |

The step to 0.10.0 leaves a few settings behind, because tiles now have an
intensity of their own: the Low and High levels stamped on tiles, the old
global **Vel Scale** and **Vel Curve** (each instrument has its own now), and
**Prob Note Off**. Their successors start at their defaults. Everything else
comes along.

Presets you saved on the newer version stay on the card; the older version
just won't open them.

One honest caveat: pull the power during that minute of restarting and the
board may wake up on the new version without having checked it. If that
version then misbehaves, Rollback (or a fresh image) puts things right.

Updates replace Octessera itself, its services and the setup portal. The
operating system and kernel only change when you flash a new image. A board
flashed with an image older than 0.8.15 needs one fresh image before it can
take updates again.

The very first moment of a Raspberry Pi's startup comes from the image as
well. If your screen shows a short burst of random dots before the boot logo,
that's the panel's leftover memory, and Raspberry images older than 0.9.7 let
it through. An update can't reach that part, so the dots stay after updating.
They're harmless; flash a fresh image if they bother you (back up your patches
first).
