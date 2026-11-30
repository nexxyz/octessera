//! Stopped or paused, both Timings arpeggiate the keys held at the patch's tempo from the first
//! key, on the runner's own ticks; Play puts a pool still held on the warped clock, Synced on
//! its grid.

use super::super::midi_note_in::{keyboard_runner, send_note};
use super::*;
use std::time::{Duration, Instant};

/// A Keys layer stopped with an Up Arp at 1/16, its clock held at `now`.
fn stopped_keyboard(now: Instant) -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.display.transients.set_test_now(now);
    runner
}

/// The runner's own tick between clock pulses, as the host sends it while the transport rests.
fn tick(runner: &mut NativeRunner) -> Vec<u8> {
    let messages = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 0,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();
    musical_note_ons(&messages)
        .into_iter()
        .map(|(_, note)| note)
        .collect()
}

fn down(runner: &mut NativeRunner, note: u8) -> Vec<u8> {
    musical_note_ons(&send_note(runner, [0x90, note, 90]))
        .into_iter()
        .map(|(_, note)| note)
        .collect()
}

/// A sixteenth at the patch's tempo.
fn sixteenth(runner: &NativeRunner) -> Duration {
    Duration::from_secs_f64(15.0 / runner.transport.bpm)
}

/// Stopped or paused, a held chord plays its first turn at once and one turn a Speed after, at
/// the patch's tempo, in either Timing; the host wakes the runner at each turn.
#[test]
fn stopped_or_paused_held_keys_arpeggiate_at_the_set_tempo() {
    for (transport, timing) in [
        (RuntimeTransportState::Stopped, ArpTiming::Synced),
        (RuntimeTransportState::Stopped, ArpTiming::Free),
        (RuntimeTransportState::Paused, ArpTiming::Synced),
    ] {
        let start = Instant::now();
        let mut runner = stopped_keyboard(start);
        runner.transport.transport = transport.clone();
        runner.layers[0].link.arp.timing = timing;
        let step = sixteenth(&runner);
        let mut played = down(&mut runner, 64);
        played.extend(down(&mut runner, 60));
        assert_eq!(runner.next_arp_deadline(), Some(start + step));
        assert!(tick(&mut runner).is_empty(), "nothing is due yet");
        for turn in 1..4 {
            runner.display.transients.set_test_now(start + step * turn);
            played.extend(tick(&mut runner));
        }
        assert_eq!(played, [64, 60, 64, 60], "{transport:?} {timing:?}");
        send_note(&mut runner, [0x80, 64, 0]);
        send_note(&mut runner, [0x80, 60, 0]);
        assert_eq!(runner.next_arp_deadline(), None);
    }
}

/// A key held from Stopped through Play keeps arpeggiating: Play puts its pool on the warped
/// clock, Synced on the Speed's grid from the downbeat.
#[test]
fn play_puts_a_held_pool_on_the_warped_clock() {
    let mut runner = stopped_keyboard(Instant::now());
    down(&mut runner, 60);
    let play = musical_note_ons(&device_input(
        &mut runner,
        json!({ "type": "button_s", "pressed": true }),
    ));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    assert_eq!(play, [(0, 60)], "the downbeat turn");
    assert_eq!(runner.next_arp_deadline(), None);
    assert_eq!(times(&turns(&mut runner, 18)), [6.0, 12.0, 18.0]);
}
