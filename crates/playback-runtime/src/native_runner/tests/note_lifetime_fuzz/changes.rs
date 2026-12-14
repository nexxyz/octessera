//! The fuzz's random changes, made as the menu, a binding, the gate page or a stamp does.

use super::super::*;
use super::setup::{instrument, pinned, random_note_stamp, stamps_notes, Rng, KEYS_LAYERS, PLAIN};
use super::Run;
use std::collections::BTreeMap;

/// The layers a change, a schedule or a patch load reaches: all but the plain Keys layer, Life
/// and the wanderer.
pub(super) const CHANGED: [usize; 5] = [0, 1, 2, 4, 5];

/// Picks option `choice` (wrapped) of the menu row `key` and applies it as a menu edit does. A
/// fixed setup's row must be there, so a renamed key cannot turn its phase into a no-op.
pub(super) fn menu_pick(runner: &mut NativeRunner, key: &str, choice: u64) {
    let picked = menu_choose(runner, key, |options| choice as usize % options.len());
    let picked = picked.unwrap_or_else(|| panic!("no menu row {key}"));
    assert_shows(runner, key, &picked);
}

/// Picks option `choice` (wrapped) of the menu row `key` if it is shown, as a random change may
/// find it hidden.
fn pick_if_shown(runner: &mut NativeRunner, key: &str, choice: u64) {
    menu_choose(runner, key, |options| choice as usize % options.len());
}

/// Points `layer`'s On, Hold and Off rows and its Live Inst at option `choice` of the Inst rows,
/// so the layer plays one slot on both avenues.
pub(super) fn place_layer(runner: &mut NativeRunner, layer: usize, choice: u64) {
    for row in ["activate", "stable", "deactivate"] {
        menu_pick(
            runner,
            &format!("layers.{layer}.link.mapping.{row}.slot"),
            choice,
        );
    }
    menu_pick(runner, &format!("layers.{layer}.link.liveInst"), choice);
}

/// Picks the option `value` of the menu row `key`, which a fixed setup's row must offer.
pub(super) fn menu_pick_value(runner: &mut NativeRunner, key: &str, value: &str) {
    assert!(
        pick_value_if_shown(runner, key, value),
        "no menu row {key} offering {value}"
    );
    assert_shows(runner, key, value);
}

/// Picks the option `value` of the menu row `key`, if the row is shown and offers it; returns
/// whether it did.
pub(super) fn pick_value_if_shown(runner: &mut NativeRunner, key: &str, value: &str) -> bool {
    menu_choose(runner, key, |options| {
        options
            .iter()
            .position(|option| option == value)
            .unwrap_or(usize::MAX)
    })
    .is_some()
}

/// Picks an option of the enum row `key`; returns the option, if the row was there to pick from.
fn menu_choose(
    runner: &mut NativeRunner,
    key: &str,
    pick: impl FnOnce(&[String]) -> usize,
) -> Option<String> {
    runner.rebuild_menu();
    let Some(crate::native_menu::NativeMenuItem {
        value: crate::native_menu::NativeMenuValue::Enum { options, .. },
        ..
    }) = runner.menu.item_for_key(key)
    else {
        return None;
    };
    let option = options.get(pick(&options)).cloned()?;
    edit(runner, key, |menu| {
        menu.set_enum_value_for_key(key, &option)
    })
    .then_some(option)
}

/// Sets the number row `key`, which a fixed setup's row must be, to `value` within its range.
pub(super) fn menu_number(runner: &mut NativeRunner, key: &str, value: i32) {
    assert!(number_if_shown(runner, key, value), "no menu row {key}");
    assert_shows(runner, key, &value.to_string());
}

/// What the menu row `key` shows, if it is shown: the option of an enum row, the value of a
/// number row, `true` or `false` for an on/off row.
pub(super) fn menu_shown(runner: &mut NativeRunner, key: &str) -> Option<String> {
    use crate::native_menu::NativeMenuValue;
    runner.rebuild_menu();
    let item = runner.menu.item_for_key(key)?;
    match item.value {
        NativeMenuValue::Enum { options, selected } => options.get(selected).cloned(),
        NativeMenuValue::Number { value, .. } => Some(value.to_string()),
        NativeMenuValue::Bool { value } => Some(value.to_string()),
        _ => None,
    }
}

/// The menu row `key` shows `expected` once its edit applied: the option of an enum row, the
/// value of a number row, so a silent clamp or a row of another kind fails.
fn assert_shows(runner: &mut NativeRunner, key: &str, expected: &str) {
    let shown = menu_shown(runner, key);
    assert_eq!(shown.as_deref(), Some(expected), "menu row {key}");
}

/// Turns the on/off row `key`, which a fixed setup's row must be, on or off as a menu edit does;
/// returns whether it changed.
pub(super) fn menu_bool(runner: &mut NativeRunner, key: &str, on: bool) -> bool {
    use crate::native_menu::NativeMenuValue;
    runner.rebuild_menu();
    let changed = runner.menu.set_bool_value_for_key(key, on);
    if changed {
        runner.apply_or_schedule_menu_key(key).unwrap();
    }
    runner.rebuild_menu();
    let shown = runner.menu.item_for_key(key).map(|item| item.value);
    assert!(
        matches!(shown, Some(NativeMenuValue::Bool { value }) if value == on),
        "menu row {key} shows {shown:?}, not {on}"
    );
    changed
}

/// Sets the number row `key` if it is shown; returns whether it was.
pub(super) fn number_if_shown(runner: &mut NativeRunner, key: &str, value: i32) -> bool {
    runner.rebuild_menu();
    edit(runner, key, |menu| {
        menu.set_number_value_for_key(key, value)
    })
}

/// Edits the menu row `key` as the encoder does: focused and in editing while it applies.
/// Returns whether the row was there to focus.
fn edit(
    runner: &mut NativeRunner,
    key: &str,
    set: impl FnOnce(&mut NativeMenuModel) -> bool,
) -> bool {
    if !runner.menu.focus_item_key(key) {
        return false;
    }
    runner.menu.state.editing = true;
    if set(&mut runner.menu) {
        runner.apply_or_schedule_menu_key(key).unwrap();
        assert!(runner.pending.pending_menu_apply.is_none(), "{key} waits");
    }
    runner.menu.state.editing = false;
    true
}

/// Sets `key` as a CC, Aux or Fader binding does.
fn bind(runner: &mut NativeRunner, key: &str, value: Value) {
    let mut deltas = BTreeMap::new();
    if runner.apply_param_binding_value(key, value, &mut deltas)
        && key.starts_with(&format!("layers.{}.", runner.active_layer_index))
    {
        runner.refresh_active_mapping_config();
        runner.refresh_active_interpretation_profile();
    }
}

/// A Link setting through the menu or a binding, picked at random.
fn link_setting(
    runner: &mut NativeRunner,
    rng: &mut Rng,
    layer: usize,
    field: &str,
    options: &[&str],
) {
    let key = format!("layers.{layer}.link.{field}");
    let choice = rng.below(options.len() as u64);
    if rng.chance(50) {
        pick_if_shown(runner, &key, rng.below(16));
    } else {
        bind(runner, &key, json!(options[choice as usize]));
    }
}

/// Binds or unbinds `layer`'s X slot `slot` as the binding picker does: the slot's held source
/// goes with the binding it carried, so the value it held returns.
pub(super) fn set_x_binding(
    runner: &mut NativeRunner,
    layer: usize,
    slot: usize,
    binding: Option<NativeParamBinding>,
) {
    use crate::native_runner::modulation::source::{ModulationAxis, ModulationSourceId};
    let source = ModulationSourceId::layer_axis(layer, ModulationAxis::X, slot).unwrap();
    runner.clear_runtime_source_input(source);
    runner.layers[layer].param_mods.x[slot] = binding;
    runner.process_dirty_modulation_step(false).unwrap();
}

/// An X binding that moves the layer's Link `field` through `options` with each step's tiles.
pub(super) fn x_binding(layer: usize, field: &str, options: Vec<String>) -> NativeParamBinding {
    NativeParamBinding {
        key: format!("layers.{layer}.link.{field}"),
        label: Some(field.into()),
        kind: "enum".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options,
        invert: false,
    }
}

/// A new instrument type ends every key the slot held.
fn pick_type(runner: &mut NativeRunner, slot: usize, pick: impl FnOnce(&mut NativeRunner)) {
    let before = runner.instruments[slot].kind;
    pick(runner);
    if runner.instruments[slot].kind != before {
        let held = runner.held_keys.held(slot as u8).len();
        assert_eq!(held, 0, "slot {slot} keeps {held} keys after a type change");
    }
}

/// Paints a Delay Stamp on a tile, or with Shift on its row, as Delay Stamps Assign does; returns
/// the stamp the press painted.
pub(super) fn paint_stamp(runner: &mut NativeRunner, rng: &mut Rng, layer: usize) -> u8 {
    let (x, y) = (rng.below(8) as usize, rng.below(8) as usize);
    runner.display.ui.shift_held = rng.chance(30);
    runner.handle_delay_stamp_grid_press(layer, x, y);
    runner.display.ui.shift_held = false;
    runner.layers[layer].link.tile_delay_stamp(x, y)
}

/// Stamps a random note and level, or clears it, on a tile, or with Shift on its row, as Note
/// Mapping's Assign does; a poly layer always takes a whole row, so each lane keeps one pitch.
fn paint_note_stamp(runner: &mut NativeRunner, rng: &mut Rng, layer: usize, row: bool) {
    let selected = random_note_stamp(rng, 100).unwrap();
    runner.layers[layer].link.note_stamps.selected = selected;
    let (x, y) = (rng.below(8) as usize, rng.below(8) as usize);
    runner.display.ui.shift_held = row || rng.chance(30);
    runner.handle_note_stamp_grid_press(layer, x, y);
    runner.display.ui.shift_held = false;
}

/// Sets every Delay Stamp of `layer` to no Delay and no Retrig through the menu.
pub(super) fn clear_stamps(runner: &mut NativeRunner, layer: usize) {
    for stamp in 0..4 {
        let key = format!("layers.{layer}.link.delayStamps.{stamp}");
        menu_pick(runner, &format!("{key}.delay"), 0);
        menu_number(runner, &format!("{key}.retriggerCount"), 0);
    }
}

/// A Delay's place in its list or a Retrig, mostly short and now and then up to the stamp's limit.
fn timing(rng: &mut Rng, short: u64, max: u64) -> i32 {
    let steps = if rng.chance(20) {
        short + rng.below(max - short + 1)
    } else {
        rng.below(short)
    };
    steps as i32
}

impl Run {
    /// One random change on a changed layer or an instrument: Link, an Off row sent nowhere or
    /// elsewhere, instrument, gate, behavior, Play Transpose, an X binding, Step Rate, tempo,
    /// Gate, a tile stamp, a Delay Stamp, a note stamp or Note Mapping Mode, or a mute. The poly layers keep the rows, Axis and
    /// Sections that hold each lane to one pitch.
    pub(super) fn change(&mut self) {
        let (runner, rng) = (&mut self.runner, &mut self.rng);
        let layer = CHANGED[rng.below(CHANGED.len() as u64) as usize];
        let pinned = pinned(self.seed, layer);
        let prefix = format!("layers.{layer}.link");
        match rng.below(28) {
            0 if pinned => {}
            0 => {
                let row = ["activate", "stable", "deactivate"][rng.below(3) as usize];
                let slot = rng.below(6);
                for event in ["activate", "stable", "deactivate"] {
                    pick_if_shown(runner, &format!("{prefix}.mapping.{event}.slot"), slot + 1);
                }
                // Live Inst follows the rows half the time, and goes its own way otherwise.
                let live = if rng.chance(50) { slot } else { rng.below(6) };
                pick_if_shown(runner, &format!("{prefix}.liveInst"), live + 1);
                if row != "deactivate" {
                    let key = format!("{prefix}.mapping.{row}.action");
                    pick_if_shown(runner, &key, rng.below(3));
                }
                let key = format!("{prefix}.delayStamps.{}.delay", rng.below(4));
                menu_pick(runner, &key, timing(rng, 3, 11) as u64);
                // Now and then the Off goes nowhere or to another instrument, until the slots go
                // back home.
                let off = format!("{prefix}.mapping.deactivate");
                match rng.below(4) {
                    0 => {
                        pick_value_if_shown(runner, &format!("{off}.action"), "none");
                    }
                    1 => pick_if_shown(runner, &format!("{off}.slot"), (slot + 1) % 6 + 1),
                    _ => {}
                }
            }
            1 if stamps_notes(self.seed) && rng.chance(30) => {
                menu_pick(runner, &format!("{prefix}.pitch.mode"), rng.below(2));
            }
            1 => link_setting(
                runner,
                rng,
                layer,
                "pitch.root",
                &["C", "D", "E", "F#", "A"],
            ),
            2 => link_setting(runner, rng, layer, "scanMode", &["none", "scanning"]),
            3 if pinned => {}
            3 => link_setting(runner, rng, layer, "scanAxis", &["rows", "columns"]),
            4 => link_setting(runner, rng, layer, "scanDirection", &["forward", "reverse"]),
            5 if pinned => {}
            5 => link_setting(runner, rng, layer, "scanSections", &["1", "2", "4"]),
            6 => link_setting(
                runner,
                rng,
                layer,
                "arp.mode",
                &["none", "up", "down", "random", "custom"],
            ),
            7 => match rng.below(3) {
                0 => {
                    let key = format!("{prefix}.arp.octaveSpread");
                    number_if_shown(runner, &key, rng.below(4) as i32);
                }
                1 => link_setting(
                    runner,
                    rng,
                    layer,
                    "arp.speed",
                    &["1/64", "1/32T", "1/16", "1/8T", "1/4"],
                ),
                _ => link_setting(runner, rng, layer, "arp.timing", &["synced", "free"]),
            },
            8 => match rng.below(3) {
                0 => runner.toggle_layer_trigger_gate(layer),
                1 => runner.handle_trigger_gate_grid_press(rng.below(3) as usize, layer),
                _ => {
                    let modes = &["zero", "full"];
                    link_setting(runner, rng, layer, "triggerProbabilityMode", modes);
                }
            },
            // Slot 1 stays a Hold Synth, so the Sequencer's poly lanes there hold their keys and
            // their Offs matter.
            9 => {
                let slot = [0, 1, 2, 4, 5][rng.below(5) as usize];
                let key = format!("instruments.{slot}.noteBehavior");
                let mode = rng.below(2);
                if slot != 0 {
                    pick_if_shown(runner, &key, mode);
                }
            }
            10 => {
                let slot = [0, 2, 3, 4, 5][rng.below(5) as usize];
                pick_if_shown(runner, &format!("instruments.{slot}.noteOff"), rng.below(2));
            }
            11 => link_setting(runner, rng, layer, "scanUnit", &["1/16", "1/8", "1/32"]),
            12 => {
                let key = format!("{prefix}.notePreview");
                let on = rng.chance(50);
                if rng.chance(50) {
                    runner.rebuild_menu();
                    if runner.menu.set_bool_value_for_key(&key, on) {
                        runner.apply_or_schedule_menu_key(&key).unwrap();
                    }
                } else {
                    bind(runner, &key, json!(on));
                }
            }
            13 => bind(
                runner,
                &format!("{prefix}.arp.gatePct"),
                json!(20 + rng.below(80)),
            ),
            // A behavior pick takes its play style's Link setup, and back on Keys the grid starts
            // dark.
            14 if layer < KEYS_LAYERS => {
                runner.select_layer_behavior(layer, "sequencer").unwrap();
                runner.select_layer_behavior(layer, "keys").unwrap();
                self.lit[layer] = [false; GRID_WIDTH * GRID_HEIGHT];
                self.lift_fingers(&format!("{}*", self.step));
            }
            // An X binding moving the layer's Root, Arp Mode or, on a poly layer, Lanes with
            // each step's tiles, or none.
            15 => {
                let names = |all: &[&str]| all.iter().map(|name| (*name).to_string()).collect();
                let arp_modes = ArpMode::ALL.map(ArpMode::wire_name);
                let binding = match rng.below(4) {
                    0 => Some(x_binding(
                        layer,
                        "pitch.root",
                        names(platform_core::NOTE_SET_ROOTS),
                    )),
                    1 => Some(x_binding(layer, "arp.mode", names(&arp_modes))),
                    2 if pinned => Some(x_binding(layer, "scanLanes", names(&["poly", "mono"]))),
                    _ => None,
                };
                set_x_binding(runner, layer, 0, binding);
            }
            16 => bind(
                runner,
                &format!("{prefix}.pitch.ySteps"),
                json!(rng.below(3)),
            ),
            // Play Transpose, or a layer's Transpose toggle, with keys down; the plain layer
            // stays untransposed.
            17 => {
                let (x, y) = (rng.below(8) as usize, rng.below(8) as usize);
                if (x, y) != (0, PLAIN) && y != GRID_HEIGHT - 1 {
                    runner.handle_play_transpose_grid_press(x, y);
                }
            }
            18 => {
                let slot = rng.below(6) as usize;
                let choice = rng.below(16);
                if slot != 0 {
                    pick_type(runner, slot, |runner| {
                        pick_if_shown(runner, &format!("instruments.{slot}.type"), choice);
                    });
                }
            }
            19 => {
                let before = runner.instruments[4].midi_channel;
                let channel = 1 + rng.below(16) as i32;
                number_if_shown(runner, "instruments.4.midi.channel", channel);
                if runner.instruments[4].midi_channel != before {
                    let held = runner.held_keys.held(4).len();
                    assert_eq!(held, 0, "slot 4 keeps {held} keys after a channel change");
                }
            }
            // A Delay Stamp's Retrig, or a stamp painted on a tile or row.
            20 => {
                let key = format!("{prefix}.delayStamps.{}", rng.below(4));
                if rng.chance(50) {
                    menu_number(runner, &format!("{key}.retriggerCount"), timing(rng, 4, 8));
                } else {
                    paint_stamp(runner, rng, layer);
                }
            }
            21 => {
                let key = ["transport.swingA", "transport.swingB"][rng.below(2) as usize];
                menu_number(runner, key, 1 + rng.below(7) as i32);
            }
            // A slot back on its own type and Note Mode, so no seed loses an instrument for good.
            22 => {
                let slot = rng.below(6) as usize;
                let (kind, mode) = instrument(slot);
                pick_type(runner, slot, |runner| {
                    pick_value_if_shown(runner, &format!("instruments.{slot}.type"), kind);
                });
                pick_value_if_shown(runner, &format!("instruments.{slot}.noteBehavior"), mode);
            }
            23 if pinned => link_setting(runner, rng, layer, "scanLanes", &["poly", "mono"]),
            24 if stamps_notes(self.seed) && rng.chance(50) => {
                paint_note_stamp(runner, rng, layer, pinned);
            }
            // A tile stamped with another pad, as the Sampler or Drum assign page does.
            24 => {
                let (x, y) = (rng.below(8) as usize, rng.below(8) as usize);
                let pad = rng.below(4);
                if rng.chance(50) {
                    if runner.instruments[2].kind == InstrumentType::Sampler {
                        runner.handle_sample_assignment_grid_press(2, pad as usize, x, y);
                    }
                } else if runner.instruments[3].kind == InstrumentType::Drum {
                    runner.handle_drum_assignment_grid_press(3, pad as u8, x, y);
                }
            }
            25 => runner.toggle_instrument_mute(rng.below(6) as usize),
            // A new Build Step Rate, on the Build page with the layer selected or by a binding,
            // whose steps then carry the layer's presses and releases.
            26 => {
                let rates = ["1/16", "1/8", "1/32", "1/16T", "1/8T"];
                let rate = rates[rng.below(rates.len() as u64) as usize];
                if rng.chance(50) {
                    runner.select_active_layer(layer).unwrap();
                    pick_value_if_shown(runner, "algorithmStep", rate);
                    runner.select_active_layer(self.selected).unwrap();
                } else {
                    bind(
                        runner,
                        &format!("layers.{layer}.algorithmStep"),
                        json!(rate),
                    );
                }
            }
            // A new tempo or Gate while One-Shot notes sound.
            _ => {
                if rng.chance(50) {
                    menu_number(runner, "transport.bpm", 40 + rng.below(200) as i32);
                } else {
                    let key = format!("instruments.{}.gateMs", rng.below(6));
                    number_if_shown(runner, &key, 10 + rng.below(1990) as i32);
                }
            }
        }
    }
}
