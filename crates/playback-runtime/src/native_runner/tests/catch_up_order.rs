//! Steps of several layers caught up in one pulse step, as a late catch-up or a batched external
//! clock read brings them, play what they play one pulse at a time, in the same order.

use super::scan_events::{scan_layer, scan_runner, set_actions};
use super::step_drains::layer_link_on_x;
use super::step_landing::{link_delay, pulse_by_pulse};
use super::*;

pub(super) const ON_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::NoteOff,
];

/// Layer 0 as `scan_runner` sets it up with `lit` and `ON_OFF`, and layer 1 a Sequencer scanning
/// `lit_one` with `actions`.
pub(super) fn two_scans(
    lit: &[usize],
    lit_one: &[usize],
    actions: [TriggerAction; 3],
) -> NativeRunner {
    let mut runner = scan_runner("hold", lit);
    set_actions(&mut runner, 0, ON_OFF);
    runner.select_active_layer(1).unwrap();
    runner
        .replace_layer_engine_with_config(1, NativeBehavior::Sequencer, Value::Null, None)
        .unwrap();
    scan_layer(&mut runner, 1);
    set_actions(&mut runner, 1, actions);
    for x in lit_one {
        grid_tap(&mut runner, *x, 2);
    }
    runner.select_active_layer(0).unwrap();
    runner
}

/// Two scans on their own instruments, each moving the other layer's Root from its X: steps of
/// both layers in one pulse step play what they play one pulse at a time, each step's Root move
/// landing before the other layer's next step and not before its step at the same pulse,
/// whichever layer moves which.
#[test]
fn steps_of_two_layers_in_one_pulse_step_play_as_one_pulse_at_a_time() {
    let played = |batched: bool| {
        let mut runner = two_scans(&[3, 5, 6, 7], &[2, 4, 5, 6], ON_OFF);
        let link = &mut runner.layers[1].link;
        (link.activate.slot, link.stable.slot, link.deactivate.slot) = (1, 1, 1);
        let roots = ["C", "D", "E", "F", "G", "A", "B", "C#"];
        layer_link_on_x(&mut runner, 0, 1, "pitch.root", &roots);
        layer_link_on_x(&mut runner, 1, 0, "pitch.root", &roots);
        let step_pulses = runner.step_pulses_for_layer(0);
        let mut played = Vec::new();
        for _ in 0..4 {
            let messages = if batched {
                internal_pulses(&mut runner, 2 * step_pulses)
            } else {
                (0..2)
                    .flat_map(|_| internal_pulses(&mut runner, step_pulses))
                    .collect()
            };
            played.extend(routed_events(&messages, false));
        }
        played.extend(routed_events(
            &internal_pulses(&mut runner, 3 * step_pulses),
            false,
        ));
        format!("{played:?}")
    };
    assert_eq!(played(true), played(false));
}

/// Layer 0 strikes a Hold note at its first 1/32 step, and layer 1, stepping at 1/16, ends it
/// with a note-off at its first step, the pulse of layer 0's second: read in one batch, the
/// note-off still comes after the strike, as one pulse at a time, so the note ends.
#[test]
fn a_later_steps_release_in_one_batch_ends_an_earlier_steps_press() {
    let played = |batched: bool| {
        let all = [0, 1, 2, 3, 4, 5, 6, 7];
        let off = [
            TriggerAction::NoteOff,
            TriggerAction::None,
            TriggerAction::None,
        ];
        let mut runner = two_scans(&all, &all, off);
        runner.layers[0].link.scan_unit = "1/32".into();
        let pulses = runner.step_pulses_for_layer(1);
        assert_eq!(pulses, 2 * runner.step_pulses_for_layer(0));
        let mut played = Vec::new();
        for _ in 0..4 {
            let messages = if batched {
                internal_pulses(&mut runner, pulses)
            } else {
                pulse_by_pulse(&mut runner, pulses)
            };
            played.extend(routed_events(&messages, false));
        }
        (format!("{played:?}"), runner.held_keys.held_count())
    };
    let one_at_a_time = played(false);
    assert!(one_at_a_time.0.contains("NoteOff"), "{}", one_at_a_time.0);
    assert_eq!(one_at_a_time.1, 0, "{}", one_at_a_time.0);
    assert_eq!(played(true), one_at_a_time);
}

/// `pulses` pulses, one at a time or in one read, on the internal clock or an external one.
fn read_pulses(runner: &mut NativeRunner, pulses: u32, batched: bool) -> Vec<RunnerMessage> {
    let reads = if batched {
        vec![pulses]
    } else {
        vec![1; pulses as usize]
    };
    let external = runner.transport.sync_source == SyncSource::External;
    reads
        .into_iter()
        .flat_map(|pulses| {
            if external {
                runner
                    .send(HostMessage::MidiRealtimeClock {
                        pulses,
                        arrival: None,
                    })
                    .unwrap()
            } else {
                internal_pulses(runner, pulses)
            }
        })
        .collect()
}

/// Layer 0, stepping at 1/4, strikes a Hold note at a step with a Link Delay of 1/2, due at the
/// third 1/16 after it, and layer 1 ends it with a note-off at the fourth, before layer 0 steps
/// again: read in one batch, on the internal clock or an external one, the delayed strike still
/// comes before the note-off, as one pulse at a time, so the note ends.
#[test]
fn a_delayed_press_due_before_another_layers_release_in_one_batch_still_ends() {
    let played = |external: bool, batched: bool| {
        let off = [
            TriggerAction::NoteOff,
            TriggerAction::None,
            TriggerAction::None,
        ];
        let mut runner = two_scans(&[0, 1, 2, 3, 4, 5, 6, 7], &[6], off);
        runner.layers[0].link.scan_unit = "1/4".into();
        runner.layers[0].link.activate.timing.delay = link_delay("1/2");
        if external {
            runner.test_set_midi_enabled(true);
            runner.midi.clock_in_enabled = true;
            runner.transport.sync_source = SyncSource::External;
        }
        let pulses = runner.step_pulses_for_layer(0);
        assert_eq!(pulses, 4 * runner.step_pulses_for_layer(1));
        let mut played = Vec::new();
        for _ in 0..3 {
            let messages = read_pulses(&mut runner, pulses, batched);
            played.push((
                routed_events(&messages, false),
                runner.held_keys.held_count(),
            ));
        }
        format!("{played:?}")
    };
    for external in [false, true] {
        let one_at_a_time = played(external, false);
        assert!(one_at_a_time.contains("NoteOff"), "{one_at_a_time}");
        assert!(one_at_a_time.ends_with("], 0)]"), "{one_at_a_time}");
        assert_eq!(
            played(external, true),
            one_at_a_time,
            "external: {external}"
        );
    }
}

/// Layer 0 strikes a Hold note at a step with a Link Delay of 1/4, and layer 1, at the same step,
/// ends it with a note-off with a Link Delay of 1/2: both land before the layers' next step, and
/// read in one batch, on the internal clock or an external one, the strike still comes before
/// the later note-off, as one pulse at a time, so the note ends.
#[test]
fn a_delayed_release_due_after_another_layers_delayed_press_in_one_batch_still_ends() {
    let played = |external: bool, batched: bool| {
        let off = [
            TriggerAction::NoteOff,
            TriggerAction::None,
            TriggerAction::None,
        ];
        let mut runner = two_scans(&[0, 1, 2, 3, 4, 5, 6, 7], &[0], off);
        runner.layers[0].link.activate.timing.delay = link_delay("1/4");
        runner.layers[1].link.activate.timing.delay = link_delay("1/2");
        if external {
            runner.test_set_midi_enabled(true);
            runner.midi.clock_in_enabled = true;
            runner.transport.sync_source = SyncSource::External;
        }
        let pulses = 2 * runner.step_pulses_for_layer(0);
        let mut played = Vec::new();
        for _ in 0..3 {
            let messages = read_pulses(&mut runner, pulses, batched);
            played.push((
                routed_events(&messages, false),
                runner.held_keys.held_count(),
            ));
        }
        format!("{played:?}")
    };
    for external in [false, true] {
        let one_at_a_time = played(external, false);
        assert!(one_at_a_time.contains("NoteOff"), "{one_at_a_time}");
        assert!(one_at_a_time.ends_with("], 0)]"), "{one_at_a_time}");
        assert_eq!(
            played(external, true),
            one_at_a_time,
            "external: {external}"
        );
    }
}

/// Layer 0's steps move layer 1's scan unit between 1/32 and 1/8 in the middle of a catch-up of
/// several step times, so layer 1's next step can fall before the step time just played: read in
/// one batch, on the internal clock or an external one, the layers play what they play one pulse
/// at a time, in its order, and only the steps the batch's pulses catch up at the moved rate after.
#[test]
fn a_step_rate_moved_in_the_middle_of_a_catch_up_keeps_the_order_of_one_pulse_at_a_time() {
    let played = |external: bool, batched: bool| {
        let mut runner = two_scans(&[0, 2, 3, 5, 6], &[0, 2, 3, 5, 6], ON_OFF);
        runner.layers[0].link.deactivate.timing.delay = link_delay("1/2");
        runner.layers[1].link.activate.timing.delay = link_delay("1/2");
        let units = ["1/32", "1/8", "1/32", "1/8", "1/32", "1/8", "1/32", "1/8"];
        layer_link_on_x(&mut runner, 0, 1, "scanUnit", &units);
        if external {
            runner.test_set_midi_enabled(true);
            runner.midi.clock_in_enabled = true;
            runner.transport.sync_source = SyncSource::External;
        }
        let pulses = 4 * runner.step_pulses_for_layer(0);
        let mut played = Vec::new();
        for _ in 0..4 {
            let messages = read_pulses(&mut runner, pulses, batched);
            played.extend(routed_events(&messages, false));
        }
        format!("{played:?}")
    };
    for external in [false, true] {
        let (batched, one_at_a_time) = (played(external, true), played(external, false));
        let played_alike = one_at_a_time.trim_end_matches(']');
        assert!(
            batched.starts_with(played_alike),
            "external: {external}
{batched}
{one_at_a_time}"
        );
    }
}

/// Layer 0, stepping at 1/32 or 1/16 on an external clock, strikes a Hold note with Retrig, whose
/// hits fall between the clock's pulses, straight or swung, while layer 1 steps at every 1/32:
/// one pulse at a time, the hits a pulse reaches together sound as one strike, with the step at
/// that pulse, and a read of the whole step plays the same.
#[test]
fn hits_one_external_pulse_reaches_together_sound_together_in_one_batch() {
    let played = |unit: &str, swing: u8, retrig: u8, batched: bool| {
        let all = [0, 1, 2, 3, 4, 5, 6, 7];
        let mut runner = two_scans(&all, &all, ON_OFF);
        runner.layers[0].link.scan_unit = unit.into();
        runner.layers[1].link.scan_unit = "1/32".into();
        runner.layers[0].link.activate.timing.retrigger_count = retrig;
        runner.transport.swing_a = swing;
        runner.test_set_midi_enabled(true);
        runner.midi.clock_in_enabled = true;
        runner.transport.sync_source = SyncSource::External;
        let pulses = runner.step_pulses_for_layer(0);
        read_pulses(&mut runner, pulses - 1, false);
        let mut played = Vec::new();
        for _ in 0..8 {
            let messages = read_pulses(&mut runner, pulses, batched);
            played.push(routed_events(&messages, false));
        }
        format!("{played:?}")
    };
    let mut failed = Vec::new();
    for unit in ["1/32", "1/16"] {
        for swing in 1..=7 {
            for retrig in 2..=8 {
                if played(unit, swing, retrig, true) != played(unit, swing, retrig, false) {
                    failed.push((unit, swing, retrig));
                }
            }
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

/// Two layers, swung `a:b`, stepping at `units` with Retrig `retrig` on every tile on one Hold
/// key, played a pulse at a time for two beats: the pulses where the key strikes more than once
/// at one time, as `(pulse, what sounds at that time)`.
fn double_strikes(swing: (u8, u8), units: [&str; 2], retrig: u8) -> Vec<(u32, Vec<String>)> {
    let all = [0, 1, 2, 3, 4, 5, 6, 7];
    let on = [
        TriggerAction::NoteOn,
        TriggerAction::NoteOn,
        TriggerAction::NoteOff,
    ];
    let mut runner = two_scans(&all, &all, on);
    set_actions(&mut runner, 0, on);
    for (layer, unit) in units.into_iter().enumerate() {
        let link = &mut runner.layers[layer].link;
        link.scan_unit = unit.into();
        link.activate.timing.retrigger_count = retrig;
        link.stable.timing.retrigger_count = retrig;
    }
    (runner.transport.swing_a, runner.transport.swing_b) = swing;
    let mut doubled = Vec::new();
    for pulse in 1..=48 {
        let mut at_once = vec![Vec::new()];
        for message in internal_pulses(&mut runner, 1) {
            match message {
                RunnerMessage::SequencedOffset { .. } => at_once.push(Vec::new()),
                RunnerMessage::MusicalEvents { events } => {
                    at_once
                        .last_mut()
                        .unwrap()
                        .extend(events.iter().map(|event| match event {
                            MusicalEvent::NoteOn { note, .. } => format!("+{note}"),
                            _ => format!("{event:?}"),
                        }))
                }
                _ => {}
            }
        }
        doubled.extend(
            at_once
                .into_iter()
                .filter(|words| words.iter().filter(|word| word.starts_with('+')).count() > 1)
                .map(|words| (pulse, words)),
        );
    }
    doubled
}

/// Swung 4:2, a layer at 1/32 and one at 1/16T with Retrig 7 strike one Hold key: where hits of
/// both fall at one place in a pulse that holds one step time, the layer not due there lands
/// them with the same order as the one due, so the key strikes once.
#[test]
fn swung_hits_of_two_layers_at_one_place_strike_a_hold_key_once() {
    let doubled = double_strikes((4, 2), ["1/32", "1/16T"], 7);
    assert!(doubled.is_empty(), "{doubled:?}");
}

/// The same with swing 5:3, a layer at 1/16 and one at 1/8, both with Retrig 8.
#[test]
fn swung_retrig_hits_of_a_sixteenth_and_an_eighth_layer_strike_a_hold_key_once() {
    let doubled = double_strikes((5, 3), ["1/16", "1/8"], 8);
    assert!(doubled.is_empty(), "{doubled:?}");
}

/// Layer 0 strikes a Hold key at every 1/16 step with Retrig on an external clock swung `a:1`,
/// while layer 1, lighting nothing, steps at its own rate: a pulse that holds a step time of
/// layer 1 after layer 0's strikes the key as often as one that does not.
#[test]
fn another_layers_step_time_in_a_swung_external_pulse_adds_no_retrig_strike() {
    let played = |swing: u8, retrig: u8, unit: &str| {
        let all = [0, 1, 2, 3, 4, 5, 6, 7];
        let on = [
            TriggerAction::NoteOn,
            TriggerAction::NoteOn,
            TriggerAction::NoteOff,
        ];
        let mut runner = two_scans(&all, &[], on);
        set_actions(&mut runner, 0, on);
        let link = &mut runner.layers[0].link;
        link.activate.timing.retrigger_count = retrig;
        link.stable.timing.retrigger_count = retrig;
        runner.layers[1].link.scan_unit = unit.into();
        (runner.transport.swing_a, runner.transport.swing_b) = (swing, 1);
        runner.test_set_midi_enabled(true);
        runner.midi.clock_in_enabled = true;
        runner.transport.sync_source = SyncSource::External;
        (0..96)
            .map(|_| routed_events(&read_pulses(&mut runner, 1, false), false))
            .collect::<Vec<_>>()
    };
    let mut failed = Vec::new();
    for swing in 2..=7 {
        for retrig in [2, 5, 8] {
            let alone = played(swing, retrig, "1/16");
            for unit in ["1/32", "1/32T", "1/16T"] {
                let with = played(swing, retrig, unit);
                if let Some(pulse) = (0..alone.len()).find(|pulse| with[*pulse] != alone[*pulse]) {
                    failed.push((
                        swing,
                        retrig,
                        unit,
                        pulse,
                        with[pulse].clone(),
                        alone[pulse].clone(),
                    ));
                }
            }
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}

/// On an external clock layer 0 scans at 1/8T with Retrig 2 on one Hold key, its hits at 24,
/// 26.67 and 29.33; a Scan Unit edit to 1/16 just before pulse 30 moves its next step there,
/// ahead of the hit at 29.33 that pulse 29 could not reach yet: the key strikes once at pulse
/// 30, with the step, instead of once for the hit and once more for the step.
#[test]
fn a_step_moved_onto_an_external_pulse_strikes_its_key_once() {
    let all = [0, 1, 2, 3, 4, 5, 6, 7];
    let on = [
        TriggerAction::NoteOn,
        TriggerAction::NoteOn,
        TriggerAction::NoteOff,
    ];
    let mut runner = two_scans(&all, &[], on);
    set_actions(&mut runner, 0, on);
    let link = &mut runner.layers[0].link;
    link.scan_unit = "1/8T".into();
    link.activate.timing.retrigger_count = 2;
    link.stable.timing.retrigger_count = 2;
    runner.test_set_midi_enabled(true);
    runner.midi.clock_in_enabled = true;
    runner.transport.sync_source = SyncSource::External;
    read_pulses(&mut runner, 29, false);
    runner.layers[0].link.scan_unit = "1/16".into();
    let played = routed_events(&read_pulses(&mut runner, 1, false), false);
    let strikes = played
        .iter()
        .filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
        .count();
    assert_eq!(strikes, 1, "{played:?}");
}
