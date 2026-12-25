//! A bound picker keeps naming its target as the target's toast does when what that name reads
//! changes on a fast path: an FX slot's effect, a layer's behavior or an instrument's kind (whose
//! rows keep their names, so a stale picker shows the refresh).

use super::binding_fixtures::number_binding;
use super::hidden_bound_rows::{offered, runner_in, CONTEXTS};
use super::in_place_menu_rows::assert_matches_fresh_build;
use super::tempo_modulation::set_menu_enum;
use super::*;

const PICKERS: [&str; 3] = [
    "midiCc.0.target",
    "linkLfos.0.target",
    "play.faders.0.target",
];

fn bind_everywhere(runner: &mut NativeRunner, key: &str) {
    let binding = number_binding(key, "Saved long ago", 0.0, 100.0, 1.0);
    runner.midi_cc_mappings[0].target = Some(binding.clone());
    runner.link_lfos[0].target = Some(binding.clone());
    runner.faders.sliders[0][0] = Some(binding);
    runner.rebuild_menu();
}

fn assert_pickers_name(runner: &NativeRunner, key: &str) -> String {
    let name = runner.aux_key_label_with_target(key);
    for picker in PICKERS {
        assert_eq!(
            runner.menu.item_for_key(picker).unwrap().label,
            format!("Target: {name}"),
            "{picker}"
        );
    }
    name
}

#[test]
fn a_bus_slot_effect_change_keeps_its_bound_pickers_on_the_effect_they_name() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mix = "mixer.buses.0.slot1.reverb.mixPct";
    set_menu_enum(&mut runner, "mixer.buses.0.slot1.type", "reverb");
    bind_everywhere(&mut runner, mix);
    assert_eq!(assert_pickers_name(&runner, mix), "B1 Rvb Mix");

    set_menu_enum(&mut runner, "mixer.buses.0.slot1.type", "delay");
    runner.messages_with_snapshot().unwrap();
    assert_eq!(assert_pickers_name(&runner, mix), "B1 Rvb Mix");
}

#[test]
fn a_layer_behavior_change_names_its_bound_pickers_again() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let key = "layers.2.build.brain.randomSeedCells";
    runner.select_layer_behavior(2, "brain").unwrap();
    bind_everywhere(&mut runner, key);
    assert_eq!(assert_pickers_name(&runner, key), "L3 Count");
    let stale = number_binding(key, "Stale", 0.0, 100.0, 1.0);
    for picker in PICKERS {
        let spec = super::super::param_binding_spec_from_native(&stale);
        runner.menu.show_param_binding(picker, Some(&spec));
    }

    runner.select_layer_behavior(2, "life").unwrap();
    runner.messages_with_snapshot().unwrap();
    assert_eq!(assert_pickers_name(&runner, key), "L3 Count");
}

#[test]
fn an_instrument_kind_change_names_its_bound_pickers_again() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let key = "instruments.0.mixer.volume";
    bind_everywhere(&mut runner, key);
    let name = assert_pickers_name(&runner, key);
    let stale = number_binding(key, "Stale", 0.0, 100.0, 1.0);
    for picker in PICKERS {
        let spec = super::super::param_binding_spec_from_native(&stale);
        runner.menu.show_param_binding(picker, Some(&spec));
    }

    set_menu_enum(&mut runner, "instruments.0.type", "fm");
    runner.messages_with_snapshot().unwrap();
    assert_eq!(assert_pickers_name(&runner, key), name);
}

#[test]
fn only_a_picker_whose_name_changed_is_shown_again() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    bind_everywhere(&mut runner, "mixer.buses.0.slot1.reverb.mixPct");
    runner.show_bound_pickers();
    let searches = runner.menu.root.tree_searches();

    runner.show_bound_pickers();

    assert_eq!(runner.menu.root.tree_searches(), searches);
}

/// Two slots of one effect number their names, so a flip renames a picker of the other slot too.
#[test]
fn flips_leave_every_bound_picker_as_a_fresh_menu_names_it() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for (key, value) in [
        ("mixer.buses.0.slot1.type", "delay"),
        ("mixer.buses.0.slot2.type", "reverb"),
    ] {
        set_menu_enum(&mut runner, key, value);
    }
    let keys = [
        "mixer.buses.0.slot1.delay.mixPct",
        "mixer.buses.0.slot2.reverb.mixPct",
        "instruments.0.mixer.volume",
        "instruments.0.synth.filter.cutoffHz",
        "layers.0.build.brain.randomSeedCells",
        "transport.bpm",
    ];
    for (index, key) in keys.into_iter().enumerate() {
        let binding = number_binding(key, "Saved long ago", 0.0, 100.0, 1.0);
        runner.midi_cc_mappings[index].target = Some(binding.clone());
        runner.faders.sliders[index][1] = Some(binding);
    }
    runner.rebuild_menu();
    let rebuilds = runner.menu.rebuild_count;
    let mut names = Vec::new();
    for (key, value) in [
        ("mixer.buses.0.slot1.type", "reverb"),
        ("mixer.buses.0.slot1.type", "delay"),
        ("mixer.buses.0.slot2.type", "delay"),
        ("mixer.buses.0.slot2.type", "none"),
        ("instruments.0.type", "sampler"),
        ("instruments.0.type", "fm"),
    ] {
        set_menu_enum(&mut runner, key, value);
        runner.messages_with_snapshot().unwrap();
        assert_matches_fresh_build(&runner, rebuilds);
        names.push(
            runner
                .menu
                .item_for_key("midiCc.0.target")
                .unwrap()
                .label
                .clone(),
        );
    }
    names.dedup();
    assert!(names.len() > 2, "{names:?}");
}

/// Whatever modes, types and behaviors change, a target's name changes only with a part of the
/// target context its key names, so only those pickers need naming again.
#[test]
fn a_name_changes_only_with_the_part_of_the_context_its_key_names() {
    let runners = CONTEXTS.map(runner_in);
    let mut renamed = 0;
    for key in offered().keys() {
        let named = runners.each_ref().map(|runner| {
            let parts = runner.aux_target_parts();
            let own: Vec<_> = parts
                .into_iter()
                .filter(|(prefix, _)| key.starts_with(prefix))
                .collect();
            (own, runner.aux_key_label_with_target(key))
        });
        for (own, name) in &named {
            for (other, other_name) in &named {
                renamed += usize::from(name != other_name);
                assert!(
                    name == other_name || own != other,
                    "{key}: {name}, {other_name}"
                );
            }
        }
    }
    assert!(renamed > 0);
}
