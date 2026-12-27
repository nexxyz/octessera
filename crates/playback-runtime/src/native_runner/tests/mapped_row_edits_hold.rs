//! Every row the mapping picker offers: with a CC mapped to it and held at its top, a menu edit
//! or a bound Aux turn moves the row, and the edit holds through the next full recomposition
//! (a mute toggle) instead of snapping back to the held CC value.

use super::in_place_menu_actions::press_key;
use super::mappable_rows::{row_ends, row_value};
use super::tempo_modulation::{midi_runner, send_cc};
use super::*;
use crate::native_menu::NativeMenuValue;

/// A target on every mapping slot but CC 1's, so each Invert and LFO row has one to act on.
fn map_every_slot(runner: &mut NativeRunner) {
    for lfo in &mut runner.link_lfos {
        lfo.target = Some(volume_binding());
    }
    for mapping in runner.midi_cc_mappings.iter_mut().skip(1) {
        mapping.target = Some(volume_binding());
    }
    for layer in &mut runner.layers {
        let mods = &mut layer.param_mods;
        for slot in mods
            .x
            .iter_mut()
            .chain(&mut mods.y)
            .chain(&mut mods.intensity)
        {
            *slot = Some(volume_binding());
        }
    }
    for column in &mut runner.faders.sliders {
        *column = [Some(volume_binding()), Some(volume_binding())];
    }
}

/// Every instrument type, a note-mode delay and a Custom Arp, with every mapping slot targeted.
fn varied(runner: &mut NativeRunner) {
    map_every_slot(runner);
    runner.layers[0].link.arp.mode = ArpMode::Custom;
    for (index, kind) in [
        InstrumentType::Fm,
        InstrumentType::Pluck,
        InstrumentType::Drum,
        InstrumentType::Sampler,
    ]
    .into_iter()
    .enumerate()
    {
        runner.instruments[index].kind = kind;
    }
    let mut deltas = std::collections::BTreeMap::new();
    for (key, value) in [
        ("mixer.buses.0.slot1.type", json!("delay")),
        ("mixer.buses.0.slot1.delay.timeMode", json!("note")),
    ] {
        runner.apply_param_binding_value(key, value, &mut deltas);
    }
}

/// One offered row of each kind: rows that differ only in their layer, slot or bus index share
/// their apply path; an instrument's rows are taken once per instrument type, as shared rows
/// such as Note Mode apply differently on a Sampler.
fn offered_rows(setup: fn(&mut NativeRunner)) -> Vec<String> {
    let mut runner = midi_runner();
    setup(&mut runner);
    runner.rebuild_menu();
    let mut offered = Vec::new();
    offered_bindings(
        &runner.menu.item_for_key("midiCc.0.target").unwrap(),
        &mut offered,
    );
    let mut kinds = std::collections::BTreeSet::new();
    offered
        .into_iter()
        .map(|binding| binding.key)
        .filter(|key| runner.menu.item_for_key(key).is_some())
        .filter(|key| {
            let shape = key
                .split('.')
                .map(|part| match part.parse::<usize>() {
                    Ok(_) => "N",
                    Err(_) => part,
                })
                .collect::<Vec<_>>()
                .join(".");
            let instrument = key
                .strip_prefix("instruments.")
                .and_then(|rest| rest.split_once('.'))
                .and_then(|(index, _)| index.parse::<usize>().ok())
                .map(|index| format!("{:?}", runner.instruments[index].kind));
            kinds.insert((instrument, shape))
        })
        .collect()
}

/// A runner with CC 1 mapped to `key` and sent to its top, and the end the edit moves it to.
fn held_at_top(setup: fn(&mut NativeRunner), key: &str) -> (NativeRunner, String) {
    let mut runner = midi_runner();
    setup(&mut runner);
    runner.rebuild_menu();
    super::rows_in_effect::bring_into_effect(&mut runner, key);
    let ends = row_ends(&runner, key);
    press_key(&mut runner, &format!("midiCc.0.target.{key}"));
    runner.midi_cc_mappings[0].cc = 1;
    send_cc(&mut runner, 1, 127);
    runner.rebuild_menu();
    let target = if row_value(&runner, key) == ends[0] {
        ends[1].clone()
    } else {
        ends[0].clone()
    };
    (runner, target)
}

/// Why the edit to `target` did not move the row or did not hold, if it failed.
fn edit_failure(runner: &mut NativeRunner, key: &str, target: &str, how: &str) -> Option<String> {
    runner.rebuild_menu();
    let edited = row_value(runner, key);
    if edited != target {
        return Some(format!(
            "{key}: the {how} left it at {edited}, not {target}"
        ));
    }
    runner.toggle_bus_mute(0);
    runner.rebuild_menu();
    let held = row_value(runner, key);
    (held != target)
        .then(|| format!("{key}: the {how} to {target} snapped back to {held} on a mute toggle"))
}

fn edit_in_menu(runner: &mut NativeRunner, key: &str, target: &str) {
    let set = match runner.menu.item_for_key(key).map(|item| item.value) {
        Some(NativeMenuValue::Number { .. }) => runner
            .menu
            .set_number_value_for_key(key, target.parse().unwrap()),
        Some(NativeMenuValue::Enum { .. }) => runner.menu.set_enum_value_for_key(key, target),
        Some(NativeMenuValue::Bool { .. }) => {
            runner.menu.set_bool_value_for_key(key, target == "true")
        }
        other => panic!("{key} is not a value row: {other:?}"),
    };
    assert!(set, "{key}");
    runner.apply_menu_key_at_edit_end(key).unwrap();
}

fn turn_aux_to(runner: &mut NativeRunner, key: &str, target: &str) {
    assert!(runner.menu.focus_item_key(key), "{key}");
    device_input(runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    device_input(runner, json!({ "type": "button_fn", "pressed": false }));
    let delta = if row_ends(runner, key)[0] == target {
        -100
    } else {
        100
    };
    for _ in 0..200 {
        if row_value(runner, key) == target {
            break;
        }
        device_input(
            runner,
            json!({ "type": "encoder_turn", "id": "aux1", "delta": delta }),
        );
    }
}

fn assert_offered_rows_hold_edits(setup: fn(&mut NativeRunner)) {
    let mut failures = Vec::new();
    for key in offered_rows(setup) {
        let (mut runner, target) = held_at_top(setup, &key);
        edit_in_menu(&mut runner, &key, &target);
        failures.extend(edit_failure(&mut runner, &key, &target, "menu edit"));

        let (mut runner, target) = held_at_top(setup, &key);
        turn_aux_to(&mut runner, &key, &target);
        failures.extend(edit_failure(&mut runner, &key, &target, "Aux turn"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn edits_of_the_default_patch_rows_hold_over_a_held_cc() {
    assert_offered_rows_hold_edits(map_every_slot);
}

#[test]
fn edits_of_voice_fx_lfo_invert_and_arp_pattern_rows_hold_over_a_held_cc() {
    assert_offered_rows_hold_edits(varied);
}
