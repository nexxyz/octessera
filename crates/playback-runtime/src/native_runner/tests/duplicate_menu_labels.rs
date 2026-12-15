//! No menu page shows two rows with one label: every page of the whole tree, pickers opened, on
//! every behavior (on every layer at once), every instrument type (in every slot at once) and
//! every FX type (in every bus and master slot offering it at once), each also with every patch
//! switch on so the rows a switch shows are walked too, and on the factory patch.

use super::*;
use crate::native_menu::{NativeMenuItem, NativeMenuValue};
use std::collections::BTreeSet;

/// Each page under `node` (its path from the root) whose rows repeat a label, with the label.
fn duplicate_labels(node: &NativeMenuItem, path: &str, found: &mut BTreeSet<String>) {
    let mut seen = BTreeSet::new();
    for row in &node.children {
        if !row.label.is_empty() && !seen.insert(row.label.as_str()) {
            found.insert(format!("{path} => {}", row.label));
        }
    }
    for row in &node.children {
        if !row.children.is_empty() {
            duplicate_labels(row, &format!("{path}/{}", row.label), found);
        }
    }
}

fn check(runner: &NativeRunner, case: &str, found: &mut BTreeSet<String>) {
    let mut here = BTreeSet::new();
    duplicate_labels(&runner.menu.browsable_root(), "", &mut here);
    found.extend(here.into_iter().map(|page| format!("{case} {page}")));
}

/// The options of the enum row `key`.
fn options(runner: &NativeRunner, key: &str) -> Vec<String> {
    match &runner.menu.item_for_key(key).unwrap().value {
        NativeMenuValue::Enum { options, .. } => options.clone(),
        other => panic!("{key} is no enum row: {other:?}"),
    }
}

/// Sets every row in `keys` that offers `value` to it.
fn set_all(runner: &mut NativeRunner, keys: &[String], value: &str) {
    for key in keys {
        if !options(runner, key).iter().any(|option| option == value) {
            continue;
        }
        if runner.menu.set_enum_value_for_key(key, value) {
            runner.apply_or_schedule_menu_key(key).unwrap();
        }
        assert_eq!(runner.menu.value_for_key(key).as_deref(), Some(value));
    }
    runner.rebuild_menu();
}

/// The keys of the patch's switches that are off: layer, instrument, mixer, Play, LFO and CC rows.
fn switches_off(node: &NativeMenuItem, keys: &mut Vec<String>) {
    const PATCH_ROOTS: [&str; 6] = [
        "layers.",
        "instruments.",
        "mixer.",
        "play.",
        "linkLfos.",
        "midiCc.",
    ];
    if let (Some(key), NativeMenuValue::Bool { value: false }) = (&node.key, &node.value) {
        if PATCH_ROOTS.iter().any(|root| key.starts_with(root)) {
            keys.push(key.clone());
        }
    }
    for child in &node.children {
        switches_off(child, keys);
    }
}

/// Turns every patch switch on, again for the switches the first ones show.
fn switches_on(runner: &mut NativeRunner) {
    for _ in 0..3 {
        let mut keys = Vec::new();
        switches_off(&runner.menu.root, &mut keys);
        if keys.is_empty() {
            return;
        }
        for key in keys {
            if runner.menu.set_bool_value_for_key(&key, true) {
                runner.apply_or_schedule_menu_key(&key).unwrap();
            }
        }
        runner.rebuild_menu();
    }
}

/// Checks `runner`, then checks it again with every patch switch on.
fn check_with_switches(runner: &mut NativeRunner, case: &str, found: &mut BTreeSet<String>) {
    check(runner, case, found);
    switches_on(runner);
    check(runner, &format!("{case} (switches on)"), found);
}

/// The keys of every FX slot's Type row.
fn fx_type_keys(node: &NativeMenuItem, keys: &mut Vec<String>) {
    if let Some(key) = &node.key {
        if key.starts_with("mixer.") && key.ends_with(".type") {
            keys.push(key.clone());
        }
    }
    for child in &node.children {
        fx_type_keys(child, keys);
    }
}

#[test]
fn no_menu_page_shows_two_rows_with_one_label() {
    let mut found = BTreeSet::new();

    let mut factory = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    factory
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    check(&factory, "factory", &mut found);

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for behavior in platform_core::list_native_behavior_ids() {
        for layer in (0..LAYER_COUNT).rev() {
            runner.select_layer_behavior(layer, behavior).unwrap();
        }
        runner.rebuild_menu();
        check_with_switches(&mut runner, behavior, &mut found);
    }

    let instrument_keys = (0..INSTRUMENT_COUNT)
        .map(|slot| format!("instruments.{slot}.type"))
        .collect::<Vec<_>>();
    for kind in options(&runner, &instrument_keys[0]) {
        set_all(&mut runner, &instrument_keys, &kind);
        check_with_switches(&mut runner, &format!("instrument {kind}"), &mut found);
    }

    let mut fx_keys = Vec::new();
    fx_type_keys(&runner.menu.root, &mut fx_keys);
    assert!(fx_keys.len() > 4, "{fx_keys:?}");
    let fx_kinds = fx_keys
        .iter()
        .flat_map(|key| options(&runner, key))
        .collect::<BTreeSet<_>>();
    for kind in fx_kinds {
        set_all(&mut runner, &fx_keys, &kind);
        check_with_switches(&mut runner, &format!("fx {kind}"), &mut found);
    }

    assert!(found.is_empty(), "pages repeating a label: {found:#?}");
}
