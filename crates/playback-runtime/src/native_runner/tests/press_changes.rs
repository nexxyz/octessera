//! What a press changes on a direct layer beyond what its finger plays live reaches the layer's
//! events at its next step: a press that darkens a sounding tile ends that tile's note through
//! the Off row, whatever Live Inst plays.

use super::*;

/// A direct Sequencer on a Hold Synth whose lit tile at 3, 2 sounds through its On row, and
/// Note Preview then on with Live Inst at `live`.
fn sounding_direct_sequencer(live: usize) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.instruments[1].kind = InstrumentType::Synth;
    runner.instruments[1].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
    let link = &mut runner.layers[0].link;
    link.scan_mode = ScanMode::None;
    link.note_preview = false;
    runner.refresh_active_interpretation_profile();
    runner.transport.transport = RuntimeTransportState::Playing;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    let pulses = runner.step_pulses_for_layer(0);
    let lit = words(&internal_pulses(&mut runner, pulses), false);
    assert_eq!(lit.len(), 1, "{lit:?}");
    assert_eq!(runner.held_keys.held(0).len(), 1);
    runner.layers[0].link.note_preview = true;
    runner.layers[0].link.live_slot = live;
    runner.refresh_active_interpretation_profile();
    runner
}

#[test]
fn a_press_that_darkens_a_sounding_tile_ends_its_note_at_the_next_step() {
    for live in [usize::MAX, 1] {
        let mut runner = sounding_direct_sequencer(live);
        device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
        device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 3, "y": 2 }),
        );
        let pulses = runner.step_pulses_for_layer(0);
        let step = words(&internal_pulses(&mut runner, pulses), false);
        assert!(
            step.iter().any(|word| word.starts_with('-')),
            "Live Inst {live}: {step:?}"
        );
        assert_eq!(runner.held_keys.held_count(), 0, "Live Inst {live}");
    }
}

/// A press made with Note Preview off still plays at the next step when Note Preview turns on
/// before its finger-up.
#[test]
fn a_waiting_press_survives_a_finger_up_with_note_preview_turned_on() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[0].link.scan_mode = ScanMode::None;
    runner.layers[0].link.note_preview = false;
    runner.refresh_active_interpretation_profile();
    runner.transport.transport = RuntimeTransportState::Playing;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    let pulses = runner.step_pulses_for_layer(0);
    let step = words(&internal_pulses(&mut runner, pulses), false);
    assert!(step.iter().any(|word| word.starts_with('+')), "{step:?}");
}
