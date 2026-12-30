//! What layers play at one step time goes out in phases: what landed before it, the drains of
//! the layers due there, then every layer's step with what lands at its step time, one tick.

use super::catch_up_order::{two_scans, ON_OFF};
use super::step_drains::layer_link_on_x;
use super::step_landing::pulse_by_pulse;
use super::*;
use crate::native_runner::algorithm::LandingRounds;
use crate::native_runner::held_keys::{KeyEvent, KeyRelease};
use crate::native_runner::link_events::{LinkEvent, LinkRelease};
use crate::native_runner::link_step_span::POSITIONS_PER_PULSE;

/// What `reads` reads of `pulses` pulses each play, one at a time or each in one batch, with the
/// keys still held after each.
fn played_in_reads(runner: &mut NativeRunner, pulses: u32, reads: usize, batched: bool) -> String {
    let mut played = Vec::new();
    for _ in 0..reads {
        let messages = if batched {
            internal_pulses(runner, pulses)
        } else {
            pulse_by_pulse(runner, pulses)
        };
        played.push((
            routed_events(&messages, false),
            runner.held_keys.held_count(),
        ));
    }
    format!("{played:?}")
}

/// Layer 0, stepping at 1/8T on alternate lit columns, strikes and ends a Hold note on its steps,
/// and layer 1, stepping at 1/8, strikes the same key with a Link Delay of 2/3, which lands on
/// layer 0's step times: read in one batch, a strike landing with layer 0's strike is one strike,
/// and one landing with layer 0's note-off still sounds, as one pulse at a time.
#[test]
fn a_delayed_hit_landing_on_another_layers_step_time_plays_with_that_step() {
    let played = |batched: bool| {
        let mut runner = two_scans(&[0, 2, 4, 6], &[1, 3, 5, 7], ON_OFF);
        runner.layers[0].link.scan_unit = "1/8T".into();
        runner.layers[1].link.scan_unit = "1/8".into();
        runner.layers[1].link.stamp_every_tile("2/3", 0);
        played_in_reads(&mut runner, 24, 4, batched)
    };
    let one_at_a_time = played(false);
    assert_eq!(played(true), one_at_a_time);
}

/// Layer 0's X binding moves its own Root, so it drains before its steps, and layer 1 strikes the
/// same key on the same Hold instrument at alternate steps: the draining layer's step plays in
/// one tick with layer 1's, so the shared key is struck once a step.
#[test]
fn a_draining_layers_step_plays_in_one_tick_with_the_other_layers_steps() {
    let mut runner = two_scans(&[0, 1, 2, 3, 4, 5, 6, 7], &[0, 2, 4, 6], ON_OFF);
    let roots = ["C", "D", "C", "D", "C", "D", "C", "D"];
    layer_link_on_x(&mut runner, 0, 0, "pitch.root", &roots);
    let pulses = runner.step_pulses_for_layer(0);
    let played: Vec<_> = (0..16)
        .map(|_| routed_events(&internal_pulses(&mut runner, pulses), false))
        .collect();
    let drains = runner
        .test_layer_drains
        .iter()
        .filter(|(layer, _)| *layer == 0);
    assert!(drains.count() > 8, "{:?}", runner.test_layer_drains);
    for step in &played {
        let strikes = step
            .iter()
            .filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
            .count();
        assert!(strikes <= 1, "{played:?}");
    }
}

/// The same with the layers swapped: layer 1, a Sequencer, drains before its steps with its own
/// Root moving, and layer 0 strikes the same key at alternate steps, so the draining layer is the
/// later one in layer order and still plays its step in one tick with layer 0's.
#[test]
fn a_draining_later_layers_step_plays_in_one_tick_with_an_earlier_layers_step() {
    let mut runner = two_scans(&[0, 2, 4, 6], &[0, 1, 2, 3, 4, 5, 6, 7], ON_OFF);
    let roots = ["C", "D", "C", "D", "C", "D", "C", "D"];
    layer_link_on_x(&mut runner, 1, 1, "pitch.root", &roots);
    let pulses = runner.step_pulses_for_layer(0);
    let played: Vec<_> = (0..16)
        .map(|_| routed_events(&internal_pulses(&mut runner, pulses), false))
        .collect();
    let drains = runner
        .test_layer_drains
        .iter()
        .filter(|(layer, _)| *layer == 1);
    assert!(drains.count() > 8, "{:?}", runner.test_layer_drains);
    let strikes = |step: &Vec<MusicalEvent>| {
        step.iter()
            .filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
            .count()
    };
    assert!(played.iter().any(|step| strikes(step) == 1), "{played:?}");
    assert!(played.iter().all(|step| strikes(step) <= 1), "{played:?}");
}

/// Layer 0 strikes a Hold note at a step with Retrig 3, and layer 1 ends that key at the same
/// step with a note-off Delay of 3/8, between two of the strikes: read in batches of one step or
/// two, each strike lands at its own place, so the note-off ends the strike before it and the
/// later strikes sound, as one pulse at a time.
#[test]
fn a_catch_up_lands_each_queued_place_in_its_own_tick() {
    for steps in [1, 2] {
        let played = |batched: bool| {
            let off = [
                TriggerAction::NoteOff,
                TriggerAction::None,
                TriggerAction::None,
            ];
            let mut runner = two_scans(&[0, 2, 4, 6], &[0, 1, 2, 3, 4, 5, 6, 7], off);
            runner.layers[0].link.stamp_every_tile("0", 3);
            runner.layers[1].link.stamp_every_tile("3/8", 0);
            let pulses = steps * runner.step_pulses_for_layer(0);
            played_in_reads(&mut runner, pulses, 8 / steps as usize, batched)
        };
        let one_at_a_time = played(false);
        assert!(one_at_a_time.ends_with(", 0)]"), "{one_at_a_time}");
        assert_eq!(played(true), one_at_a_time, "steps: {steps}");
    }
}

/// A drain a step's modulation left for a layer lands with the first hit its queue lands, at that
/// hit's own time: at offset 0 it would go before a step earlier in the same pulse, at a later
/// offset under swing, whose notes it must end.
#[test]
fn a_drain_a_step_left_lands_at_the_time_of_the_hit_it_lands_with() {
    let mut runner = two_scans(&[0], &[0], ON_OFF);
    let place = 3 * POSITIONS_PER_PULSE + POSITIONS_PER_PULSE / 2;
    let released = [LinkEvent::Release(LinkRelease {
        key: KeyRelease {
            slot: 0,
            note: 64,
            pad: super::arp_fixtures::note_pad(64),
            live: false,
        },
        live_tile: None,
    })];
    runner.queue_link_events(0, std::iter::once(place), &released, None);
    runner.layers[0].pending_drain = Some(1);
    let mut ticks = Vec::new();
    let limit = crate::native_runner::link_delay_queue::LandingLimit::Step(place + 1);
    runner.land_link_events(0, limit, LandingRounds::With(0), &mut ticks);
    assert_eq!(ticks.len(), 1, "{ticks:?}");
    assert!(ticks[0].offset > 0, "{ticks:?}");
    assert!(ticks[0]
        .events
        .keys
        .iter()
        .any(|key| matches!(key, KeyEvent::ReleaseAll { .. })));
}

/// A Hold scan lit at column 6 with Retrig 3, whose X turns Lanes mono there: the step's Link
/// change drains the layer at the first Retrig hit after it, which drops the later hits, so a
/// read from the step's pulse to the next step plays what the step's pulses play one at a time.
#[test]
fn a_drain_a_steps_modulation_leaves_lands_before_later_hits_in_the_same_read() {
    let played = |batched: bool| {
        let mut runner = two_scans(&[6], &[], ON_OFF);
        runner.layers[0].link.stamp_every_tile("0", 3);
        layer_link_on_x(&mut runner, 0, 0, "scanLanes", &["poly", "mono"]);
        let pulses = runner.step_pulses_for_layer(0);
        pulse_by_pulse(&mut runner, pulses - 1);
        played_in_reads(&mut runner, pulses, 8, batched)
    };
    let one_at_a_time = played(false);
    assert_eq!(
        one_at_a_time.matches("NoteOn").count(),
        1,
        "{one_at_a_time}"
    );
    assert_eq!(played(true), one_at_a_time);
}

/// A swing change waits for the next beat: an Arp turn before that beat, read in one batch with
/// pulses after it, keeps the length the old swing gives it, as one pulse at a time.
#[test]
fn an_arp_turn_before_the_beat_a_swing_change_waits_for_keeps_the_old_swing_in_one_batch() {
    for swing in [1, 7] {
        let played = |batched: bool| {
            let mut runner = two_scans(&[0, 1, 2, 3, 4, 5, 6, 7], &[], ON_OFF);
            runner.layers[0].link.scan_unit = "1/16".into();
            runner.layers[0].link.arp.mode = crate::native_runner::ArpMode::Up;
            super::arp_fixtures::arp_turn_per_step(&mut runner, 0);
            runner.transport.swing_a = 5;
            pulse_by_pulse(&mut runner, 27);
            runner.transport.swing_a = swing;
            played_in_reads(&mut runner, 12, 4, batched)
        };
        let one_at_a_time = played(false);
        assert!(
            one_at_a_time.contains("duration_ms: Some"),
            "{one_at_a_time}"
        );
        assert_eq!(played(true), one_at_a_time, "swing: {swing}");
    }
}

/// A finger held through Pause stays in its Arp pool, whose clock starts again at the first
/// read after Play: read in one batch of ten pulses, the turns falling inside the batch sound, as
/// one pulse at a time, instead of the pool's next turn being placed after the batch's last pulse.
#[test]
fn an_arp_pool_restarting_in_a_read_of_several_pulses_plays_its_turns_inside_it() {
    let played = |batched: bool| {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.layers[0].link.arp.mode = crate::native_runner::ArpMode::Up;
        let speed = crate::native_runner::ArpSpeed::from_wire_name("1/16").unwrap();
        runner.layers[0].link.arp.speed = speed;
        let play = |runner: &mut NativeRunner| {
            device_input(runner, json!({ "type": "button_s", "pressed": true }));
        };
        play(&mut runner);
        pulse_by_pulse(&mut runner, 3);
        device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
        play(&mut runner);
        assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
        play(&mut runner);
        played_in_reads(&mut runner, 10, 2, batched)
    };
    let one_at_a_time = played(false);
    assert!(
        one_at_a_time.matches("NoteOn").count() >= 3,
        "{one_at_a_time}"
    );
    assert_eq!(played(true), one_at_a_time);
}

/// Through the runtime, a late advance whose pulses reach the runner as one catch-up sounds each
/// note at the instant an advance a millisecond at a time sounds it, within the nanoseconds the
/// runner rounds a pulse's place by. The host's clock stays at Play, so no stamp is already past.
#[test]
fn a_catch_up_through_the_runtime_sounds_each_note_when_pulses_one_at_a_time_do() {
    use crate::tests::support::FakeHost;
    use crate::{HostMessage, PlaybackRuntime, RuntimeConfig};
    use std::time::{Duration, Instant};
    let origin = Instant::now();
    let heard = |chunks: &[Duration]| {
        let mut runner = two_scans(&[0, 2, 4, 6], &[], ON_OFF);
        runner.transport.transport = RuntimeTransportState::Stopped;
        runner.layers[0].link.scan_unit = "1/16".into();
        let mut runtime = PlaybackRuntime::new(RuntimeConfig {
            bpm: runner.transport.bpm,
            ..RuntimeConfig::default()
        });
        let mut host = FakeHost {
            clock: Some(origin),
            ..FakeHost::default()
        };
        let play = HostMessage::DeviceInput {
            input: json!({ "type": "button_s", "pressed": true }),
            request_snapshot: None,
        };
        runtime
            .dispatch_host_message(play, &mut runner, &mut host)
            .unwrap();
        for chunk in chunks {
            runtime
                .advance_duration(*chunk, &mut runner, &mut host)
                .unwrap();
        }
        let at = (host.musical_event_at.iter()).map(|at| (at.unwrap() - origin).as_nanos());
        host.musical_events
            .iter()
            .cloned()
            .zip(at)
            .collect::<Vec<_>>()
    };
    let late = heard(&[Duration::from_millis(270)]);
    let first_step = late.first().map(|(_, at)| *at);
    assert!(
        late.iter().any(|(_, at)| Some(*at) > first_step),
        "{late:?}"
    );
    let one_at_a_time = heard(&[Duration::from_millis(1); 270]);
    let alike = late.len() == one_at_a_time.len()
        && late
            .iter()
            .zip(&one_at_a_time)
            .all(|((event, at), (other, other_at))| event == other && at.abs_diff(*other_at) <= 2);
    assert!(alike, "{late:?} vs {one_at_a_time:?}");
}

/// Swung 7:1, a 1/32 and a 1/32T Hold scan strike every tile with a Delay and Retrig, layer 0's
/// X moving its own Scan Unit and layer 1's, an Arp, its own Arp Speed: after every pulse,
/// including those holding several step times, nothing waits that falls before the next pulse,
/// so the step modulation such a pulse applies after its landing brings nothing to land.
#[test]
fn step_modulation_after_several_step_times_leaves_nothing_due_before_the_next_pulse() {
    let all = [0, 1, 2, 3, 4, 5, 6, 7];
    let mut runner = two_scans(&all, &all, ON_OFF);
    for (layer, unit) in [(0, "1/32"), (1, "1/32T")] {
        let link = &mut runner.layers[layer].link;
        link.scan_unit = unit.into();
        link.stamp_every_tile("1/2", 3);
    }
    runner.layers[1].link.arp.mode = crate::native_runner::ArpMode::Up;
    let units = [
        "1/32", "1/16", "1/32T", "1/16T", "1/32", "1/8", "1/32T", "1/16",
    ];
    layer_link_on_x(&mut runner, 0, 0, "scanUnit", &units);
    let speeds = [
        "1/32", "1/64", "1/16T", "1/32T", "1/32", "1/64", "1/8T", "1/32T",
    ];
    layer_link_on_x(&mut runner, 1, 1, "arp.speed", &speeds);
    (runner.transport.swing_a, runner.transport.swing_b) = (7, 1);
    let mut several = 0;
    for _ in 0..96 {
        let steps_before = runner.transport.layer_clocks[0].line.ticks;
        internal_pulses(&mut runner, 1);
        several += usize::from(runner.transport.layer_clocks[0].line.ticks - steps_before > 1);
        let pulse = runner.transport.current_ppqn_pulse;
        let mut ticks = Vec::new();
        for layer in 0..2 {
            let limit = runner.pulse_landing_limit(layer, pulse);
            runner.land_link_events(layer, limit, LandingRounds::With(0), &mut ticks);
        }
        assert!(ticks.is_empty(), "pulse {pulse}: {ticks:?}");
    }
    assert!(several > 0);
}

/// Whether layer `layer` has a queued hit or an Arp turn that falls before the next pulse.
fn due_before_next_pulse(runner: &NativeRunner, layer: usize) -> bool {
    let next = runner.transport.current_ppqn_pulse + 1;
    let swing = runner.transport.applied_swing;
    let queued = runner.delayed_link_events[layer]
        .iter()
        .map(|entry| entry.due);
    runner
        .waiting_arp_turns(layer)
        .chain(queued)
        .any(|due| swing.position_before(due, POSITIONS_PER_PULSE, next))
}

/// Swung 7:1, layer 0, a 1/32 scan on alternate rows, sets layer 1's Arp mode from its X by
/// column, and layer 1, a 1/4 scan with a 1/64 Arp Up, holds its keys in its pool. A pulse whose
/// step modulation turns the Arp off and on again leaves layer 1's drain waiting with turns due
/// before the next pulse, which lands the drain first. Returns how many layer-0 steps each such
/// pulse held.
fn arp_flips_left_for_the_next_pulse(modes: &[&str]) -> Vec<u64> {
    let all = [0, 1, 2, 3, 4, 5, 6, 7];
    let mut runner = two_scans(&[], &all, ON_OFF);
    for x in all {
        grid_tap(&mut runner, x, 2 + x % 2);
    }
    runner.layers[0].link.scan_unit = "1/32".into();
    let link = &mut runner.layers[1].link;
    link.scan_unit = "1/4".into();
    link.arp.mode = crate::native_runner::ArpMode::Up;
    link.arp.speed = crate::native_runner::ArpSpeed::from_wire_name("1/64").unwrap();
    layer_link_on_x(&mut runner, 0, 1, "arp.mode", modes);
    (runner.transport.swing_a, runner.transport.swing_b) = (7, 1);
    let mut left = Vec::new();
    for _ in 0..96 {
        let steps_before = runner.transport.layer_clocks[0].line.ticks;
        internal_pulses(&mut runner, 1);
        if runner.layers[1].pending_drain.is_some() && due_before_next_pulse(&runner, 1) {
            left.push(runner.transport.layer_clocks[0].line.ticks - steps_before);
            internal_pulses(&mut runner, 1);
            assert_eq!(runner.layers[1].pending_drain, None, "{left:?}");
            assert!(super::arp_fixtures::arp_pool_keys(&runner, 1).is_empty());
        }
    }
    left
}

/// Layer 0's step modulation turning layer 1's Arp off and on again leaves layer 1's drain for
/// the next pulse to land first, whether the pulse holds one layer-0 step or two.
#[test]
fn an_arp_turned_off_and_on_by_step_modulation_drains_at_the_next_pulse() {
    let one_step = arp_flips_left_for_the_next_pulse(&["up", "none"].repeat(4));
    assert!(one_step.contains(&1), "{one_step:?}");
    let modes = ["up", "up", "up", "none", "up", "up", "up", "up"];
    let several = arp_flips_left_for_the_next_pulse(&modes);
    assert!(several.contains(&2), "{several:?}");
}
