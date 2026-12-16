//! A bound picker keeps naming its target as the target's toast does when what that name reads
//! changes on a fast path: an FX slot's effect, a layer's behavior or an instrument's kind (whose
//! rows keep their names, so a stale picker shows the refresh).

use super::binding_fixtures::number_binding;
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
    let key = "layers.2.build.behaviorConfig.randomSeedCells";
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
