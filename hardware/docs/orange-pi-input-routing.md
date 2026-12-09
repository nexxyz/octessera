# Orange Pi UART0 input routing

The Orange image frees the UART0 pins for input: SW3's encoder switch (PH0,
physical pin 8) and the shared Seesaw INT line (PH1, physical pin 10). This
page covers the overlay and how to apply or roll it back on a running board.

## The overlay

The image carries the separate `octessera-h618-input-routing.dts` source and
`octessera-h618-input-routing.dtbo`; it is not combined with the SPI or AHUB
overlays. The image builder validates and atomically installs it. Against the
exact boot-selected `sun50i-h618-orangepi-zero2w.dtb`, the checked merge must
show:

- UART0 disabled;
- the PH0/PH1 `gpio_in` pull-up group selected;
- `/chosen/stdout-path` cleared, so it no longer targets UART0.

Provisioning removes only exact `console=ttyS0` boot-argument tokens from the
Armbian boot configuration, disables and masks `serial-getty@ttyS0.service`,
and does not edit SSH configuration. Do not enable the overlay on another board
or kernel.

## Apply or roll back on a running board

Use the no-reboot wrapper, and review its printed backup record first:

```powershell
$OrangeTarget = "octessera@<ORANGE_HOST>"
.\tools\orange-pi\provision-input-routing.ps1 -Target $OrangeTarget -Preflight
.\tools\orange-pi\provision-input-routing.ps1 -Target $OrangeTarget -Apply
# Rollback, if needed:
.\tools\orange-pi\provision-input-routing.ps1 -Target $OrangeTarget -RollbackId <backup-id>
```

Apply records the exact base-DTB and overlay hashes and copies of the previous
Armbian environment, extlinux file, input-routing files, and serial-getty state
under `/var/lib/octessera/input-routing-backups/<id>/`. It stages the changes
but does not reboot. Rollback does not reboot either.

After apply or rollback, reboot only through the separately reviewed operator
procedure, then rerun `-Preflight`.

Until the apply reboot completes, SW3's A/B can be requested but its click line
stays unavailable to the running kernel, and so does the Seesaw INT line. The
runtime then enters hardware fault mode naming `Encoders` and `Key signal`, the
same fault a Raspberry shows for any control line it cannot claim. After the
overlay boots, all four Orange encoder switches and the Seesaw INT line are
available.
