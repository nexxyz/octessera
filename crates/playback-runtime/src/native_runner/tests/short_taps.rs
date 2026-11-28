//! A tap shorter than one layer step plays live, with its real length: the key goes down at the
//! press and up at the release, whatever the On and Off Delays say, and the steps after it play
//! no copies of it.

use super::scan_events::{scan_runner, set_actions};
use super::*;
use std::time::{Duration, Instant};

const DELAYS: [u8; 2] = [1, 2];

fn set_delays(runner: &mut NativeRunner, delay: u8) {
    let link = &mut runner.layers[0].link;
    link.activate_timing.delay_steps = delay;
    link.deactivate_timing.delay_steps = delay;
}

fn keys_runner(behavior: &str, delay: u8) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: behavior.into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    set_delays(&mut runner, delay);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.sync_engine_runtime_config();
    runner
}

fn step_length(runner: &NativeRunner) -> Duration {
    let pulses = f64::from(runner.step_pulses_for_layer(0));
    Duration::from_secs_f64(pulses * 60.0 / (runner.clock_bpm() * 24.0))
}

/// One layer step `at`, as the clock plays it.
fn step_at(runner: &mut NativeRunner, at: Instant) -> Vec<RunnerMessage> {
    runner.test_set_display_time(at);
    runner
        .send(HostMessage::TransportPulseStep {
            pulses: runner.step_pulses_for_layer(0),
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap()
}

fn notes(messages: &[RunnerMessage]) -> Vec<String> {
    routed_events(messages, false)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => Some(format!("+{note}")),
            MusicalEvent::NoteOff { note, .. } => Some(format!("-{note}")),
            MusicalEvent::Cc { .. } => None,
        })
        .collect()
}

/// What a finger on tile `x`, `y` from 20 ms to 50 ms into a step plays: at its press, at its
/// release, and over the steps its Delay would take and one more.
fn tap_inside_a_step(
    runner: &mut NativeRunner,
    (x, y): (usize, usize),
    delay: u8,
) -> [Vec<RunnerMessage>; 3] {
    let start = Instant::now();
    let step = step_length(runner);
    step_at(runner, start);
    runner.test_set_display_time(start + Duration::from_millis(20));
    let press = device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    runner.test_set_display_time(start + Duration::from_millis(50));
    let release = device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
    let later = (1..=u32::from(delay) + 1)
        .flat_map(|count| step_at(runner, start + step * count))
        .collect();
    [press, release, later]
}

/// The tap sounds at its press, ends at its release, and nothing follows.
fn assert_plays_its_real_length(
    runner: &NativeRunner,
    played: &[Vec<RunnerMessage>; 3],
    case: &str,
) {
    let [press, release, later] = played.each_ref().map(|messages| notes(messages));
    assert_eq!(press.len(), 1, "{case}: {press:?}");
    assert!(press[0].starts_with('+'), "{case}: {press:?}");
    assert_eq!(release, [press[0].replace('+', "-")], "{case}");
    assert!(later.is_empty(), "{case}: {later:?}");
    assert_eq!(runner.held_keys.held_count(), 0, "{case}");
}

#[test]
fn a_short_keys_tap_plays_its_real_length_at_once() {
    for delay in DELAYS {
        let mut runner = keys_runner("keys", delay);
        let played = tap_inside_a_step(&mut runner, (2, 3), delay);
        assert_plays_its_real_length(&runner, &played, &format!("delay {delay}"));
    }
}

#[test]
fn a_short_live_looper_tap_plays_its_real_length_at_once() {
    for delay in DELAYS {
        let mut runner = keys_runner("looper", delay);
        let played = tap_inside_a_step(&mut runner, (2, 3), delay);
        assert_plays_its_real_length(&runner, &played, &format!("delay {delay}"));
    }
}

/// A Note Preview press on a Hold scan, far from the line.
#[test]
fn a_short_note_preview_tap_plays_its_real_length_at_once() {
    for delay in DELAYS {
        let mut runner = scan_runner("hold", &[]);
        set_actions(&mut runner, 0, [TriggerAction::NoteOn; 3]);
        runner.layers[0].link.note_preview = true;
        set_delays(&mut runner, delay);
        runner.refresh_active_interpretation_profile();
        let played = tap_inside_a_step(&mut runner, (7, 2), delay);
        assert_plays_its_real_length(&runner, &played, &format!("delay {delay}"));
    }
}

/// A tap while paused plays at once with its real length, and nothing waits for Continue.
#[test]
fn a_tap_while_paused_plays_its_real_length_and_nothing_waits_for_continue() {
    for delay in DELAYS {
        let mut runner = keys_runner("keys", delay);
        let start = Instant::now();
        let step = step_length(&runner);
        step_at(&mut runner, start);
        let play = json!({ "type": "button_s", "pressed": true });
        device_input(&mut runner, play.clone());
        assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
        let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
        let release = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 3 }),
        );
        device_input(&mut runner, play);
        assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
        let later = (1..=u32::from(delay) + 1)
            .flat_map(|count| step_at(&mut runner, start + step * count))
            .collect();
        let played = [press, release, later];
        assert_plays_its_real_length(&runner, &played, &format!("delay {delay}"));
    }
}

/// A Hold Sampler tile tapped through an Up Arp: its run of one strikes at once and the tile's
/// release ends it.
#[test]
fn a_short_arp_tile_tap_plays_its_real_length_at_once() {
    for delay in DELAYS {
        let mut runner = super::sampler_tiles::sampler_runner("hold");
        runner.layers[0].link.arp.mode = ArpMode::Up;
        set_delays(&mut runner, delay);
        runner.sync_engine_runtime_config();
        let played = tap_inside_a_step(&mut runner, (1, 0), delay);
        let hits = played
            .iter()
            .map(|messages| {
                messages
                    .iter()
                    .flat_map(|message| match message {
                        RunnerMessage::TileHits { hits } => hits.clone(),
                        _ => Vec::new(),
                    })
                    .map(|hit| hit.velocity > 0)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        assert_eq!(hits, [vec![true], vec![false], vec![]], "delay {delay}");
        assert_eq!(runner.held_keys.held_count(), 0, "delay {delay}");
    }
}

/// With On Retrig 2, a tap shorter than a step plays no copies: its key-up drops them.
#[test]
fn a_short_tap_plays_no_retrig_copies() {
    let mut runner = keys_runner("keys", 0);
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    let played = tap_inside_a_step(&mut runner, (2, 3), 2);
    assert_plays_its_real_length(&runner, &played, "retrig 2");
}

/// With On Retrig 2, a key held across a step plays one copy there, and its key-up drops the
/// copy still to come; the Off Retrig never repeats a live key-up.
#[test]
fn a_held_key_retriggers_until_its_key_up() {
    let mut runner = keys_runner("keys", 0);
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    runner.layers[0].link.deactivate_timing.retrigger_count = 2;
    let start = Instant::now();
    let step = step_length(&runner);
    step_at(&mut runner, start);
    let press = notes(&device_input(
        &mut runner,
        json!({ "type": "grid_press", "x": 2, "y": 3 }),
    ));
    let copy = notes(&step_at(&mut runner, start + step));
    let release = notes(&device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    ));
    let later = notes(
        &(2..5)
            .flat_map(|count| step_at(&mut runner, start + step * count))
            .collect::<Vec<_>>(),
    );
    let (on, off) = (press[0].clone(), press[0].replace('+', "-"));
    assert_eq!(press, std::slice::from_ref(&on));
    assert_eq!(copy, [off.clone(), on]);
    assert_eq!(release, [off]);
    assert!(later.is_empty(), "{later:?}");
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// A live key through an Up Arp with Octaves 1 plays its note at once; let up before the next
/// step, its octave never comes.
#[test]
fn a_live_arp_run_stops_at_key_up() {
    let mut runner = keys_runner("keys", 0);
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.octave_spread = 1;
    let start = Instant::now();
    let step = step_length(&runner);
    step_at(&mut runner, start);
    let press = notes(&device_input(
        &mut runner,
        json!({ "type": "grid_press", "x": 2, "y": 3 }),
    ));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    let later = notes(&step_at(&mut runner, start + step));
    assert_eq!(press.len(), 1, "{press:?}");
    assert!(later.is_empty(), "{later:?}");
    assert!(runner.link_arp.turns[0].is_empty());
}

/// Held across a step, the same key's octave comes on the next step.
#[test]
fn a_held_live_arp_run_plays_on() {
    let mut runner = keys_runner("keys", 0);
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.octave_spread = 1;
    let start = Instant::now();
    let step = step_length(&runner);
    step_at(&mut runner, start);
    let press = notes(&device_input(
        &mut runner,
        json!({ "type": "grid_press", "x": 2, "y": 3 }),
    ));
    let octave = notes(&step_at(&mut runner, start + step));
    let pitch: u8 = press[0][1..].parse().unwrap();
    assert_eq!(octave, [format!("+{}", pitch + 12)]);
}

/// Stop lets every live key go: a finger still down through Stop and Play, let up after the
/// layer's own On struck the same key again, leaves that note sounding.
#[test]
fn stop_forgets_a_live_key_so_its_late_finger_up_ends_nothing() {
    let mut runner = keys_runner("keys", 0);
    let press = notes(&device_input(
        &mut runner,
        json!({ "type": "grid_press", "x": 2, "y": 3 }),
    ));
    runner.reset_transport_position();
    runner.messages_without_snapshot().unwrap();
    assert!(runner.live_keys.is_empty());
    runner.transport.transport = RuntimeTransportState::Playing;
    let struck = notes(&layer_event(
        &mut runner,
        0,
        (2, 3),
        platform_core::TileTriggerKind::Activate,
    ));
    assert_eq!(struck, press);
    let late = notes(&device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    ));
    assert!(late.is_empty(), "{late:?}");
    assert_eq!(runner.held_keys.held_count(), 1);
}

/// A drain of the layer, here its trigger gate closing, lets its live keys go too.
#[test]
fn a_layer_drain_forgets_its_live_keys() {
    let mut runner = keys_runner("keys", 0);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    runner.toggle_layer_trigger_gate(0);
    assert!(runner.live_keys.is_empty());
}

/// A closed trigger gate leaves fingers alone: the press still plays, and its finger-up ends it.
#[test]
fn a_live_press_plays_through_a_closed_trigger_gate() {
    let mut runner = keys_runner("keys", 0);
    runner.toggle_layer_trigger_gate(0);
    assert_eq!(
        runner.layers[0].link.trigger_probability_mode,
        TriggerProbabilityMode::Zero
    );
    let press = notes(&device_input(
        &mut runner,
        json!({ "type": "grid_press", "x": 2, "y": 3 }),
    ));
    let release = notes(&device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    ));
    assert_eq!(press.len(), 1, "{press:?}");
    assert_eq!(release, [press[0].replace('+', "-")]);
}

/// Live Inst plays a press on its own instrument, whatever the On row's Inst says.
#[test]
fn a_press_plays_its_live_inst() {
    let mut runner = keys_runner("keys", 0);
    runner.instruments[1].kind = InstrumentType::Synth;
    runner.layers[0].link.activate_slot = 2;
    runner.layers[0].link.live_slot = 1;
    runner.refresh_active_mapping_config();
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    let channels = routed_events(&press, false)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { channel, .. } => Some(channel),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(channels, [1]);
}
