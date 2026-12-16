//! Every typed slot kind, its type switched away and back through the menu: a MIDI CC that moved
//! while the slot played another type lands on the returning type's row, and an Aux turn bound to
//! that row writes again.

use super::tempo_modulation::{map_cc, set_menu_enum};
use super::*;
use crate::MidiControlChange;

/// Picks `value` on the type row `type_key`, or on the layer's behavior list when it is `None`.
fn switch(runner: &mut NativeRunner, type_key: Option<&str>, value: &str) {
    match type_key {
        Some(key) => {
            runner.rebuild_menu();
            set_menu_enum(runner, key, value);
        }
        None => select_behavior(runner, value),
    }
}

fn row(runner: &mut NativeRunner, key: &str) -> i32 {
    runner.rebuild_menu();
    runner.menu.number_for_key(key).unwrap()
}

#[test]
fn a_cc_held_while_away_lands_when_the_type_returns_and_an_aux_turn_writes_again() {
    // Each row's CC value is the end of its range away from where the row starts.
    let cases = [
        (
            Some("mixer.buses.0.slot1.type"),
            "delay",
            "reverb",
            "mixer.buses.0.slot1.delay.mixPct",
            0,
        ),
        (
            Some("mixer.master.slots.0.type"),
            "compressor",
            "eq",
            "mixer.master.slots.0.compressor.mixPct",
            0,
        ),
        (
            Some("play.fx.type"),
            "freeze",
            "stutter",
            "play.fx.freeze.mixPct",
            0,
        ),
        (
            Some("instruments.0.type"),
            "synth",
            "fm",
            "instruments.0.synth.osc1.levelPct",
            0,
        ),
        (
            None,
            "life",
            "brain",
            "layers.0.build.life.randomTickInterval",
            127,
        ),
    ];
    for (type_key, home, away, key, cc) in cases {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.test_set_midi_enabled(true);
        runner.active_layer_index = 0;
        switch(&mut runner, type_key, home);
        let start = row(&mut runner, key);
        map_cc(&mut runner, 0, key);
        runner.aux_bindings[0] = Some(NativeAuxBinding {
            turn_key: Some(key.into()),
            press_action: None,
        });

        switch(&mut runner, type_key, away);
        let change = MidiControlChange::parse(&[0xB0, 1, cc]).unwrap();
        runner.send(change.into()).unwrap();
        switch(&mut runner, type_key, home);
        let landed = row(&mut runner, key);
        assert_ne!(landed, start, "the CC held while away lands on {key}");

        let inward = if cc == 0 { 1 } else { -1 };
        device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "id": "aux1", "delta": inward }),
        );
        let turned = row(&mut runner, key);
        assert_eq!(
            (turned - landed).signum(),
            inward,
            "the Aux turn writes {key} again"
        );
    }
}
