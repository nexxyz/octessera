//! Delay and Retrig inside a layer's step, heard at the time each note-on sounds: a Delay is a
//! fraction of the swung step, Retrig splits the rest of the step into even hits, and nothing a
//! tile plays lands at or after the layer's next step.

use super::scan_events::{scan_runner, set_actions};
use super::*;
use crate::native_runner::held_keys::KeyEvent;
use platform_core::TileTriggerKind;

/// A Keys layer stepping every 12 pulses, at step quantize, so a press sounds at the next step.
pub(super) fn quantized_keys() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": "step" }),
            None,
        )
        .unwrap();
    runner.set_layer_step_rate_pulses(0, 12);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner
}

/// When each note-on of the next `pulses` pulses sounds, in pulses since Play, with its note.
pub(super) fn note_on_times(runner: &mut NativeRunner, pulses: u32) -> Vec<(f64, u8)> {
    let pulse_nanos = 60e9 / 24.0 / runner.clock_bpm();
    let mut times = Vec::new();
    for _ in 0..pulses {
        let messages = internal_pulses(runner, 1);
        let pulse = runner.transport.current_ppqn_pulse as f64;
        let mut offset = 0.0;
        for message in messages {
            match message {
                RunnerMessage::SequencedOffset { nanos } => offset = nanos as f64 / pulse_nanos,
                RunnerMessage::MusicalEvents { events } => {
                    times.extend(events.iter().filter_map(|event| match event {
                        MusicalEvent::NoteOn { note, .. } => Some((pulse + offset, *note)),
                        _ => None,
                    }));
                }
                _ => {}
            }
        }
    }
    times
}

fn at(times: &[(f64, u8)]) -> Vec<f64> {
    times
        .iter()
        .map(|(time, _)| (time * 1000.0).round() / 1000.0)
        .collect()
}

fn press(runner: &mut NativeRunner, x: usize) {
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": 3 }));
}

fn release(runner: &mut NativeRunner, x: usize) {
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": 3 }));
}

fn set_swing(runner: &mut NativeRunner, a: i32, b: i32) {
    for (key, value) in [("transport.swingA", a), ("transport.swingB", b)] {
        if runner.menu.set_number_value_for_key(key, value) {
            runner.apply_or_schedule_menu_key(key).unwrap();
        }
    }
    runner.transport.applied_swing = runner.swing();
}

/// A press waiting for the step at pulse 12 sounds there with no Delay, and six pulses later with
/// a Delay of 1/2.
#[test]
fn a_half_step_delay_lands_half_a_straight_step_late() {
    for (delay, expected) in [("0", 12.0), ("1/2", 18.0), ("1/3", 16.0), ("7/8", 22.5)] {
        let mut runner = quantized_keys();
        runner.layers[0].link.activate_timing.delay = link_delay(delay);
        press(&mut runner, 2);
        assert_eq!(
            at(&note_on_times(&mut runner, 30)),
            [expected],
            "Delay {delay}"
        );
    }
}

/// With 5:3 swing the step at warped pulse 12 sounds 15 pulses in and lasts until pulse 24; a
/// Delay of 1/2 lands halfway through that swung step.
#[test]
fn a_half_step_delay_lands_half_a_swung_step_late() {
    for (delay, expected) in [("0", 15.0), ("1/2", 19.5)] {
        let mut runner = quantized_keys();
        set_swing(&mut runner, 5, 3);
        runner.layers[0].link.activate_timing.delay = link_delay(delay);
        press(&mut runner, 2);
        assert_eq!(
            at(&note_on_times(&mut runner, 30)),
            [expected],
            "Delay {delay}"
        );
    }
}

/// On a scanning layer the step is the scan step: a lit column sounds half a 1/16 scan step, three
/// pulses, after it would without a Delay.
#[test]
fn a_half_step_delay_on_a_scan_lands_half_a_scan_step_late() {
    let times = ["0", "1/2"].map(|delay| {
        let mut runner = scan_runner("oneshot", &[1]);
        set_actions(
            &mut runner,
            0,
            [
                TriggerAction::NoteOn,
                TriggerAction::None,
                TriggerAction::None,
            ],
        );
        runner.layers[0].link.activate_timing.delay = link_delay(delay);
        at(&note_on_times(&mut runner, 48))
    });
    assert!(!times[0].is_empty());
    let shifted = times[0].iter().map(|time| time + 3.0).collect::<Vec<_>>();
    assert_eq!(times[1], shifted);
}

/// Retrig 3 after a Delay of 1/4 splits the rest of the 12-pulse step, nine pulses, into four
/// even hits, all before the next step at pulse 24.
#[test]
fn a_retrig_splits_the_rest_of_the_step_into_even_hits() {
    let mut runner = quantized_keys();
    runner.layers[0].link.activate_timing.delay = link_delay("1/4");
    runner.layers[0].link.activate_timing.retrigger_count = 3;
    press(&mut runner, 2);
    assert_eq!(
        at(&note_on_times(&mut runner, 30)),
        [15.0, 17.25, 19.5, 21.75]
    );
}

/// A Step Rate change halfway through a step brings the next step to pulse 20, before the hits of
/// a Delay of 7/8 and Retrig 8: none plays at or after that step, the waiting presses go.
#[test]
fn nothing_a_tile_plays_lands_after_the_next_step_when_the_step_rate_changes() {
    let mut runner = quantized_keys();
    runner.layers[0].link.activate_timing.delay = link_delay("7/8");
    runner.layers[0].link.activate_timing.retrigger_count = 8;
    press(&mut runner, 2);
    let before = note_on_times(&mut runner, 18);
    runner.set_layer_step_rate_pulses(0, 4);
    let after = note_on_times(&mut runner, 12);
    assert!(
        before.is_empty() && after.is_empty(),
        "{before:?} {after:?}"
    );
    assert!(runner.delayed_link_events[0].is_empty());
}

/// A live key pressed halfway through a step with On Retrig 2, after pulse 18 went out, splits
/// the rest of that step from its own place, six pulses, into its press and two copies; let up
/// after the first copy, the second never comes.
#[test]
fn a_live_key_retrigs_the_rest_of_its_step_until_its_key_up_or_the_next_step() {
    for (key_up, expected) in [(None, vec![18.0, 20.0, 22.0]), (Some(3), vec![18.0, 20.0])] {
        let mut runner = quantized_keys();
        runner
            .replace_layer_engine_with_config(0, NativeBehavior::Keys, Value::Null, None)
            .unwrap();
        runner.set_layer_step_rate_pulses(0, 12);
        runner.layers[0].link.activate_timing.retrigger_count = 2;
        let mut times = note_on_times(&mut runner, 18);
        let pressed = runner.transport.current_ppqn_pulse as f64;
        press(&mut runner, 2);
        times.push((pressed, 0));
        match key_up {
            Some(pulses) => {
                times.extend(note_on_times(&mut runner, pulses));
                release(&mut runner, 2);
                times.extend(note_on_times(&mut runner, 24 - pulses));
            }
            None => times.extend(note_on_times(&mut runner, 24)),
        }
        assert_eq!(at(&times), expected, "key-up after {key_up:?} pulses");
    }
}

/// A live key pressed after pulse 18 went out with On Retrig 8 splits the rest of its step from
/// its own place into nine hits 2/3 of a pulse apart; the copy at 18 2/3 falls in the pulse
/// already sent, so it is dropped rather than played late on pulse 19.
#[test]
fn a_live_key_drops_a_retrig_copy_that_falls_in_a_pulse_already_sent() {
    let mut runner = quantized_keys();
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Keys, Value::Null, None)
        .unwrap();
    runner.set_layer_step_rate_pulses(0, 12);
    runner.layers[0].link.activate_timing.retrigger_count = 8;
    let mut times = note_on_times(&mut runner, 18);
    let pressed = runner.transport.current_ppqn_pulse as f64;
    press(&mut runner, 2);
    times.push((pressed, 0));
    times.extend(note_on_times(&mut runner, 6));
    assert_eq!(
        at(&times),
        [18.0, 19.333, 20.0, 20.667, 21.333, 22.0, 22.667, 23.333]
    );
}

/// After pulse 18 of a 12-pulse step went out, a Delay of 1/8 of the rest of the step falls at
/// 18 3/4, in the pulse already sent: a tile's On routed there plays at once, its two Retrig
/// copies keeping their places at 20 1/2 and 22 1/4, and its Off plays at once too.
#[test]
fn an_event_whose_delay_falls_in_a_pulse_already_sent_plays_at_once() {
    let mut runner = quantized_keys();
    runner.layers[0].link.activate_timing.delay = link_delay("1/8");
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    runner.layers[0].link.deactivate_timing.delay = link_delay("1/8");
    internal_pulses(&mut runner, 18);
    let route = |runner: &mut NativeRunner, event: MusicalEvent, kind: TileTriggerKind| {
        runner
            .route_events_with_link_timing(
                0,
                super::super::algorithm::LinkRoutingInput {
                    events: vec![event],
                    event_intents: &[Some(TileTriggerIntent {
                        x: 0,
                        y: 0,
                        degree: 0,
                        kind,
                    })],
                    transpose_offset: 0,
                },
            )
            .unwrap()
            .keys
    };
    let on = MusicalEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
        duration_ms: None,
    };
    let off = MusicalEvent::NoteOff {
        channel: 0,
        note: 60,
    };
    let pressed = route(&mut runner, on, TileTriggerKind::Activate);
    assert!(matches!(pressed[..], [KeyEvent::Press(_)]));
    let copies = runner.delayed_link_events[0]
        .iter()
        .map(|entry| entry.due as f64 / super::super::link_step_span::POSITIONS_PER_PULSE as f64)
        .collect::<Vec<_>>();
    assert_eq!(copies, [20.5, 22.25]);
    let released = route(&mut runner, off, TileTriggerKind::Deactivate);
    assert!(matches!(released[..], [KeyEvent::Release { .. }]));
    assert!(runner.delayed_link_events[0].is_empty());
}

/// A live key on a Hold Sampler pressed between pulses 5 and 6, the layer's next step, plays at
/// once: pulse 5 is already sent, so no Retrig copy fits before the step and none lands late on
/// it to strike the sample again as it starts.
#[test]
fn a_live_key_pressed_in_a_steps_last_sent_pulse_queues_no_late_copies() {
    let mut runner = quantized_keys();
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Keys, Value::Null, None)
        .unwrap();
    runner.set_layer_step_rate_pulses(0, 6);
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.instruments[0].sample_assignments = vec![NativeSampleAssignment {
        x: 2,
        y: 3,
        sample_slot: 2,
        level: None,
        tune_semis: 0,
        tune_cents: 0,
    }];
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    internal_pulses(&mut runner, 5);
    let pressed = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    let hits = |messages: &[RunnerMessage]| {
        messages
            .iter()
            .flat_map(|message| match message {
                RunnerMessage::TileHits { hits } => hits.clone(),
                _ => Vec::new(),
            })
            .map(|hit| hit.velocity > 0)
            .collect::<Vec<_>>()
    };
    assert_eq!(hits(&pressed), [true]);
    assert!(runner.delayed_link_events[0].is_empty());
    assert_eq!(hits(&internal_pulses(&mut runner, 1)), Vec::<bool>::new());
}

/// A tile a behavior plays live from its step, here the step at 12 caught up with in a pulse
/// step that reached 18 and is still stepping its layers, splits that step from its start like
/// the step's own notes: On Retrig 2 queues its copies at 16 and 20, not from 18.
#[test]
fn a_live_tile_played_from_a_step_splits_the_step_from_its_start() {
    let mut runner = quantized_keys();
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    internal_pulses(&mut runner, 18);
    let tile = TileTriggerIntent {
        x: 2,
        y: 3,
        degree: 0,
        kind: TileTriggerKind::Activate,
    };
    let span = runner.layer_step_span(0);
    runner.transport.advancing_layers = true;
    runner.play_live_tiles(0, &[tile], span);
    let copies = runner.delayed_link_events[0]
        .iter()
        .map(|entry| entry.due as f64 / super::super::link_step_span::POSITIONS_PER_PULSE as f64)
        .collect::<Vec<_>>();
    assert_eq!(copies, [16.0, 20.0]);
}

/// A live key while the transport is stopped plays at once and queues no Retrig copy.
#[test]
fn a_live_key_plays_no_retrig_copies_while_stopped() {
    let mut runner = quantized_keys();
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Keys, Value::Null, None)
        .unwrap();
    runner.transport.transport = RuntimeTransportState::Stopped;
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    press(&mut runner, 2);
    assert!(runner.delayed_link_events[0].is_empty());
}

/// A run landing halfway into its step through an Up Arp with Octaves 1 plays each later turn
/// halfway into its step too.
#[test]
fn an_arp_run_keeps_its_landing_offset_for_every_turn() {
    let mut runner = quantized_keys();
    runner.layers[0].link.activate_timing.delay = link_delay("1/2");
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.octave_spread = 1;
    runner.layers[0].link.arp.step_interval_steps = 1;
    press(&mut runner, 2);
    let times = note_on_times(&mut runner, 46);
    assert_eq!(at(&times), [18.0, 30.0, 42.0]);
    assert_eq!(times[0].1 + 12, times[1].1);
}
