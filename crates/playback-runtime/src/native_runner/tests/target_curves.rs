//! The curve a source sweeps along is its target's row's, whatever row that Type, Mode or
//! selection shows now.

use super::*;
use crate::native_menu::{NativeMenuValue, NumberCurve};
use crate::native_runner::modulation::target::classify_key;
use crate::native_runner::target_curve::target_curve;
use std::collections::{BTreeMap, BTreeSet};

fn enum_options(runner: &NativeRunner, key: &str) -> Vec<String> {
    match runner.menu.item_for_key(key).map(|item| item.value) {
        Some(NativeMenuValue::Enum { options, .. }) => options,
        value => panic!("{key} is a choice row, not {value:?}"),
    }
}

fn collect_number_keys(item: &crate::native_menu::NativeMenuItem, keys: &mut BTreeSet<String>) {
    if let (Some(key), NativeMenuValue::Number { .. }) = (&item.key, &item.value) {
        if classify_key(key).is_some() {
            keys.insert(key.clone());
        }
    }
    for child in &item.children {
        collect_number_keys(child, keys);
    }
}

/// Every choice of a Type, with each Mode, Rate Mode and selection its rows offer both ways.
fn each_setup(check: &mut dyn FnMut(&NativeRunner)) {
    for (slot, switches) in [
        (
            "instruments.0",
            &[
                "noteBehavior",
                "gateMode",
                "midiDrum.gateMode",
                "vibrato.rateMode",
                "drum.voice",
                "sample.selectedSlot",
            ][..],
        ),
        ("mixer.buses.0.slot1", &["Mode"]),
        ("mixer.master.slots.0", &["Mode"]),
        ("play.fx", &["Mode"]),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let type_key = format!("{slot}.type");
        for kind in enum_options(&runner, &type_key) {
            set(&mut runner, &type_key, &kind);
            check(&runner);
            let mut rows = Vec::new();
            choice_rows(&runner.menu.root, &mut rows);
            for key in rows {
                let of_slot = key.starts_with(&format!("{slot}."));
                if !of_slot || !switches.iter().any(|switch| key.ends_with(switch)) {
                    continue;
                }
                let options = enum_options(&runner, &key);
                for option in options.iter().rev().chain(options.first()) {
                    set(&mut runner, &key, option);
                    check(&runner);
                }
            }
        }
    }
}

fn choice_rows(item: &crate::native_menu::NativeMenuItem, rows: &mut Vec<String>) {
    if let (Some(key), NativeMenuValue::Enum { .. }) = (&item.key, &item.value) {
        rows.push(key.clone());
    }
    for child in &item.children {
        choice_rows(child, rows);
    }
}

fn set(runner: &mut NativeRunner, key: &str, value: &str) {
    runner.menu.set_enum_value_for_key(key, value);
    runner.apply_or_schedule_menu_key(key).unwrap();
}

#[test]
fn a_target_sweeps_along_its_rows_curve_also_while_no_row_shows_it() {
    let mut curves = BTreeMap::new();
    let mut keys = BTreeSet::new();
    each_setup(&mut |runner| {
        collect_number_keys(&runner.menu.root, &mut keys);
        for key in &keys {
            let row = runner.menu.item_for_key(key).map(|item| item.value);
            if let Some(NativeMenuValue::Number { curve, .. }) = row {
                assert_eq!(*curves.entry(key.clone()).or_insert(curve), curve, "{key}");
            }
        }
    });
    for (key, curve) in &curves {
        assert_eq!(target_curve(key), *curve, "{key}");
    }
    for key in [
        "instruments.0.gateMs",
        "instruments.0.midiDrum.gateMs",
        "instruments.0.vibrato.rateHz",
        "instruments.0.glide.timeMs",
        "instruments.0.sample.filterEnv.decayMs",
        "instruments.0.drum.voices.7.decayMs",
        "mixer.buses.0.slot1.delay.timeMs",
        "mixer.buses.0.slot1.delay.feedback",
        "mixer.master.slots.0.eq.midQ",
        "play.fx.stutter.rateHz",
        "play.xy.smoothingMs",
    ] {
        assert_ne!(curves[key], NumberCurve::Linear, "{key}");
    }
}

/// A CC resting on a setting gives it the same value whatever hides its row, through every
/// recomposition and when it moves there again.
#[test]
fn a_resting_control_keeps_its_value_when_its_row_is_hidden() {
    const CC: [u8; 3] = [0xB0, 20, 47];
    let stored = |runner: &NativeRunner, row: &str| {
        let instrument = &runner.instruments[0];
        match row {
            "gateMs" => i64::from(instrument.gate.ms),
            _ => instrument.drum_config["voices"][0]["decayMs"]
                .as_i64()
                .unwrap(),
        }
    };
    for (kind, row, hides, choice) in [
        ("drum", "drum.voices.0.decayMs", "drum.voice", "V2: "),
        ("synth", "gateMs", "noteBehavior", "hold"),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.test_set_midi_enabled(true);
        set(&mut runner, "instruments.0.type", kind);
        runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
        runner.rebuild_menu();
        let key = format!("instruments.0.{row}");
        in_place_menu_actions::press_key(&mut runner, &format!("midiCc.0.target.{key}"));
        runner.midi_cc_mappings[0].cc = CC[1];
        let unmoved = stored(&runner, row);
        wheels::send(&mut runner, &CC);
        let shown = stored(&runner, row);
        assert_ne!(shown, unmoved, "{key} moves");
        let hides = format!("instruments.0.{hides}");
        runner.catch_up_menu();
        let options = enum_options(&runner, &hides);
        let option = options.iter().find(|option| option.starts_with(choice));
        set(&mut runner, &hides, option.unwrap());
        runner.rebuild_menu();
        assert_eq!(runner.menu_row_value(&key), None, "{key} is hidden");
        runner.toggle_bus_mute(0);
        assert_eq!(stored(&runner, row), shown, "{key} after a mute");
        wheels::send(&mut runner, &[0xB0, CC[1], 90]);
        wheels::send(&mut runner, &CC);
        assert_eq!(stored(&runner, row), shown, "{key} moved there again");
    }
}
