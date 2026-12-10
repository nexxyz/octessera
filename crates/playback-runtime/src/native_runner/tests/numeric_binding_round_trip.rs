use super::*;
use crate::native_menu::NativeParamBindingSpec;
use std::collections::BTreeMap;

const INSTRUMENT_KINDS: &[&str] = &["synth", "fm", "pluck", "drum", "sampler", "midi"];

fn offered_keys(
    runner: &mut NativeRunner,
    kind: &str,
    prefix: &str,
) -> Vec<NativeParamBindingSpec> {
    runner.rebuild_menu();
    let mut bindings = Vec::new();
    offered_bindings(&runner.menu.browsable_root(), &mut bindings);
    bindings.retain(|binding| binding.kind == kind && binding.key.starts_with(prefix));
    bindings.sort_by(|a, b| a.key.cmp(&b.key));
    bindings.dedup_by(|a, b| a.key == b.key);
    bindings
}

fn assert_binding_writes_what_the_menu_shows(
    runner: &mut NativeRunner,
    key: &str,
    min: i32,
    max: i32,
) {
    for written in [max, min + (max - min) / 2, min] {
        let mut behavior_deltas = BTreeMap::new();
        runner.apply_param_binding_value(key, json!(written), &mut behavior_deltas);
        runner.rebuild_menu();
        assert_eq!(
            runner.menu.number_for_key(key),
            Some(written),
            "{key} written {written}"
        );
        let binding = NativeParamBinding {
            key: key.into(),
            label: None,
            kind: "number".into(),
            min: Some(f64::from(min)),
            max: Some(f64::from(max)),
            step: Some(1.0),
            user_min: None,
            user_max: None,
            options: vec![],
            invert: false,
        };
        let resting =
            super::super::modulation::process_values::persistent_base_value(runner, &binding);
        assert!(
            (resting - f64::from(written)).abs() < 1e-6,
            "{key} rests at {resting} after writing {written}"
        );
    }
}

fn assert_targets_with_prefix(runner: &mut NativeRunner, prefix: &str) -> usize {
    let targets = offered_keys(runner, "number", prefix);
    for binding in &targets {
        let (Some(min), Some(max)) = (binding.min, binding.max) else {
            continue;
        };
        assert_binding_writes_what_the_menu_shows(runner, &binding.key, min.min(max), min.max(max));
    }
    targets.len()
}

/// The offered targets under `prefix` whose rows the menu shows now, each checked as
/// `assert_targets_with_prefix` does.
fn assert_shown_targets_with_prefix(
    runner: &mut NativeRunner,
    prefix: &str,
) -> std::collections::BTreeSet<String> {
    let mut checked = std::collections::BTreeSet::new();
    for binding in offered_keys(runner, "number", prefix) {
        let (Some(min), Some(max)) = (binding.min, binding.max) else {
            continue;
        };
        if runner.menu.item_for_key(&binding.key).is_some() {
            assert_binding_writes_what_the_menu_shows(
                runner,
                &binding.key,
                min.min(max),
                min.max(max),
            );
            checked.insert(binding.key);
        }
    }
    checked
}

#[test]
fn every_offered_instrument_target_writes_the_value_its_menu_row_shows() {
    for kind in INSTRUMENT_KINDS {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.instruments[0].kind = InstrumentType::from_wire_name(kind).unwrap();
        let checked = assert_targets_with_prefix(&mut runner, "instruments.0.");
        assert!(checked >= 2, "{kind} offered {checked} numeric targets");
        for binding in offered_keys(&mut runner, "number", "instruments.0.") {
            let field = &binding.key["instruments.0.".len()..];
            let value = json!(binding.min.unwrap_or(0));
            if let Some(command) =
                super::super::modulation::audio::instrument_modulation_audio_command(
                    0, field, &value,
                )
            {
                assert_eq!(
                    super::pi_audio_command_rejection(&command),
                    None,
                    "{kind} {field}"
                );
            }
        }
    }
}

#[test]
fn every_offered_fx_target_writes_the_value_its_menu_row_shows() {
    for fx in [
        "tremolo",
        "delay",
        "vibrato",
        "chorus",
        "flanger",
        "filter_lfo",
        "wah",
        "vinyl",
        "eq",
        "compressor",
        "reverb",
        "glitch",
        "auto_pan",
        "duck",
        "saturator",
        "distortion",
        "bitcrusher",
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mut deltas = BTreeMap::new();
        runner.apply_param_binding_value("mixer.buses.0.slot1.type", json!(fx), &mut deltas);
        assert_eq!(runner.fx_buses[0].slots[0].fx_type, fx);
        let checked = assert_targets_with_prefix(&mut runner, "mixer.buses.0.slot1.params.");
        assert!(checked >= 1, "{fx} offered no numeric targets");
    }
    for fx in ["vinyl", "eq", "compressor", "saturator", "distortion"] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mut deltas = BTreeMap::new();
        runner.apply_param_binding_value("mixer.master.slots.0.type", json!(fx), &mut deltas);
        assert_eq!(runner.global_fx_slots[0], fx);
        let checked = assert_targets_with_prefix(&mut runner, "mixer.master.slots.0.params.");
        assert!(checked >= 1, "global {fx} offered no numeric targets");
    }
}

#[test]
fn every_offered_link_bus_and_sound_target_writes_the_value_its_menu_row_shows() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut deltas = BTreeMap::new();
    runner.apply_param_binding_value("layers.0.link.scanMode", json!("scanning"), &mut deltas);
    for toggle in offered_keys(&mut runner, "bool", "layers.0.link.") {
        if toggle.key.ends_with(".enabled") {
            runner.apply_param_binding_value(&toggle.key, json!(true), &mut deltas);
        }
    }
    // Octaves shows with the Arp off and Length in Custom, so the two passes check every target.
    let mut link = assert_shown_targets_with_prefix(&mut runner, "layers.0.link.");
    runner.apply_param_binding_value("layers.0.link.arp.mode", json!("custom"), &mut deltas);
    link.extend(assert_shown_targets_with_prefix(
        &mut runner,
        "layers.0.link.",
    ));
    let offered = offered_keys(&mut runner, "number", "layers.0.link.")
        .into_iter()
        .filter(|binding| binding.min.is_some() && binding.max.is_some())
        .map(|binding| binding.key)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(link, offered);
    let link = link.len();
    let buses = assert_targets_with_prefix(&mut runner, "mixer.buses.0.");
    let sound = assert_targets_with_prefix(&mut runner, "sound.");
    assert!(link >= 4, "link offered {link}");
    assert!(buses >= 2, "bus mixer offered {buses}");
    assert!(sound >= 1, "sound offered {sound}");
}
