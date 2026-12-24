//! The curve a source sweeps along is its target's row's, whatever row that Type, Mode or
//! selection shows now.

use super::*;
use crate::native_menu::{NativeMenuValue, NumberCurve};
use crate::native_runner::modulation::target::classify_key;
use std::collections::BTreeSet;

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
    if runner.pending.pending_menu_apply.is_some() {
        let now = std::time::Instant::now() + std::time::Duration::from_secs(5);
        runner.apply_due_menu_key(now).unwrap();
    }
}

#[test]
fn a_target_sweeps_along_its_rows_curve_and_linearly_while_no_row_shows_it() {
    let mut keys = BTreeSet::new();
    each_setup(&mut |runner| collect_number_keys(&runner.menu.root, &mut keys));
    let mut curved = BTreeSet::new();
    let mut hidden = BTreeSet::new();
    each_setup(&mut |runner| {
        for key in &keys {
            let row = runner.menu.item_for_key(key).map(|item| item.value);
            let curve = match row {
                Some(NativeMenuValue::Number { curve, .. }) => curve,
                _ => {
                    hidden.insert(key.clone());
                    NumberCurve::Linear
                }
            };
            assert_eq!(runner.target_curve(key), curve, "{key}");
            if curve != NumberCurve::Linear {
                curved.insert(key.clone());
            }
        }
    });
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
    ] {
        assert!(curved.contains(key) && hidden.contains(key), "{key}");
    }
    assert!(curved.contains("play.xy.smoothingMs"));
}
