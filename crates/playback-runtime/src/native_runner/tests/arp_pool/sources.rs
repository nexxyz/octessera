//! What is in a pool: a scanning column while its tiles are down, every lit tile off a scan, a
//! keyboard's keys on the layer's channel and a Drum's pads; and what leaves it: a key's Off on
//! its own instrument only, also when a step flushes it early.

use super::super::scan_events::scan_runner;
use super::super::substep_key_release::{clock_pulse_times, externally_clocked_keys};
use super::*;

/// The scan step, in pulses, the lit column of `runner` plays on, and its notes low to high, as
/// it plays with no Arp.
fn column_step(runner: &mut NativeRunner, lap: u32) -> (f64, Vec<u8>) {
    let played = turns(runner, lap);
    let at = played[0].0;
    let mut chord = played
        .iter()
        .filter(|(time, _)| *time == at)
        .map(|(_, note)| *note)
        .collect::<Vec<_>>();
    chord.sort_unstable();
    (at, chord)
}

/// A scanning column is the pool while its tiles are down: at a Speed faster than the scan step
/// it arpeggiates inside that step and stops as the line moves on, at either Scan Unit.
#[test]
fn a_scanning_column_arpeggiates_inside_its_step() {
    for (unit, speed, turn) in [
        ("1/16", "1/64", 1.5),
        ("1/8", "1/32", 3.0),
        ("1/8", "1/16T", 4.0),
    ] {
        let scan = |mode| {
            let mut runner = scan_runner("oneshot", &[]);
            runner.layers[0].link.scan_unit = unit.into();
            for y in [1, 2, 4] {
                grid_tap(&mut runner, 1, y);
            }
            let arp = &mut runner.layers[0].link.arp;
            arp.mode = mode;
            arp.speed = ArpSpeed::from_wire_name(speed).unwrap();
            runner
        };
        let lap = 8 * runner_step(unit);
        let (at, chord) = column_step(&mut scan(ArpMode::None), lap);
        let played = turns(&mut scan(ArpMode::Up), lap);
        let steps = (f64::from(runner_step(unit)) / turn) as usize;
        let expected = (0..steps)
            .map(|index| (at + index as f64 * turn, chord[index % chord.len()]))
            .collect::<Vec<_>>();
        assert_eq!(played, expected, "Scan Unit {unit} at {speed}");
    }
}

fn runner_step(unit: &str) -> u32 {
    crate::timing_units::note_unit_to_pulses(unit)
}

/// Off a scan, every lit tile is in the pool, and the turns go round all of them.
#[test]
fn every_lit_tile_off_a_scan_is_in_the_pool() {
    let notes_down = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    for index in [4, 2, 1, 3] {
        press(&mut runner, index);
    }
    let played = turns(&mut runner, 30);
    let pooled = arp_pool_keys(&runner, 0)
        .into_iter()
        .map(|(_, pitch)| pitch)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(pooled.len(), 4);
    assert_eq!(notes(&played), notes_down);
}

/// A Step Rate change that brings the layer's next step ahead of a waiting Off flushes the Off
/// there, and its key leaves the pool with it: nothing dark goes on arpeggiating (N2).
#[test]
fn a_step_flushing_a_waiting_off_takes_its_key_out_of_the_pool() {
    let mut runner = arp_keys(ArpMode::Up, "1/32");
    press(&mut runner, 2);
    let mut played = turns(&mut runner, 13);
    runner.layers[0].link.stamp_every_tile("1/2", 0);
    release(&mut runner, 2);
    played.extend(turns(&mut runner, 13));
    runner.set_layer_step_rate_pulses(0, 3);
    played.extend(turns(&mut runner, 24));
    assert_eq!(times(&played), [12.0, 15.0, 18.0, 21.0, 24.0]);
    assert!(arp_pool_keys(&runner, 0).is_empty());
}

/// An Off routed to another instrument ends nothing of this one: the key stays in its own
/// instrument's pool and goes on playing.
#[test]
fn an_off_routed_to_another_instrument_leaves_the_key_in_its_pool() {
    let [_, b, ..] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    runner.layers[0].link.deactivate.slot = 1;
    runner.refresh_active_mapping_config();
    press(&mut runner, 2);
    let mut played = turns(&mut runner, 13);
    release(&mut runner, 2);
    played.extend(turns(&mut runner, 30));
    assert_eq!(times(&played), [12.0, 18.0, 24.0, 30.0, 36.0, 42.0]);
    assert_eq!(arp_pool_keys(&runner, 0), [(0, b)]);
}

/// A keyboard's keys on the layer's channel join its pool while they are down, and each key-up
/// takes its key out.
#[test]
fn notes_in_keys_join_the_pool_until_their_key_up() {
    let mut runner = super::super::midi_note_in::keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.arp.mode = ArpMode::Up;
    let note = |runner: &mut NativeRunner, bytes| {
        super::super::midi_note_in::send_note(runner, bytes);
    };
    note(&mut runner, [0x90, 64, 90]);
    note(&mut runner, [0x90, 60, 90]);
    note(&mut runner, [0x91, 67, 90]);
    let mut played = turns(&mut runner, 18);
    note(&mut runner, [0x80, 64, 0]);
    played.extend(turns(&mut runner, 12));
    assert_eq!(arp_pool_keys(&runner, 0), [(0, 60)]);
    // 64 struck at once at pulse 0; 60 joined after that turn, so the pass ends and starts over.
    assert_eq!(notes(&played), [60, 64, 60, 60, 60]);
}

/// Under the sustain pedal a key-up leaves its key in the pool; the pedal coming up takes it out.
#[test]
fn sustained_notes_in_keys_stay_in_the_pool_until_the_pedal_comes_up() {
    use super::super::midi_note_in::send_note;
    let mut runner = super::super::midi_note_in::keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.arp.mode = ArpMode::Up;
    let pedal = |runner: &mut NativeRunner, value| {
        let change = crate::MidiControlChange::parse(&[0xB0, 64, value]).unwrap();
        runner.send(change.into()).unwrap();
    };
    pedal(&mut runner, 127);
    send_note(&mut runner, [0x90, 60, 90]);
    send_note(&mut runner, [0x90, 64, 90]);
    send_note(&mut runner, [0x80, 64, 0]);
    assert_eq!(arp_pool_keys(&runner, 0), [(0, 60), (0, 64)]);
    let played = turns(&mut runner, 18);
    assert!(notes(&played).contains(&64), "{:?}", notes(&played));
    pedal(&mut runner, 0);
    assert_eq!(arp_pool_keys(&runner, 0), [(0, 60)]);
}

/// A Drum's pads go round in pad order, take no Octaves copies and keep their own length.
#[test]
fn drum_pads_go_round_in_pad_order_without_octaves() {
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    runner.layers[0].link.arp.octave_spread = 2;
    let mut payload = runner.config_payload();
    let drum = &mut payload["runtimeConfig"]["instruments"][0];
    drum["type"] = json!("drum");
    drum["drum"]["assignments"] = json!([
        { "x": 1, "y": 1, "voice": 3 },
        { "x": 2, "y": 2, "voice": 1 },
        { "x": 4, "y": 3, "voice": 2 }
    ]);
    runner.apply_config_payload(payload).unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    for index in [1, 2, 3] {
        press(&mut runner, index);
    }
    let voices = pulse_by_pulse(&mut runner, 36)
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::TileHits { hits } => hits.clone(),
            _ => Vec::new(),
        })
        .filter(|hit| hit.velocity > 0)
        .map(|hit| hit.voice)
        .collect::<Vec<_>>();
    assert_eq!(voices, [1, 2, 3, 1, 2]);
}

/// Under an external clock each turn plays on the clock pulse at or after its time.
#[test]
fn under_an_external_clock_turns_play_on_the_clock_pulses() {
    for (speed, expected) in [
        ("1/16T", vec![12, 16, 20, 24]),
        ("1/64", vec![12, 14, 15, 17, 18, 20, 21, 23, 24]),
    ] {
        let mut runner = externally_clocked_keys();
        runner.layers[0].link.arp.mode = ArpMode::Up;
        runner.layers[0].link.arp.speed = ArpSpeed::from_wire_name(speed).unwrap();
        press(&mut runner, 2);
        assert_eq!(clock_pulse_times(&mut runner, 24), expected, "{speed}");
    }
}
