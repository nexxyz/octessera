//! Every config load ends the live Play state (mutes, bypass, the XY latch, the presses that wait, the
//! Tap history): a full-config apply, which keeps the transport with what is paused and held gestures, and a
//! patch load, Empty Patch included, which stops everything and pauses nothing. Play from Stopped starts every layer afresh but
//! leaves the keys still under the fingers sounding, and the notes it ends go out before the
//! first step's own.

use super::scan_events::scan_runner;
use super::*;

fn live_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .menu
        .set_enum_value_for_key("play.xy.release", "reset-center");
    runner
        .apply_or_schedule_menu_key("play.xy.release")
        .unwrap();
    runner
}

fn play_live(runner: &mut NativeRunner) {
    runner.play_live.instrument_mutes[0] = true;
    runner.play_live.bus_mutes[1] = true;
    runner.handle_play_route_press(0, 5);
    assert_ne!(runner.play_live.fx_overrides, Default::default());
    runner.play_live.xy_latched = true;
    runner.xy.touch.display_x = 0.9;
    for clock in LayerClock::ALL {
        runner.set_clock_paused(2, clock, true);
    }
    runner.play_live.waiting_presses[2][0] = Some(crate::native_runner::launch::WaitingPress {
        action: crate::native_runner::launch::PartAction::Sync,
        pulse: 96,
    });
    runner.play_live.tempo_taps.push(Instant::now());
}

fn assert_live_play_ended(runner: &NativeRunner, load: &str) {
    let live = &runner.play_live;
    assert!(!live.instrument_mutes.contains(&true), "{load}");
    assert!(!live.bus_mutes.contains(&true), "{load}");
    assert_eq!(live.fx_overrides, Default::default(), "{load}");
    assert!(!live.xy_latched, "{load}");
    assert_eq!(runner.xy.touch.display_x, 0.5, "{load}: the latch let go");
    assert_eq!(live.waiting_presses[2], [None; 2], "{load}");
    let paused = runner.transport.layer_clocks[2].paused();
    assert_eq!(paused, load.contains("full-config"), "{load}");
    assert!(live.tempo_taps.is_empty(), "{load}");
}

#[test]
fn every_patch_load_and_empty_patch_end_all_live_play_state() {
    let mut runner = live_runner();
    play_live(&mut runner);
    let same = runner.config_payload();
    runner.apply_config_payload(same).unwrap();
    assert_live_play_ended(&runner, "unchanged full-config apply");

    play_live(&mut runner);
    let mut changed = runner.config_payload();
    changed["runtimeConfig"]["instruments"][0]["mixer"]["volume"] = json!(42);
    runner.apply_config_payload(changed).unwrap();
    assert_eq!(runner.instruments[0].volume, 42);
    assert_live_play_ended(&runner, "changed full-config apply");

    play_live(&mut runner);
    runner.clear_patch_state().unwrap();
    assert_live_play_ended(&runner, "Empty Patch");
}

fn note_events(messages: &[RunnerMessage]) -> Vec<(bool, u8)> {
    routed_events(messages, false)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => Some((true, note)),
            MusicalEvent::NoteOff { note, .. } => Some((false, note)),
            MusicalEvent::Cc { .. } => None,
        })
        .collect()
}

fn play(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "button_s", "pressed": true }))
}

/// A chord held while stopped on a Hold synth keeps sounding through Play and ends at its
/// finger-ups.
#[test]
fn play_from_stopped_keeps_the_keys_under_the_fingers() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    for y in [3, 5] {
        device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": y }));
    }
    assert_eq!(runner.held_keys.held_count(), 2);
    let played = note_events(&play(&mut runner));
    assert!(played.is_empty(), "{played:?}");
    let mut ended = Vec::new();
    for y in [3, 5] {
        let up = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": y }),
        );
        ended.extend(note_events(&up));
    }
    assert_eq!(ended.len(), 2, "{ended:?}");
    assert!(ended.iter().all(|(on, _)| !on), "{ended:?}");
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// A Hold note a single step left sounding while stopped ends at Play before the first step
/// strikes its tile again, so the new note is not cut as it starts.
#[test]
fn play_from_stopped_ends_old_notes_before_the_first_steps_notes() {
    let mut runner = scan_runner("hold", &[0, 1, 2, 3, 4, 5, 6, 7]);
    runner.transport.transport = RuntimeTransportState::Stopped;
    let both = DueSteps {
        behavior: true,
        line: true,
    };
    let (mut events, _) = runner.layer_step(0, both, 0).unwrap();
    runner.sound_keys(&mut events);
    assert_eq!(runner.held_keys.held_count(), 1);
    let played = note_events(&play(&mut runner));
    let pitch = played.first().map(|(_, note)| *note);
    assert_eq!(
        played.first(),
        pitch.map(|pitch| (false, pitch)).as_ref(),
        "{played:?}"
    );
    assert_eq!(
        played.last(),
        pitch.map(|pitch| (true, pitch)).as_ref(),
        "{played:?}"
    );
}
