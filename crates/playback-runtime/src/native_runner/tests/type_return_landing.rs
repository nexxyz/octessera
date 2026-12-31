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

/// The cutoff an audio command plays on instrument 1's Synth, if it is about it.
fn synth_cutoff(command: &RuntimeAudioCommand) -> Option<f32> {
    match command {
        RuntimeAudioCommand::SetVoiceParam {
            instrument_slot: 0,
            param,
            value,
            ..
        } if *param == voice_param("synth.filter.cutoffHz") => Some(*value),
        _ => None,
    }
}

/// The cutoffs instrument 1's Synth gets over `pulses` played pulses from `start`.
fn played_cutoffs(
    runner: &mut NativeRunner,
    start: std::time::Instant,
    first: u32,
    pulses: u32,
) -> Vec<f32> {
    let pulse_time = std::time::Duration::from_secs_f64(60.0 / (runner.transport.bpm * 24.0));
    let mut cutoffs = Vec::new();
    for pulse in first..first + pulses {
        runner
            .display
            .transients
            .set_test_now(start + pulse_time * pulse);
        for message in internal_pulses(runner, 1) {
            if let RunnerMessage::AudioCommands { commands } = message {
                cutoffs.extend(commands.iter().filter_map(synth_cutoff));
            }
        }
    }
    cutoffs
}

#[test]
fn an_lfo_on_another_types_row_moves_nothing_while_away_and_moves_it_again_on_return() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let key = "instruments.0.synth.filter.cutoffHz";
    runner.rebuild_menu();
    super::in_place_menu_actions::press_key(&mut runner, &format!("linkLfos.0.target.{key}"));
    set_menu_enum(&mut runner, "linkLfos.0.period", "1/4");
    runner.link_lfos[0].depth_pct = 100;
    runner.link_lfos[0].enabled = true;
    let start = std::time::Instant::now();
    runner.display.transients.set_test_now(start);
    let _ = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    let _ = device_input(&mut runner, json!({ "type": "button_s", "pressed": false }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    let home = played_cutoffs(&mut runner, start, 0, 24);
    assert!(home.windows(2).any(|pair| pair[0] != pair[1]), "{home:?}");

    switch(&mut runner, Some("instruments.0.type"), "fm");
    let stored = runner.instruments[0].synth_config.clone();
    let away = played_cutoffs(&mut runner, start, 24, 24);
    assert!(
        away.is_empty(),
        "nothing goes out while the slot plays FM: {away:?}"
    );
    assert_eq!(
        runner.instruments[0].synth_config, stored,
        "the patch stays clean"
    );

    switch(&mut runner, Some("instruments.0.type"), "synth");
    let back = played_cutoffs(&mut runner, start, 48, 24);
    assert!(back.windows(2).any(|pair| pair[0] != pair[1]), "{back:?}");
    assert_eq!(
        runner.instruments[0].synth_config, stored,
        "an LFO stores nothing"
    );
}
