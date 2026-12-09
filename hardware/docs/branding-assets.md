# Branding assets

Where the octessera mark and wordmark come from, how to regenerate what is
built from them, and the boot sweep contract. The mark and wordmark appear in
hardware docs, PCB silkscreen, enclosure CAD, Pi splash screens, Raspberry Pi
Imager metadata, and the desktop simulator icon.

## Source assets

- `assets/octessera-mark.svg`: vector mark source.
- `assets/octessera-wordmark.svg`: grid-native vector wordmark source.
- `tools/assets/generate_pi_logo_pngs.py`: generates Pi splash and Imager PNG assets.
- `apps/desktop/src-tauri/icons/`: generated desktop simulator icon assets.
- `hardware/enclosure/branding_marking_cadquery.py`: converts the SVG mark and wordmark into CadQuery solids.
- `hardware/pcb/octessera.kicad_pcb`: contains the PCB silkscreen branding geometry.

Keep the SVGs as the source of truth. Do not hand-edit generated PNGs, STL files, STEP files, or 3MF files as source.

## Fill rules

The wordmark SVG is built from filled block paths. When rasterizing or
converting it, use union fill: a point is filled if it is inside any wordmark
path. Do not use even-odd/parity fill; it can cancel overlapping or touching
block paths and remove letter joins. If a future wordmark needs compound paths
with holes, change the source model explicitly instead of switching the
converters to parity fill.

## Generated logo assets

Run this after changing the mark or wordmark SVG (the repository integrity gate
checks that the outputs are fresh):

```powershell
python tools/assets/generate_pi_logo_pngs.py
```

Generated files:

- `assets/octessera-pi-manifest.png`: Raspberry Pi Imager icon.
- `assets/octessera-app-large.png`: desktop app icon source.
- `assets/octessera-pi-booting.png`: Pi boot splash.
- `assets/octessera-pi-sleeping.png`: sleep splash mark.
- `assets/octessera-pi-shutdown.png`: shutdown splash mark.
- `apps/desktop/src-tauri/icons/icon.png`: desktop hardware simulator icon.
- `apps/desktop/src-tauri/icons/icon.ico`: Windows desktop hardware simulator icon.
- `assets/octessera-pi-booting.rgb565` and `assets/octessera-pi-shutdown.rgb565`,
  with copies under `userpatches/overlay/usr/local/share/octessera/oled/`:
  ready-made RGB565 boot and shutdown frames.

The Pi build embeds the PNGs through `apps/pi-zero/build.rs`, which writes
RGB565 splash assets into Cargo `OUT_DIR`. Rebuild the Pi binary or Pi
image/initramfs after changing them.

The Orange image does not rasterize anything on the board: its
`octessera-orange-oled-logo` utility and the initramfs use the generated
`octessera-pi-booting.rgb565` and `octessera-pi-shutdown.rgb565` frames, read
from `/usr/share/octessera/oled/`. It does not use Raspberry
`rppal`, BCM GPIOs, or the Pi binary's Cargo-generated splash assets.

## Canonical OLED boot sweep

`resources/oled/boot-sweep-v1.json` is the visual contract for the boot
sweep on both boards; the Raspberry and Orange animators both implement it. It
is strict: unknown and missing keys are rejected.
The contract describes a 128×128 physical post-rotation frame with rightward X
travel and bottom-to-top Y coordinates. Only source-white RGB565 pixels
(`FFFF`) may be recolored; every other source pixel is preserved.

The moving train is four 8 px bands, in contract order (leading band first):

1. yellow (`FFE0`)
2. cyan (`07FF`)
3. magenta (`F81F`)
4. green (`07E0`)

On the mounted panel this reads left to right as green, magenta, cyan, yellow:
the Build, Link, Shape, and Play menu colors.

The 48 px train has 8 px color bands with 4 px white separators and forms a
panel-facing top-right slash. In canonical bottom-to-top coordinates it uses
`slanted_origin = bottom_row_origin - row_y`, so the top row is 127 px less X
than the bottom row. The mounted SSD1351 controller origin travels from
`255 - floor(frame_index * 303 / 29)` across 30 frames, appearing left-to-right
on the physical panel and ending at a bottom-row origin of `-48`. Frames 0 and
29 are intentionally blank endpoint frames. Within the contract the cycle is
30 frames over 1,200,000,000 ns (25 fps) with absolute deadlines, wrapping from
frame 29 to frame 0 with no pause or cumulative-sleep drift. Outside the
contract, after each completed sweep, the animators show the clean logo and
wordmark frame for a 2,000,000,000 ns rest (`BOOT_SWEEP_REST_NS`) before the
next sweep.

## Enclosure branding

The enclosure top uses `hardware/enclosure/branding_marking_cadquery.py`.

- STEP/STL exports keep branding as raised separate solids.
- The branded multicolor 3MF keeps the branding flush with the top surface and assigns it to extruder 2.

Use the branded top wrapper after changing branding or top enclosure CAD:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File hardware/enclosure/generate_branded_top_artifacts_checked.ps1
```

Expected outputs:

- `hardware/enclosure/step/case_top_two_level_cadquery_raspberry-pi-zero-2w.step`
- `hardware/enclosure/stl/case_top_two_level_cadquery_raspberry-pi-zero-2w.stl`
- `hardware/enclosure/3mf-multicolor/case_top_two_level_raspberry-pi-zero-2w_multicolor.3mf`
- ignored review images under `hardware/enclosure/review/`

## Protective-case branding

The protective case reuses `assets/octessera-mark.svg` and
`assets/octessera-wordmark.svg` through
`hardware/enclosure/branding_marking_cadquery.py`. The deep tub uses a centered
logo and floor orientation guide. The shallow lid rotates the logo and wordmark
together by 180 degrees. Debossed and multicolor markings are `0.40 mm` deep;
multicolor markings use extruder 2 over the body on extruder 1.

STEP remains in assembly coordinates. STL and 3MF exports are exterior-down.
Protective-case outputs remain check-fit prototypes until slicer and physical
print review.

## PCB branding

The PCB silkscreen branding lives in `hardware/pcb/octessera.kicad_pcb` on `F.SilkS`.

Use `assets/octessera-mark.svg` and `assets/octessera-wordmark.svg` as the basis when regenerating it. Preserve the manually tuned placement unless intentionally changing the PCB layout.

After editing generated PCB graphic primitives, check:

- parentheses are balanced;
- UUIDs are unique;
- no local absolute paths are introduced;
- `by nexxyz` remains present if the layout still uses the byline.
