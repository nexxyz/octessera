//! A clock read that catches up more than a beat, as a long stall of the runtime loop brings it:
//! its pulses before its last still move everything on and play their releases, but strike
//! nothing. An external clock counts from its own arrival, so one that arrived more than a beat
//! before the runtime reads it is past the same way.

use super::catch_up_order::ON_OFF;
use super::scan_events::{scan_runner, set_actions};
use super::*;
use realtime_engine::synth::{BEND_MSB, MIRROR_BEND_MSB};

/// Layer 0 strikes a Hold note on alternate 1/16 steps and ends it on the steps between, with
/// Retrig 3, so each pulse step has presses and releases to play.
fn striking_runner() -> NativeRunner {
    let mut runner = scan_runner("hold", &[0, 2, 4, 6]);
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.stamp_every_tile("0", 3);
    runner
}

/// When after the read's stamp each note-on sounds, in pulses.
fn note_on_pulses(runner: &NativeRunner, messages: &[RunnerMessage]) -> Vec<f64> {
    pulses_of(runner, messages, |event| {
        matches!(event, MusicalEvent::NoteOn { .. })
    })
}

/// When after the read's stamp each event `picks` sounds, in pulses.
fn pulses_of(
    runner: &NativeRunner,
    messages: &[RunnerMessage],
    picks: impl Fn(&MusicalEvent) -> bool,
) -> Vec<f64> {
    let pulse_nanos = 60e9 / (24.0 * runner.clock_bpm());
    let mut at = 0;
    let mut pulses = Vec::new();
    for message in messages {
        match message {
            RunnerMessage::SequencedOffset { nanos } => at = *nanos,
            RunnerMessage::MusicalEvents { events } => pulses.extend(
                events
                    .iter()
                    .filter(|event| picks(event))
                    .map(|_| at as f64 / pulse_nanos),
            ),
            _ => {}
        }
    }
    pulses
}

/// The note-ons of each of the next `pulses` pulses, read one at a time.
fn struck_next(runner: &mut NativeRunner, pulses: usize) -> Vec<Vec<MusicalEvent>> {
    (0..pulses)
        .map(|_| {
            let events = routed_events(&internal_pulses(runner, 1), false);
            let ons = events.into_iter();
            ons.filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
                .collect()
        })
        .collect()
}

/// A 2 s stall at 120 BPM, while `make`'s runner holds a key, reaches it as one read of 96
/// pulses: nothing before its last pulse strikes, though one pulse at a time strikes there, a
/// held key's release still plays, the steps after it strike as after 96 pulses read one at a
/// time, and every key ends. Returns whether a key was down going into the stall, held or in an
/// Arp pool.
fn resumes_in_time_after_a_stall(make: fn() -> NativeRunner) -> bool {
    let (mut stalled, mut steady) = (make(), make());
    assert_eq!(stalled.clock_bpm(), 120.0);
    for _ in 0..6 {
        internal_pulses(&mut stalled, 1);
        internal_pulses(&mut steady, 1);
    }
    let held = stalled.held_keys.held_count() > 0;
    let mut pools = stalled.link_arp.pools.iter().flatten();
    let pooled = pools.any(|pool| !pool.keys.is_empty());
    let messages = internal_pulses(&mut stalled, 96);
    let struck = note_on_pulses(&stalled, &messages);
    assert!(struck.iter().all(|pulse| *pulse >= 95.0), "{struck:?}");
    let released = routed_events(&messages, false);
    let released = released
        .iter()
        .any(|event| matches!(event, MusicalEvent::NoteOff { .. }));
    assert_eq!(released, held, "{messages:?}");
    let steady_struck = struck_next(&mut steady, 96);
    assert!(steady_struck[..95].iter().any(|ons| !ons.is_empty()));
    let after = |runner: &mut NativeRunner| {
        let struck = struck_next(runner, 48);
        assert!(struck.iter().any(|ons| !ons.is_empty()));
        (struck, runner.held_keys.held_count())
    };
    assert_eq!(after(&mut stalled), after(&mut steady));
    stalled.send(HostMessage::TransportStop).unwrap();
    assert_eq!(stalled.held_keys.held_count(), 0);
    held || pooled
}

#[test]
fn a_stall_of_two_seconds_resumes_in_time_without_a_burst_of_old_notes() {
    assert!(resumes_in_time_after_a_stall(striking_runner));
}

/// The same with the layer's Arp on: the presses the stall drops still join and leave its pool
/// with their tiles, so its turns after the stall and its keys match one pulse at a time.
#[test]
fn a_stall_over_an_arp_with_retrig_resumes_in_time_and_every_key_ends() {
    assert!(resumes_in_time_after_a_stall(|| {
        let mut runner = striking_runner();
        runner.layers[0].link.arp.mode = ArpMode::Up;
        runner
    }));
}

/// The pulses a stall skips drop each press with its tile's lane values: no filter CC or lane
/// bend of a press that never sounds goes out ahead of the stall's last pulse.
#[test]
fn a_stall_drops_the_lane_values_of_the_presses_it_skips() {
    let mut runner = striking_runner();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].bend_range = 12;
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::Y, LaneKind::Bend)
        .enabled = true;
    runner.rebuild_menu();
    for _ in 0..6 {
        internal_pulses(&mut runner, 1);
    }
    let messages = internal_pulses(&mut runner, 96);
    let lane_values = pulses_of(&runner, &messages, |event| {
        matches!(
            event,
            MusicalEvent::Cc {
                controller: 74 | BEND_MSB | MIRROR_BEND_MSB,
                ..
            }
        )
    });
    assert!(!lane_values.is_empty());
    assert!(
        lane_values.iter().all(|pulse| *pulse >= 95.0),
        "{lane_values:?}"
    );
}

/// A 2 s stall under an external clock, whose host hands the runtime one clock per message: the
/// clocks that arrived more than a beat before the runtime reads them strike nothing, the rest
/// play, and the clocks after the stall strike as if none was late.
#[test]
fn a_stall_under_an_external_clock_skips_the_clocks_more_than_a_beat_old() {
    let pulse = std::time::Duration::from_secs_f64(60.0 / 120.0 / 24.0);
    let start = Instant::now();
    let played = |stall: bool| {
        let mut runner = striking_runner();
        runner.test_set_midi_enabled(true);
        runner.transport.sync_source = SyncSource::External;
        let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig {
            sync_source: SyncSource::External,
            ..crate::RuntimeConfig::default()
        });
        let mut host = crate::tests::support::FakeHost::default();
        let mut struck = Vec::new();
        for clock in 1..=168_u32 {
            let at = start + pulse * clock;
            let stalled = stall && (25..=120).contains(&clock);
            runner.test_set_display_time(if stalled { start + pulse * 120 } else { at });
            host.musical_events.clear();
            runtime
                .handle_midi_realtime_bytes_with_output(&[0xF8], Some(at), &mut runner, &mut host)
                .unwrap();
            let ons = host.musical_events.iter();
            struck.push(
                ons.filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
                    .count(),
            );
        }
        (struck, runner.held_keys.held_count())
    };
    let (stalled, held) = played(true);
    let (steady, steady_held) = played(false);
    assert!(stalled[24..95].iter().all(|ons| *ons == 0), "{stalled:?}");
    assert!(steady[24..95].iter().any(|ons| *ons > 0), "{steady:?}");
    assert_eq!(stalled[96..120], steady[96..120]);
    assert_eq!((&stalled[120..], held), (&steady[120..], steady_held));
}

/// A read of a beat, as a stall under a beat brings it, still plays every note it holds.
#[test]
fn a_stall_under_a_beat_still_plays_every_note() {
    let mut stalled = striking_runner();
    let mut steady = striking_runner();
    let batched = routed_events(&internal_pulses(&mut stalled, 25), false);
    let one_by_one: Vec<_> = (0..25)
        .flat_map(|_| routed_events(&internal_pulses(&mut steady, 1), false))
        .collect();
    assert!(batched
        .iter()
        .any(|event| matches!(event, MusicalEvent::NoteOn { .. })));
    assert_eq!(batched, one_by_one);
}

/// An external clock read that brings 40 clocks at once, as a host batching a stall's backlog
/// hands them over half a pulse after its last clock: the clocks that arrived more than a beat
/// before the read strike nothing, but those of its last beat strike as one clock at a time
/// would, late, from the first clock inside the beat on.
#[test]
fn an_external_backlog_read_at_once_still_strikes_its_last_beat() {
    let pulse = std::time::Duration::from_secs_f64(60.0 / 120.0 / 24.0);
    let start = Instant::now();
    let external = || {
        let mut runner = striking_runner();
        runner.test_set_midi_enabled(true);
        runner.transport.sync_source = SyncSource::External;
        runner
    };
    let read = |runner: &mut NativeRunner, pulses: u32, first: u32, now: Duration| {
        runner.test_set_display_time(start + now);
        let arrival = Some(crate::protocol::ClockArrival {
            at: start + pulse * first,
            apart: pulse,
        });
        let messages = runner
            .send(HostMessage::MidiRealtimeClock { pulses, arrival })
            .unwrap();
        let events = routed_events(&messages, false);
        let ons = events.iter();
        ons.filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
            .count()
    };
    let (mut stalled, mut steady) = (external(), external());
    for clock in 0..6 {
        read(&mut stalled, 1, clock, pulse * clock);
        read(&mut steady, 1, clock, pulse * clock);
    }
    // Clock 15 of the read arrived a beat and a half pulse before it, clock 16 half a pulse
    // inside the beat.
    let struck = read(&mut stalled, 40, 6, pulse * 45 + pulse / 2);
    let steady: Vec<_> = (6..46)
        .map(|clock| read(&mut steady, 1, clock, pulse * clock))
        .collect();
    assert!(steady[..16].iter().any(|ons| *ons > 0), "{steady:?}");
    assert!(steady[16] > 0, "{steady:?}");
    assert_eq!(struck, steady[16..].iter().sum::<usize>(), "{steady:?}");
}
