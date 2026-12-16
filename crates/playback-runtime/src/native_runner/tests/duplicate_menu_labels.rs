//! Menu labels that must tell rows apart, checked on the whole menu tree with its parameter pickers
//! opened (`browsable_root`), case by case: the factory patch, then fresh runners that between
//! them hold every behavior (eight to a runner, one per layer), every instrument type (one per
//! slot) and every FX type (filling every slot of a bus, or of the master chain, so its slots
//! number themselves). Every case but the factory one is checked as it starts and again with every
//! patch switch on (layer, instrument, mixer, Play, LFO and CC switches, repeated until each is
//! on or refuses, as an Invert or an LFO's Enabled does without a target), so the rows a switch
//! shows are walked too. The active layer's Build page, which adds the behavior's actions, is
//! checked for each behavior on its own, pickers open and its switches on.
//! Rows another enum shows (Note Mode, Loop, a filter or wave type) are walked only in the value
//! the case starts with: sweeping every enum value would multiply the cases.
//!
//! In each, no page may show two rows with one label, no two bindable keys may share the target
//! label their toast shows (`I1 Vibrato`, `B1 Rvb Mix`), every key bindable with the switches on
//! toasts a proper name, never part of its key, also while those switches hide its row, and the
//! help of every bindable row the switches show is titled with the row's name. Every bindable key
//! under a typed slot (a layer's behavior, an instrument, a bus or Global FX slot, the Play FX
//! editor) names the type the slot plays, so no key can be offered under two of its types.

use super::*;
use crate::native_menu::{NativeMenuAction, NativeMenuItem, NativeMenuValue};
use crate::native_runner::instrument_type::INSTRUMENT_TYPE_BLOCKS;
use std::collections::{BTreeMap, BTreeSet};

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

/// Every key a parameter picker under `node` binds.
fn bindable_keys(node: &NativeMenuItem, keys: &mut BTreeSet<String>) {
    if let NativeMenuValue::Action(NativeMenuAction::SetParamBinding { binding, .. }) = &node.value
    {
        keys.insert(binding.key.clone());
    }
    for child in &node.children {
        bindable_keys(child, keys);
    }
}

/// Checks `runner`'s pages and target names; returns the keys its pickers bind.
fn check(runner: &NativeRunner, case: &str, found: &mut BTreeSet<String>) -> BTreeSet<String> {
    let root = runner.menu.browsable_root();
    let mut pages = BTreeSet::new();
    duplicate_labels(&root, "", &mut pages);
    found.extend(pages.into_iter().map(|page| format!("{case} {page}")));

    let mut keys = BTreeSet::new();
    bindable_keys(&root, &mut keys);
    for key in &keys {
        if let Some((slot, active)) = typed_slot(runner, key) {
            if key.strip_prefix(&format!("{slot}.{active}.")).is_none() {
                found.insert(format!("{case} key {key} lacks {slot}'s type {active}"));
            }
        }
    }
    let mut by_label = BTreeMap::<String, Vec<&str>>::new();
    for key in &keys {
        by_label
            .entry(runner.aux_key_label_with_target(key))
            .or_default()
            .push(key);
    }
    found.extend(
        by_label
            .into_iter()
            .filter(|(_, keys)| keys.len() > 1)
            .map(|(label, keys)| format!("{case} target {label}: {keys:?}")),
    );
    keys
}

/// The typed slot `key` belongs to, as its key prefix and the namespace of the type it plays now;
/// `None` for a key outside every typed slot.
fn typed_slot(runner: &NativeRunner, key: &str) -> Option<(String, String)> {
    let parts = key.split('.').collect::<Vec<_>>();
    let index = |at: usize| parts.get(at)?.parse::<usize>().ok();
    let (slot, active) = match parts.as_slice() {
        ["layers", _, "build", _, _, ..] => (3, runner.layers.get(index(1)?)?.behavior_id.clone()),
        ["instruments", _, block, ..] if INSTRUMENT_TYPE_BLOCKS.contains(block) => {
            let kind = runner.instruments.get(index(1)?)?.kind;
            (2, kind.type_block().unwrap_or("none").into())
        }
        ["mixer", "buses", _, slot, _, _, ..] => {
            let slot = slot.strip_prefix("slot")?.parse::<usize>().ok()?;
            let bus = runner.fx_buses.get(index(2)?)?;
            (4, bus.slots.get(slot - 1)?.fx_type.clone())
        }
        ["mixer", "master", "slots", _, _, _, ..] => {
            (4, runner.global_fx_slots.get(index(3)?)?.clone())
        }
        ["play", "fx", _, _, ..] => (2, runner.play_fx_selected.fx_type.clone()),
        _ => return None,
    };
    Some((parts[..slot].join("."), active))
}

/// The options of the enum row `key`.
fn options(runner: &NativeRunner, key: &str) -> Vec<String> {
    match &runner.menu.item_for_key(key).unwrap().value {
        NativeMenuValue::Enum { options, .. } => options.clone(),
        other => panic!("{key} is no enum row: {other:?}"),
    }
}

/// Sets each enum row of `rows` to its value.
fn set_types(runner: &mut NativeRunner, rows: &[(String, String)]) {
    for (key, value) in rows {
        if runner.menu.set_enum_value_for_key(key, value) {
            runner.apply_or_schedule_menu_key(key).unwrap();
        }
        assert_eq!(
            runner.menu.value_for_key(key).as_ref(),
            Some(value),
            "{key}"
        );
    }
    runner.rebuild_menu();
}

/// The keys of the patch's switches that are off: the active layer's Build switches and layer,
/// instrument, mixer, Play, LFO and CC rows.
fn switches_off(node: &NativeMenuItem, keys: &mut Vec<String>) {
    const PATCH_ROOTS: [&str; 7] = [
        "behavior.",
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

/// Turns every patch switch on, again for the switches the first ones show, until every switch
/// is on or refuses to turn on: an Invert or an LFO's Enabled stays off while it has no target.
fn switches_on(runner: &mut NativeRunner) {
    let mut refused = BTreeSet::new();
    for _ in 0..4 {
        let mut keys = Vec::new();
        switches_off(&runner.menu.root, &mut keys);
        keys.retain(|key| !refused.contains(key));
        if keys.is_empty() {
            return;
        }
        for key in &keys {
            if runner.menu.set_bool_value_for_key(key, true) {
                runner.apply_or_schedule_menu_key(key).unwrap();
            }
        }
        runner.rebuild_menu();
        let mut still_off = Vec::new();
        switches_off(&runner.menu.root, &mut still_off);
        refused.extend(still_off.into_iter().filter(|key| keys.contains(key)));
    }
    let mut keys = Vec::new();
    switches_off(&runner.menu.root, &mut keys);
    keys.retain(|key| !refused.contains(key));
    assert!(keys.is_empty(), "switches never tried: {keys:?}");
}

/// Checks the runner `make` builds, then one with every patch switch on, and names every key the
/// second one binds as the first, which hides the rows those switches show, would toast it.
/// A row whose help hangs on its menu path (a bus slot's Attack, worded for Duck or Compressor)
/// is held to the title that help gives it.
fn check_with_switches(make: impl Fn() -> NativeRunner, case: &str, found: &mut BTreeSet<String>) {
    let off = make();
    check(&off, case, found);
    let mut on = make();
    switches_on(&mut on);
    for key in check(&on, &format!("{case} (switches on)"), found) {
        let label = off.aux_key_label_with_target(&key);
        if raw_key_fragment(&label) {
            found.insert(format!("{case} hidden target {key}: {label}"));
        }
        let Some(item) = on.menu.item_for_key(&key) else {
            continue;
        };
        let row = match on.menu.binding_spec_for_key(&key).and_then(|row| row.label) {
            Some(group) if item.label == "Enabled" => group,
            _ => item.label,
        };
        let title = crate::native_help::help_title_for_key(&key).or_else(|| {
            assert!(on.menu.focus_item_key(&key), "{key}");
            let target = on.menu.current_help_target()?;
            crate::native_help::resolve_native_help(&target).map(|help| help.title)
        });
        if title.as_deref() != Some(row.as_str()) {
            found.insert(format!("help title {key}: {title:?}, row {row:?}"));
        }
    }
}

/// Whether `label` shows part of a key instead of a name: a dotted path, a camelCase word or a
/// lowercase last word (`curve`; a lowercase word inside a name, as in `Vel to Index`, is fine).
fn raw_key_fragment(label: &str) -> bool {
    let lowercase_tail = label
        .rsplit(' ')
        .next()
        .and_then(|word| word.chars().next())
        .is_some_and(|first| first.is_ascii_lowercase());
    lowercase_tail
        || label.split(' ').any(|word| {
            word.trim_end_matches('.').contains('.')
                || word
                    .as_bytes()
                    .windows(2)
                    .any(|pair| pair[0].is_ascii_lowercase() && pair[1].is_ascii_uppercase())
        })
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

fn fresh_runner() -> NativeRunner {
    NativeRunner::new(NativeRunnerConfig::default()).unwrap()
}

/// Each FX slot's Type row with the type it gets in round `round`: every bus, and the master
/// chain, fills all its slots with one type, so over the rounds every type fills one of each.
fn fx_round(runner: &NativeRunner, fx_keys: &[String], round: usize) -> Vec<(String, String)> {
    let mut chains = Vec::<(&str, Vec<&String>)>::new();
    for key in fx_keys {
        let chain = key.split(".slot").next().unwrap();
        match chains.iter_mut().find(|(name, _)| *name == chain) {
            Some((_, keys)) => keys.push(key),
            None => chains.push((chain, vec![key])),
        }
    }
    let mut rows = Vec::new();
    for (index, (_, keys)) in chains.iter().enumerate() {
        let kinds = options(runner, keys[0]);
        let like = |other: &(&str, Vec<&String>)| options(runner, other.1[0]) == kinds;
        let place = chains[..index].iter().filter(|other| like(other)).count();
        let count = chains.iter().filter(|other| like(other)).count();
        let kind = &kinds[(round * count + place) % kinds.len()];
        rows.extend(keys.iter().map(|key| ((*key).clone(), kind.clone())));
    }
    rows
}

#[test]
fn no_menu_page_repeats_a_label_and_no_two_targets_share_one() {
    let mut found = BTreeSet::new();

    let mut factory = fresh_runner();
    factory
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    check(&factory, "factory", &mut found);

    let behaviors = platform_core::list_native_behavior_ids();
    for chunk in behaviors.chunks(LAYER_COUNT) {
        let make = || {
            let mut runner = fresh_runner();
            for (layer, behavior) in chunk.iter().enumerate().rev() {
                runner.select_layer_behavior(layer, behavior).unwrap();
            }
            runner.rebuild_menu();
            runner
        };
        check_with_switches(make, &chunk.join(" "), &mut found);
    }
    let mut active = fresh_runner();
    for behavior in behaviors {
        active.select_layer_behavior(0, behavior).unwrap();
        switches_on(&mut active);
        let mut pages = BTreeSet::new();
        duplicate_labels(&active.menu.browsable_root(), "", &mut pages);
        found.extend(
            pages
                .into_iter()
                .map(|page| format!("active {behavior} {page}")),
        );
    }

    let types = options(&fresh_runner(), "instruments.0.type");
    for chunk in types.chunks(INSTRUMENT_COUNT) {
        let rows = chunk
            .iter()
            .enumerate()
            .map(|(slot, kind)| (format!("instruments.{slot}.type"), kind.clone()))
            .collect::<Vec<_>>();
        let make = || {
            let mut runner = fresh_runner();
            set_types(&mut runner, &rows);
            runner
        };
        check_with_switches(
            make,
            &format!("instruments {}", chunk.join(" ")),
            &mut found,
        );
    }

    let mut fx_keys = Vec::new();
    let runner = fresh_runner();
    fx_type_keys(&runner.menu.root, &mut fx_keys);
    assert!(fx_keys.len() > 4, "{fx_keys:?}");
    let mut unfilled = fx_keys
        .iter()
        .flat_map(|key| {
            let kinds = options(&runner, key);
            kinds
                .clone()
                .into_iter()
                .map(move |kind| (kinds.clone(), kind))
        })
        .collect::<BTreeSet<_>>();
    for round in 0.. {
        if unfilled.is_empty() {
            break;
        }
        let rows = fx_round(&runner, &fx_keys, round);
        for (key, kind) in &rows {
            unfilled.remove(&(options(&runner, key), kind.clone()));
        }
        let make = || {
            let mut runner = fresh_runner();
            set_types(&mut runner, &rows);
            runner
        };
        check_with_switches(make, &format!("fx round {round}"), &mut found);
    }

    assert!(
        found.is_empty(),
        "labels that do not tell rows apart: {found:#?}"
    );
}

#[test]
fn raw_key_fragments_are_told_from_names() {
    for raw in ["L1 X Bend curve", "L1 gridOffset", "I1 synth.osc1.waveform"] {
        assert!(raw_key_fragment(raw), "{raw}");
    }
    for name in [
        "L1 X Bend Curve",
        "I1 Vel to Index",
        "I1 MIDI Inst.",
        "L1 Out of Range",
    ] {
        assert!(!raw_key_fragment(name), "{name}");
    }
}

#[test]
fn a_switched_off_lanes_curve_toasts_its_name() {
    let runner = fresh_runner();
    assert_eq!(runner.menu.item_for_key("layers.0.link.x.bend.curve"), None);
    assert_eq!(
        runner.aux_key_label_with_target("layers.0.link.x.bend.curve"),
        "L1 X Bend Curve"
    );
}

#[test]
fn typed_slot_keys_name_their_slot_and_its_type() {
    let runner = fresh_runner();
    let fx_type = runner.fx_buses[0].slots[0].fx_type.clone();
    for (key, slot, active) in [
        (
            "layers.0.build.life.randomTickInterval",
            "layers.0.build",
            "life",
        ),
        ("instruments.0.fm.index", "instruments.0", "synth"),
        (
            "mixer.buses.0.slot1.params.mixPct",
            "mixer.buses.0.slot1",
            &fx_type,
        ),
        ("play.fx.freeze.mixPct", "play.fx", "none"),
    ] {
        assert_eq!(
            typed_slot(&runner, key),
            Some((slot.to_string(), active.to_string())),
            "{key}"
        );
    }
    for key in [
        "layers.0.build.seeded",
        "layers.0.algorithmStep",
        "instruments.0.mixer.volume",
        "mixer.buses.0.slot1.type",
        "mixer.master.slots.0.type",
        "play.fx.type",
    ] {
        assert_eq!(typed_slot(&runner, key), None, "{key}");
    }
}
