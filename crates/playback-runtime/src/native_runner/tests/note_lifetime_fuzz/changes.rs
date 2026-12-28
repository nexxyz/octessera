//! The fuzz's random changes, made as the menu, a binding, the gate page or a stamp does.

use super::super::*;
use super::menu_edits::{
    menu_number, menu_pick, number_if_shown, pick_if_shown, pick_value_if_shown,
};
use super::setup::{instrument, pinned, random_note_stamp, stamps_notes, Rng, KEYS_LAYERS, PLAIN};
use super::Run;
use crate::native_runner::modulation::keys::parse_link_binding_key;
use std::collections::BTreeMap;

/// The layers a change, a schedule or a patch load reaches: all but the plain Keys layer, Life
/// and the wanderer.
pub(super) const CHANGED: [usize; 5] = [0, 1, 2, 4, 5];

/// Sets `key` as a CC, Aux or Fader binding does.
fn bind(runner: &mut NativeRunner, key: &str, value: Value) {
    let mut deltas = BTreeMap::new();
    if runner.apply_param_binding_value(key, value, &mut deltas) {
        if let Some((layer, _)) = parse_link_binding_key(key) {
            runner.refresh_layer_link(layer);
        }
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

/// Sets `layer`'s Change At to `step`, so the scan settings a phase makes act at once.
pub(super) fn free_scan(runner: &mut NativeRunner, layer: usize) {
    bind(
        runner,
        &format!("layers.{layer}.link.changeAt"),
        json!("step"),
    );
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

/// Stamps a random note, or clears it, on a tile, or with Shift on its row, as Note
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

/// Puts `layer`'s Intensity back at Amount 100 and Offset 0 through the menu, so a phase that
/// counts what the layer plays hears every event a random change may have brought to 0.
pub(super) fn full_intensity(runner: &mut NativeRunner, layer: usize) {
    menu_number(
        runner,
        &format!("layers.{layer}.link.intensity.amountPct"),
        100,
    );
    menu_number(runner, &format!("layers.{layer}.link.intensity.offset"), 0);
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
    /// Gate, a tile stamp, a Delay Stamp, a note stamp or Note Mapping Mode, an Intensity Offset
    /// or Amount that can bring every event to 0 and back, or a mute. The poly layers keep the rows, Axis and
    /// Sections that hold each lane to one pitch.
    pub(super) fn change(&mut self) {
        self.runner.catch_up_menu();
        let (runner, rng) = (&mut self.runner, &mut self.rng);
        let layer = CHANGED[rng.below(CHANGED.len() as u64) as usize];
        let pinned = pinned(self.seed, layer);
        let prefix = format!("layers.{layer}.link");
        match rng.below(29) {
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
            4 if rng.chance(30) => {
                let ats = ["step", "beat", "bar", "bar"];
                link_setting(runner, rng, layer, "changeAt", &ats);
            }
            4 => link_setting(
                runner,
                rng,
                layer,
                "scanDirection",
                &["forward", "reverse", "ping_pong"],
            ),
            5 if pinned => {}
            5 if rng.chance(50) => {
                link_setting(runner, rng, layer, "scanMapping", &["continue", "repeat"]);
            }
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
            11 => link_setting(
                runner,
                rng,
                layer,
                "scanUnit",
                &["1/16", "1/8", "1/32", "1/8T", "1/4"],
            ),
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
                let rates = ["1/16", "1/8", "1/32", "1/16T", "1/8T", "1/4"];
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
            // An Intensity Offset or Amount, through the menu or a binding, often bringing the
            // layer's events to 0, where they start no note and end their own tile's.
            27 => {
                let (field, values): (&str, &[i32]) = if rng.chance(70) {
                    ("offset", &[-127, -127, -90, -40, 0, 0, 30])
                } else {
                    ("amountPct", &[0, 0, 50, 100, 100, 200])
                };
                let value = values[rng.below(values.len() as u64) as usize];
                let key = format!("{prefix}.intensity.{field}");
                if rng.chance(50) {
                    number_if_shown(runner, &key, value);
                } else {
                    bind(runner, &key, json!(value));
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
