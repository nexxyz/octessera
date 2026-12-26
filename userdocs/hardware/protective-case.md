# Protective case check-fit prototype

A printed box to keep your Octessera in while it's switched off and
disconnected. It's a check-fit prototype: not waterproof, not drop-rated and not
transport-qualified. I've checked it in CAD against both enclosure tops,
Raspberry and Orange, but not against a printed instrument. Treat the first
print as a friendly argument with reality.

## Print it

The case has two halves, a deep tub and a shallow lid. Pick one version of each:

| Version | Deep tub | Shallow lid |
|---|---|---|
| STL | `../../hardware/enclosure/stl/protective_case_deep_tub_debossed_logo.stl` | `../../hardware/enclosure/stl/protective_case_shallow_lid_debossed_branding.stl` |
| Single-material 3MF | `../../hardware/enclosure/3mf-single-material/protective_case_deep_tub_debossed_logo.3mf` | `../../hardware/enclosure/3mf-single-material/protective_case_shallow_lid_debossed_branding.3mf` |
| Multicolor 3MF | `../../hardware/enclosure/3mf-multicolor/protective_case_deep_tub_multicolor_logo.3mf` | `../../hardware/enclosure/3mf-multicolor/protective_case_shallow_lid_multicolor_branding.3mf` |
| STEP | `../../hardware/enclosure/step/protective_case_deep_tub_debossed_logo.step` | `../../hardware/enclosure/step/protective_case_shallow_lid_debossed_branding.step` |

- Both halves fit a `260 x 260 mm` bed. The STL and 3MF files are already turned
  the right way for printing, exterior down.
- They may still need supports. Look through the slicer preview first,
  especially at the shelf transitions, hinges, latches, first layer and recessed
  marks.
- The logo and wordmark are `0.40 mm` deep. In the multicolor files the body
  prints with extruder 1 and the marks with extruder 2.

## Fit the hinge pins

Use two pieces of `1.75 mm` filament, each about `34.5 mm` long, with `2 mm`
sticking out at each end. The hinge hole is designed at `2.25 mm`; check that
your print came out close to it.

To keep the pins from sliding out, you can flatten their ends with controlled
heated flat pliers, pressing each end away from the case wall. Do not use an open
flame. Ventilate, and avoid heating the printed hinge. To remove a pin, cut it
and fit a new one.

## Add the foam

Four corner shelves carry the instrument, and foam strips keep it centered.
Expect to tune the foam on your first fit.

1. Stick one narrow, replaceable strip of closed-cell adhesive foam at the
   middle of each straight inner wall. The wall pads take one patch each,
   planned at these sizes:
   - west and east: `20 x 10 x 1.5 mm`;
   - south and north: `20 x 10 x 2.0 mm`.
2. If that's too tight, go thinner, down to `1 mm`. Never go over `2 mm`. Use
   opposing walls to keep the instrument centered. Do not stack patches.
3. Keep foam clear of controls, connectors, ventilation, latches, hinges,
   shelves and the lip where the halves meet.

The instrument must come out again without hard force.

## Check the fit

Before you use the case, try it with the disconnected instrument. Check all side
openings, corner contacts, foam compression, the lip, hinges, pins, latches,
depth of the markings and first layer.

## Load and open it

1. Disconnect power and every cable from the instrument.
2. Put the deep tub down with its open side up.
3. Lower the instrument in, controls down, with the screen toward the latch
   side, away from the hinge. The guide on the tub floor shows which way round
   it goes.
4. Seat it gently on all four corner shelves. Stop if a control, connector or
   enclosure edge touches anything hard.
5. Close the shallow lid over the instrument's underside.

To open the case, pull the two lid tabs outward, away from the hinge, then lift.
Do not force the latches. Their fit, wear and fatigue still need physical print
tests.

## Source and credits

The [enclosure CAD
workflow](../../hardware/enclosure/CAD_WORKFLOW.md#protective-case-check-fit-source)
has the dimensions, generators and validation commands. The design adapts
someone else's work; see the
[attributions](../../hardware/ATTRIBUTIONS.md).
