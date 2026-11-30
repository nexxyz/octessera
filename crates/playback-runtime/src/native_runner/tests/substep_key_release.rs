//! A tile plays like a key: while it is down its Retrig copies and Arp turns play, and its Off,
//! when it lands, drops what of them still waits in the step. Under an external clock every hit
//! snaps to the first clock pulse at or after its exact time.

use super::substep_delay::{note_on_times, quantized_keys};
use super::*;
use crate::native_runner::held_keys::KeyEvent;
use platform_core::TileTriggerKind;

mod stamps;

fn tile_off(runner: &mut NativeRunner) {
    layer_event(runner, 0, (2, 3), TileTriggerKind::Deactivate);
}

fn press(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
}

/// A Keys layer at step quantize paced by an external clock whose tempo is not the patch's.
fn externally_clocked_keys() -> NativeRunner {
    let mut runner = quantized_keys();
    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::External;
    runner.midi.clock_in_enabled = true;
    runner.transport.bpm = 40.0;
    runner
}

/// The clock pulse each note-on of the next `pulses` clock pulses plays on, failing on any offset
/// after a pulse.
fn clock_pulse_times(runner: &mut NativeRunner, pulses: u32) -> Vec<u64> {
    let mut times = Vec::new();
    for _ in 0..pulses {
        let messages = runner
            .send(HostMessage::MidiRealtimeClock { pulses: 1 })
            .unwrap();
        let pulse = runner.transport.current_ppqn_pulse;
        for message in messages {
            match message {
                RunnerMessage::SequencedOffset { nanos } => {
                    assert_eq!(nanos, 0, "a hit after pulse {pulse} does not snap to it");
                }
                RunnerMessage::MusicalEvents { events } => times.extend(
                    events
                        .iter()
                        .filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
                        .map(|_| pulse),
                ),
                _ => {}
            }
        }
    }
    times
}

/// Retrig 3 hits at 12, 15, 18 and 21; the tile's Off at pulse 16 drops the two still waiting.
#[test]
fn a_tiles_off_drops_its_retrig_copies_still_waiting() {
    let mut runner = quantized_keys();
    runner.layers[0].link.activate_timing.retrigger_count = 3;
    press(&mut runner);
    let mut times = note_on_times(&mut runner, 16);
    tile_off(&mut runner);
    times.extend(note_on_times(&mut runner, 14));
    let pulses = times.iter().map(|(time, _)| *time).collect::<Vec<_>>();
    assert_eq!(pulses, [12.0, 15.0]);
}

/// An Off routed to Inst 2, played at 16 or landing at 17.5 after an Off Delay of 1/8, leaves
/// the tile's On on Inst 1 alone: its Retrig copies at 15, 18 and 21 all play.
#[test]
fn an_off_on_another_instrument_keeps_the_ons_retrig_copies() {
    for off_delay in ["0", "1/8"] {
        let mut runner = quantized_keys();
        runner.layers[0].link.activate_timing.retrigger_count = 3;
        runner.layers[0].link.deactivate_slot = 1;
        runner.layers[0].link.deactivate_timing.delay = link_delay(off_delay);
        press(&mut runner);
        let mut times = note_on_times(&mut runner, 16);
        tile_off(&mut runner);
        times.extend(note_on_times(&mut runner, 14));
        let pulses = times.iter().map(|(time, _)| *time).collect::<Vec<_>>();
        assert_eq!(pulses, [12.0, 15.0, 18.0, 21.0], "Off Delay {off_delay}");
    }
}

/// Three hits of one tile wait for pulse 18 in routing order: its Off to Inst 1, a press on
/// Inst 1 routed after that Off, and an Off to Inst 2. Landing together, the Inst 1 press still
/// sounds: only an Off on its own instrument routed after it drops it.
#[test]
fn a_later_off_on_another_instrument_keeps_a_press_routed_after_its_own_off() {
    use crate::native_runner::held_keys::{KeyPress, Sound};
    use crate::native_runner::link_step_span::POSITIONS_PER_PULSE;
    let mut runner = quantized_keys();
    note_on_times(&mut runner, 12);
    let span = runner.layer_step_span(0).unwrap();
    let off = |slot| KeyEvent::Release {
        slot,
        pitch: 60,
        pad: None,
        tile: Some(26),
    };
    let press = KeyEvent::Press(KeyPress {
        slot: 0,
        pitch: 60,
        sound: Sound::Audio {
            channel: 0,
            note: 60,
            velocity: 100,
        },
        length_ms: None,
        holds: true,
        cuts: true,
        lane_source: None,
        origin: Some(26),
        layer: None,
    });
    for (routing, event) in [(1, off(0)), (2, press), (3, off(1))] {
        runner.delayed_link_events[0].push(crate::native_runner::DelayedRoutedEvents {
            due: 18 * POSITIONS_PER_PULSE,
            span,
            routing,
            events: RoutedMusicalEvents {
                keys: vec![event],
                ..RoutedMusicalEvents::default()
            },
            live_finger: None,
        });
    }
    let times = note_on_times(&mut runner, 8);
    assert_eq!(times, [(18.0, 60)]);
}

/// Under an external clock Retrig 7 hits every 1.5 pulses from 12; an Off at pulse 16 with an Off
/// Delay of 1/6 waits until 17 1/3 and plays on pulse 18, where the copy due at 18 snaps too: that
/// copy, landing with the Off at a later place, goes with the rest.
#[test]
fn an_off_drops_a_copy_that_lands_with_it_at_a_later_place() {
    let mut runner = externally_clocked_keys();
    runner.layers[0].link.activate_timing.retrigger_count = 7;
    runner.layers[0].link.deactivate_timing.delay = link_delay("1/6");
    press(&mut runner);
    let mut times = clock_pulse_times(&mut runner, 16);
    tile_off(&mut runner);
    times.extend(clock_pulse_times(&mut runner, 14));
    assert_eq!(times, [12, 14, 15, 17]);
}

/// An Arp run goes round while its tile is down and stops when the tile's Off lands.
#[test]
fn an_arp_run_stops_when_its_tiles_off_lands() {
    let mut runner = quantized_keys();
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.octave_spread = 1;
    runner.layers[0].link.arp.step_interval_steps = 1;
    runner.layers[0].link.deactivate_timing.delay = link_delay("1/2");
    press(&mut runner);
    let mut times = note_on_times(&mut runner, 26);
    tile_off(&mut runner);
    times.extend(note_on_times(&mut runner, 30));
    let pulses = times.iter().map(|(time, _)| *time).collect::<Vec<_>>();
    assert_eq!(pulses, [12.0, 24.0]);
    assert!(runner.link_arp.runs[0].is_empty());
}

/// On a 1/16 layer under an external clock a Delay of 7/8 falls at 11.25, in the last clock pulse
/// before the step at 12: it plays on pulse 11 rather than on the step's pulse, and Retrig copies
/// between pulses 11 and 12 play there with it as one hit; nothing plays at or after 12.
#[test]
fn hits_in_the_last_clock_pulse_before_a_step_play_on_that_pulse() {
    for retrig in [0, 2] {
        let mut runner = externally_clocked_keys();
        runner.set_layer_step_rate_pulses(0, 6);
        runner.layers[0].link.activate_timing.delay = link_delay("7/8");
        runner.layers[0].link.activate_timing.retrigger_count = retrig;
        press(&mut runner);
        assert_eq!(clock_pulse_times(&mut runner, 20), [11], "Retrig {retrig}");
    }
}

/// A clock read that delivers two pulses at once, 10 to 12, crosses the step at 12: the Delay of
/// 7/8 due at 11.25 still plays, ahead of the step.
#[test]
fn a_batched_clock_read_across_a_step_still_plays_the_hits_before_it() {
    let mut runner = externally_clocked_keys();
    runner.set_layer_step_rate_pulses(0, 6);
    runner.layers[0].link.activate_timing.delay = link_delay("7/8");
    press(&mut runner);
    assert!(clock_pulse_times(&mut runner, 10).is_empty());
    let batched = runner
        .send(HostMessage::MidiRealtimeClock { pulses: 2 })
        .unwrap();
    assert_eq!(musical_note_ons(&batched).len(), 1, "{batched:?}");
    assert!(clock_pulse_times(&mut runner, 12).is_empty());
}

/// Between an external Start and its first clock no step has begun and no clock pulse is free
/// for a hit: a tile's On with a Delay of 1/2 and Retrig 2 routed then plays at once, alone, as
/// while stopped, instead of waiting for a place the downbeat drops it from.
#[test]
fn an_on_routed_before_the_first_external_clock_plays_at_once() {
    let mut runner = externally_clocked_keys();
    runner.transport.transport = RuntimeTransportState::Stopped;
    runner.midi.respond_to_start_stop = true;
    runner.layers[0].link.activate_timing.delay = link_delay("1/2");
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert!(runner.transport.awaiting_external_downbeat);
    let played = layer_event(&mut runner, 0, (2, 3), TileTriggerKind::Activate);
    assert_eq!(musical_note_ons(&played).len(), 1);
    assert!(runner.delayed_link_events[0].is_empty());
    assert!(clock_pulse_times(&mut runner, 24).is_empty());
}

/// On a 1-pulse step under an external clock no hit fits after the press on the clock: Retrig
/// queues no copy to strike the key again on the same pulse.
#[test]
fn a_step_with_no_clock_pulse_after_its_start_queues_no_retrig_copies() {
    let mut runner = externally_clocked_keys();
    runner.set_layer_step_rate_pulses(0, 1);
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    press(&mut runner);
    assert_eq!(clock_pulse_times(&mut runner, 1), [1]);
    assert!(runner.delayed_link_events[0].is_empty());
}

/// Under an external clock whose tempo is not the patch's, a Delay of 1/4 and Retrig 3 hit at 15,
/// 17.25, 19.5 and 21.75 and play on the first clock pulse at or after each, all before the
/// next step at 24.
#[test]
fn delay_and_retrig_hits_snap_to_external_clock_pulses() {
    let mut runner = externally_clocked_keys();
    runner.layers[0].link.activate_timing.delay = link_delay("1/4");
    runner.layers[0].link.activate_timing.retrigger_count = 3;
    press(&mut runner);
    assert_eq!(clock_pulse_times(&mut runner, 30), [15, 18, 20, 22]);
}

/// With 1:7 swing four warped pulses pass in each clock pulse of a beat's first half, so on a
/// 9-pulse layer the step at warped 27 and its Off's Retrig copy at warped 28 both play on clock
/// pulse 25. There tile (2, 3) goes dark as tile (5, 3), on the same pitch, lights: playing at
/// one time, the copy's release goes before the press, which keeps sounding.
#[test]
fn an_off_copy_on_the_steps_own_clock_pulse_does_not_end_a_press_of_its_pitch() {
    let mut runner = externally_clocked_keys();
    for (key, value) in [("transport.swingA", 1), ("transport.swingB", 7)] {
        if runner.menu.set_number_value_for_key(key, value) {
            runner.apply_or_schedule_menu_key(key).unwrap();
        }
    }
    runner.transport.applied_swing = runner.swing();
    runner.set_layer_step_rate_pulses(0, 9);
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.layers[0].link.x_pitch_enabled = false;
    runner.layers[0].link.deactivate_timing.retrigger_count = 8;
    let mapping = runner.mapping_config_for_layer(0);
    runner.layers[0].engine.set_mapping_config(mapping);
    press(&mut runner);
    assert_eq!(clock_pulse_times(&mut runner, 20), [3]);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    device_input(&mut runner, json!({ "type": "grid_press", "x": 5, "y": 3 }));
    assert!(clock_pulse_times(&mut runner, 4).is_empty());
    let messages = runner
        .send(HostMessage::MidiRealtimeClock { pulses: 1 })
        .unwrap();
    assert_eq!(runner.transport.current_ppqn_pulse, 25);
    let notes = messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => events.clone(),
            _ => Vec::new(),
        })
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => Some((true, note)),
            MusicalEvent::NoteOff { note, .. } => Some((false, note)),
            MusicalEvent::Cc { .. } => None,
        })
        .collect::<Vec<_>>();
    let pitch = notes.first().map(|(_, note)| *note);
    assert_eq!(
        notes.last(),
        pitch.map(|pitch| (true, pitch)).as_ref(),
        "{notes:?}"
    );
}
