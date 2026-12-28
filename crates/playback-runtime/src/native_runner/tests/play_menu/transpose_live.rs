use super::*;
use platform_core::MusicalEvent;

fn keys_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner
}

fn tapped_note(runner: &mut NativeRunner, x: usize, y: usize) -> u8 {
    let messages = device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
    routed_events(&messages, false)
        .into_iter()
        .find_map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => Some(note),
            _ => None,
        })
        .expect("a live press plays a note")
}

fn transpose_up_a_fifth(runner: &mut NativeRunner) {
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Transpose);
    device_input(runner, json!({ "type": "grid_press", "x": 5, "y": 3 }));
    device_input(runner, json!({ "type": "grid_release", "x": 5, "y": 3 }));
    runner.active_play_mode = ActivePlayMode::None;
}

/// A layer whose rows play nothing transposes its live presses on Live Inst all the same.
#[test]
fn live_inst_alone_makes_a_layer_eligible_for_play_transpose() {
    let mut runner = keys_runner();
    let link = &mut runner.layers[0].link;
    for row in [&mut link.activate, &mut link.stable, &mut link.deactivate] {
        row.action = TriggerAction::None;
    }
    runner.refresh_all_layer_links();
    let plain = tapped_note(&mut runner, 2, 3);
    transpose_up_a_fifth(&mut runner);
    assert_eq!(runner.play_transpose_offset_for_layer(0), 7);
    assert_eq!(tapped_note(&mut runner, 2, 3), plain + 7);
}

/// Every press of the page that finds a layer says what it did, a transpose already set too.
#[test]
fn a_transpose_press_says_what_it_did() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Transpose);
    let tap = |runner: &mut NativeRunner, x, y| {
        runner.display.toast = None;
        grid_tap(runner, x, y);
        let toast = runner.display.toast.as_ref();
        toast.map(|toast| toast.message.clone())
    };
    assert_eq!(tap(&mut runner, 5, 3).as_deref(), Some("Transpose +7"));
    assert_eq!(tap(&mut runner, 5, 3).as_deref(), Some("Transpose +7"));
    assert_eq!(tap(&mut runner, 0, 0).as_deref(), Some("L1 transpose off"));
    assert_eq!(tap(&mut runner, 0, 0).as_deref(), Some("L1 transpose on"));
    runner.transpose.enabled.fill(false);
    assert_eq!(tap(&mut runner, 5, 3), None, "no layer is on");
}
