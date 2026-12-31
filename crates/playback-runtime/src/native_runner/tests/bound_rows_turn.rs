//! Fn and an Aux click take every value row that is no System setting, and the Aux then turns it.

use super::in_place_menu_rows::runner_with_instrument;
use super::*;
use crate::native_menu::{NativeMenuItem, NativeMenuValue};

fn send_input(runner: &mut NativeRunner, input: Value) -> Result<(), String> {
    runner
        .send(HostMessage::DeviceInput {
            input,
            request_snapshot: None,
        })
        .map(|_| ())
}

fn value_keys(item: &NativeMenuItem, keys: &mut Vec<String>) {
    if matches!(
        item.value,
        NativeMenuValue::Number { .. }
            | NativeMenuValue::Enum { .. }
            | NativeMenuValue::Bool { .. }
    ) {
        keys.extend(item.key.clone());
    }
    for child in &item.children {
        value_keys(child, keys);
    }
}

/// The value of the row with `key`, as text.
fn row_value(runner: &NativeRunner, key: &str) -> Option<String> {
    let number = || Some(runner.menu.number_for_key(key)?.to_string());
    runner.menu.value_for_key(key).or_else(number)
}

/// Binds Aux 1 to every shown row whose key holds `part`, one after the other, and turns it both
/// ways: how many rows it took.
fn turn_every_row(runner: &mut NativeRunner, name: &str, part: &str) -> usize {
    runner.aux_auto_map_enabled = false;
    let mut keys = Vec::new();
    value_keys(&runner.menu.root, &mut keys);
    keys.retain(|key| key.contains(part));
    keys.sort_by_key(|key| key.ends_with("ype") || key.ends_with(".mode"));
    let mut taken = 0;
    for key in keys {
        if runner.menu.hides_key(&key) || !runner.menu.focus_item_key(&key) {
            continue;
        }
        for input in [
            json!({ "type": "button_fn", "pressed": true }),
            json!({ "type": "encoder_press", "id": "aux1" }),
            json!({ "type": "button_fn", "pressed": false }),
        ] {
            send_input(runner, input).unwrap();
        }
        let toast = runner.display.toast.as_ref().unwrap().message.clone();
        assert!(toast.contains("Bound"), "{name}: {key}: {toast}");
        taken += 1;
        let before = row_value(runner, &key);
        let mut moved = false;
        for delta in [1, -1, -1] {
            let input = json!({ "type": "encoder_turn", "id": "aux1", "delta": delta });
            if let Err(error) = send_input(runner, input) {
                panic!("{name}: {key}: {error}");
            }
            moved |= row_value(runner, &key) != before;
        }
        assert!(moved, "{name}: {key} stayed at {before:?}");
    }
    taken
}

#[test]
fn an_aux_turns_every_row_it_takes_in_every_instrument_type() {
    for kind in InstrumentType::ALL {
        let name = kind.wire_name();
        let mut runner = runner_with_instrument(name);
        let taken = turn_every_row(&mut runner, name, "instruments.0.");
        assert!(taken > 5 || kind == InstrumentType::None, "{name}: {taken}");
    }
}

#[test]
fn an_aux_turns_every_row_it_takes_in_every_behavior() {
    for behavior in platform_core::list_native_behavior_ids() {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, behavior);
        runner.select_layer_behavior(1, behavior).unwrap();
        for part in ["layers.0.build", "layers.1.", "algorithmStep"] {
            let taken = turn_every_row(&mut runner, behavior, part);
            assert!(taken > 0 || *behavior == "none", "{behavior}: {part}");
        }
    }
}

#[test]
fn an_aux_turns_every_row_it_takes_outside_build_and_the_instruments() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let link = &mut runner.layers[0].link;
    link.arp.mode = ArpMode::Custom;
    link.scan_mode = ScanMode::Scanning;
    link.scan_sections = 4;
    for axis in [ModulationAxis::X, ModulationAxis::Y] {
        link.lane_mut(axis, LaneKind::Velocity).enabled = true;
        link.lane_mut(axis, LaneKind::FilterCutoff).enabled = true;
    }
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(volume_binding());
    for lfo in &mut runner.link_lfos {
        lfo.target = Some(volume_binding());
    }
    runner.midi_cc_mappings[1].target = Some(volume_binding());
    runner.faders.sliders[1][0] = Some(volume_binding());
    runner.rebuild_menu();
    for part in ["layers.0.", "linkLfos.", "midiCc.", "mixer.", "play."] {
        assert!(turn_every_row(&mut runner, "patch", part) > 0, "{part}");
    }
}
