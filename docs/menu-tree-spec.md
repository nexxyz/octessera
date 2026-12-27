# Menu Tree Spec

This file and the section trees it links are part of the authoritative menu/control spec rooted at
[`menu-and-controls-spec.md`](menu-and-controls-spec.md). Each section file holds its tree plus the
semantics that only that section owns; cross-cutting rules (value editing, overlays, aux bindings,
save/load) stay in the main spec. Keep both in sync with native menu changes in the same commit.

## Root Menu

```
Root (group)
├── Build (group)
├── Link (group)
├── Shape (group)
├── Play (group)
├── [spacer] (blank visual separator; the signal band while a Home Visual is on)
└── System (group)
```

Short breadcrumb forms are `B`, `L`, `S`, `P`, and `SYS`. The root menu's breadcrumb names the active layer, for example `L3: raindrops` (an empty layer reads `L7: none`).

## Section trees

- [Build](menu-tree/build.md): layers, behavior selector, behavior config menu rows, Seed
- [Link](menu-tree/link.md): per-layer scanning/events/Delay Stamps/note mapping (scale or stamps)/axes/Arp, then BPM, Swing A/B and Mappings (Aux Mappings, LFOs, MIDI CC In)
- [Shape](menu-tree/shape.md): instruments I1..I8, FX buses, global FX, [routing semantics](menu-tree/shape.md#routing-semantics)
- [Play](menu-tree/play.md): Play pages and their grid layouts, then Recording
- [System](menu-tree/system.md): System tree resolved per platform (including MIDI Notes In and Notes Thru), and every System action

## Tree notation

- `(group)` opens a submenu; `(action)` or a leading `!` is an action menu row; `(text, max N)` is a text
  menu row; `(picker)` shows `Label: value >` and opens the list the value is picked from.
- `[a | b | c]` lists enum options in menu order. Bool menu rows are written `[on | off]` and display
  `On`/`Off` on the OLED.
- `[min..max] step N` gives the stored range and linear step. Menu rows on the time, frequency, or
  tail curves ignore that step; see
  [Numeric steps](menu-and-controls-spec.md#numeric-steps).
- `default N` is the value used when nothing is saved. Per-layer and per-slot menu rows may start with
  other values in the shipped patch (`config/defaults/base.json`).
- Text after `←` is a note: visibility conditions, platform availability, or behavior. Platforms are
  desktop, Raspberry (USB To at Computer or USB Gear), and Orange.
