//! Stopped or paused, both Timings arpeggiate the keys held at the clock's tempo from the first
//! key, on the runner's own ticks; Play puts a pool still held on the warped clock, Synced
//! counted from Play.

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

/// A sixteenth at the clock's tempo.
fn sixteenth(runner: &NativeRunner) -> Duration {
    Duration::from_secs_f64(15.0 / runner.clock_bpm())
}

/// Whether two instants are within a microsecond of each other.
fn near(a: Instant, b: Instant) -> bool {
    a.max(b) - a.min(b) < Duration::from_micros(1)
}

/// Stopped or paused, a held chord plays its first turn at once and one turn a Speed after, at
/// the clock's tempo, in either Timing; the host wakes the runner at each turn.
#[test]
fn stopped_or_paused_held_keys_arpeggiate_at_the_clock_tempo() {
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

/// A key let go as its turn comes due leaves the Arp first, so that turn does not play it.
#[test]
fn a_key_let_go_as_its_turn_comes_due_plays_it_no_more() {
    let start = Instant::now();
    let mut runner = stopped_keyboard(start);
    let step = sixteenth(&runner);
    assert_eq!(down(&mut runner, 64), [64]);
    runner.display.transients.set_test_now(start + step);
    let released = send_note(&mut runner, [0x80, 64, 0]);
    assert!(musical_note_ons(&released).is_empty());
    assert!(tick(&mut runner).is_empty());
}

/// A BPM turn while stopped reaches the turn already waiting: the rest of its Speed plays at the
/// new tempo, as a playing pool's turn does, and the turn after it a whole Speed later.
#[test]
fn a_stopped_arp_takes_a_tempo_change_on_its_next_turn() {
    let start = Instant::now();
    let mut runner = stopped_keyboard(start);
    let step = sixteenth(&runner);
    down(&mut runner, 64);
    down(&mut runner, 60);
    runner.display.transients.set_test_now(start + step / 2);
    super::super::tempo_modulation::set_menu_number(&mut runner, "transport.bpm", 60);
    let slow = sixteenth(&runner);
    assert_eq!(slow, step * 2);
    let next = start + step / 2 + slow / 2;
    assert_eq!(runner.next_arp_deadline(), Some(next));
    runner.display.transients.set_test_now(start + step);
    assert!(tick(&mut runner).is_empty(), "the old tempo's turn is gone");
    runner.display.transients.set_test_now(next);
    assert_eq!(tick(&mut runner), [60]);
    assert_eq!(runner.next_arp_deadline(), Some(next + slow));
}

/// A chord held down while playing goes on arpeggiating at the clock's tempo through a Pause, as
/// through Play from Stopped: the keys still down stay in their pool, the next turn a sixteenth
/// after the one played at Pause rather than at once. A Stop from the Play key,
/// the host or an external MIDI Stop lets them go: the Arp stops, the key-ups end nothing, and a
/// key pressed again plays.
#[test]
fn a_chord_held_through_pause_keeps_arpeggiating_and_stop_ends_it() {
    for how in ["pause", "shift stop", "host stop", "midi stop"] {
        let started = Instant::now();
        let mut runner = stopped_keyboard(started);
        play_key(&mut runner);
        down(&mut runner, 64);
        down(&mut runner, 60);
        let start = started + Duration::from_secs(1);
        runner.display.transients.set_test_now(start);
        match how {
            "pause" => play_key(&mut runner),
            "shift stop" => {
                runner.display.ui.shift_held = true;
                play_key(&mut runner);
                runner.display.ui.shift_held = false;
            }
            "host stop" => {
                runner.send(HostMessage::TransportStop).unwrap();
            }
            _ => {
                runner.midi.respond_to_start_stop = true;
                runner.transport.sync_source = SyncSource::External;
                runner.send(HostMessage::MidiRealtimeStop).unwrap();
            }
        }
        assert_ne!(
            runner.transport.transport,
            RuntimeTransportState::Playing,
            "{how}"
        );
        let paused = how == "pause";
        assert_eq!(
            arp_pool_keys(&runner, 0).len(),
            if paused { 2 } else { 0 },
            "{how}"
        );
        let step = sixteenth(&runner);
        let mut played = tick(&mut runner);
        for turn in 1..4 {
            runner.display.transients.set_test_now(start + step * turn);
            played.extend(tick(&mut runner));
        }
        assert_eq!(
            played.len(),
            if paused { 3 } else { 0 },
            "{how}: {played:?}"
        );
        let mut ups = send_note(&mut runner, [0x80, 64, 0]);
        ups.extend(send_note(&mut runner, [0x80, 60, 0]));
        assert_eq!(runner.next_arp_deadline(), None, "{how}");
        if !paused {
            assert!(routed_events(&ups, false).is_empty(), "{how}: {ups:?}");
            assert_eq!(down(&mut runner, 60), [60], "{how}");
        }
    }
}

fn play_key(runner: &mut NativeRunner) {
    for pressed in [true, false] {
        device_input(runner, json!({ "type": "button_s", "pressed": pressed }));
    }
}

/// An Octaves copy that would rise above note 127 is left out of the pattern rather than played
/// as 127: a key at 120 with Octaves 1 plays alone, and one at 110 with its copy at 122.
#[test]
fn octaves_copies_above_the_top_note_are_left_out() {
    for (note, expected) in [(120, vec![120, 120, 120]), (110, vec![110, 122, 110])] {
        let start = Instant::now();
        let mut runner = stopped_keyboard(start);
        runner.layers[0].link.arp.octave_spread = 1;
        runner.layers[0].link.starting_note = 64;
        runner.refresh_all_layer_links();
        let step = sixteenth(&runner);
        let mut played = down(&mut runner, note);
        for turn in 1..3 {
            runner.display.transients.set_test_now(start + step * turn);
            played.extend(tick(&mut runner));
        }
        assert_eq!(played, expected, "{note}");
    }
}

/// Pause keeps a held pool's next turn where its count had it: the first paused turn falls when
/// the playing one was due, not at once.
#[test]
fn pause_keeps_the_next_turn_when_it_was_due() {
    let mut runner = keyboard_runner("keys");
    runner.layers[0].link.arp.mode = ArpMode::Up;
    play_key(&mut runner);
    assert_eq!(down(&mut runner, 60), [60]);
    internal_pulses(&mut runner, 2);
    let start = Instant::now() + Duration::from_secs(1);
    runner.display.transients.set_test_now(start);
    play_key(&mut runner);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    assert!(tick(&mut runner).is_empty(), "no turn at once");
    let due = start + sixteenth(&runner) * 4 / 6;
    let deadline = runner.next_arp_deadline().unwrap();
    assert!(deadline.max(due) - deadline.min(due) < Duration::from_micros(1));
    runner.display.transients.set_test_now(deadline);
    assert_eq!(tick(&mut runner), [60]);
}

/// Resume keeps a held pool going from where Pause left it: paused a quarter Speed after a turn,
/// Free plays three quarters of a Speed into the warped clock, a Speed after the last paused
/// turn, and Synced takes its next turn counted from Play at or after that, never sooner than a
/// Speed; the turns after are a Speed apart.
#[test]
fn resume_plays_the_next_turn_a_speed_after_the_last_paused_one() {
    for (timing, expected) in [
        (ArpTiming::Synced, [12.0, 18.0, 24.0]),
        (ArpTiming::Free, [6.5, 12.5, 18.5]),
    ] {
        let mut runner = keyboard_runner("keys");
        runner.layers[0].link.arp.mode = ArpMode::Up;
        runner.layers[0].link.arp.timing = timing;
        play_key(&mut runner);
        assert_eq!(down(&mut runner, 60), [60]);
        internal_pulses(&mut runner, 2);
        let start = Instant::now() + Duration::from_secs(1);
        runner.display.transients.set_test_now(start);
        play_key(&mut runner);
        let last = runner.next_arp_deadline().unwrap();
        runner.display.transients.set_test_now(last);
        assert_eq!(tick(&mut runner), [60], "{timing:?}");
        let step = sixteenth(&runner);
        runner.display.transients.set_test_now(last + step / 4);
        play_key(&mut runner);
        assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
        let resumed = times(&turns(&mut runner, 22));
        assert_eq!(resumed[..3], expected, "{timing:?}");
        let first_gap = 0.25 + (resumed[0] - 2.0) / 6.0;
        assert!(first_gap >= 1.0, "{timing:?}: {first_gap} Speeds");
        assert_eq!(
            [resumed[1] - resumed[0], resumed[2] - resumed[1]],
            [6.0, 6.0],
            "{timing:?}"
        );
    }
}

/// A key held from Stopped through Play keeps arpeggiating: Play puts its pool on the warped
/// clock, Synced every Speed counted from the downbeat.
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

/// A key held through an external Start waits for the clock's first pulse: nothing plays while
/// the Start waits, and the downbeat plays its turn once.
#[test]
fn a_key_held_through_an_external_start_plays_on_the_downbeat_alone() {
    let start = Instant::now();
    let mut runner = stopped_keyboard(start);
    runner.transport.sync_source = SyncSource::External;
    assert_eq!(down(&mut runner, 60), [60]);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert!(runner.transport.awaiting_external_downbeat);
    assert_eq!(runner.next_arp_deadline(), None);
    let step = sixteenth(&runner);
    runner.display.transients.set_test_now(start + step * 3);
    assert!(
        tick(&mut runner).is_empty(),
        "no turn while the Start waits"
    );
    let downbeat = runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 1,
            arrival: None,
        })
        .unwrap();
    assert_eq!(musical_note_ons(&downbeat), [(0, 60)]);
}

/// A stopped Keys press whose X binding turns the Arp on leaves its layer's drain waiting for
/// the next step or press; Play lands that drain as it starts, so the finger's key, pressed with
/// the Arp off and never in a pool, ends there rather than sounding on outside the Arp.
#[test]
fn a_drain_waiting_at_play_lets_its_live_keys_go() {
    let mut runner = arp_keys(ArpMode::None, "1/16");
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": "immediate" }),
            None,
        )
        .unwrap();
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(NativeParamBinding {
        key: "layers.0.link.arp.mode".into(),
        label: None,
        kind: "enum".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: vec!["up".into(); 8],
        invert: false,
    });
    runner.transport.transport = RuntimeTransportState::Stopped;
    press(&mut runner, 1);
    assert_eq!(runner.layers[0].link.arp.mode, ArpMode::Up);
    assert!(runner.layers[0].pending_drain.is_some());
    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    let down = runner.live_key_releases().count();
    assert_eq!(
        (
            down,
            arp_pool_keys(&runner, 0).len(),
            runner.held_keys.held_count()
        ),
        (0, 0, 0),
        "Play lands the waiting drain"
    );
}

/// Stopped under an external clock, the Arp plays at the master's measured tempo, and when the
/// master changes tempo its turns follow from the next one.
#[test]
fn a_stopped_arp_follows_the_external_masters_tempo() {
    let start = Instant::now();
    let mut runner = stopped_keyboard(start);
    runner.transport.sync_source = SyncSource::External;
    runner.observe_external_clock_tempo_at(start);
    let mut at = start;
    let mut clocks = |runner: &mut NativeRunner, bpm: f64, pulses: u32| {
        let pulse = Duration::from_secs_f64(60.0 / bpm / 24.0);
        for _ in 0..pulses {
            at += pulse;
            runner.display.transients.set_test_now(at);
            runner.observe_external_clock_tempo_at(at);
            tick(runner);
        }
        at
    };
    let now = clocks(&mut runner, 100.0, 24);
    assert_eq!(runner.clock_bpm().round(), 100.0);
    down(&mut runner, 64);
    down(&mut runner, 60);
    assert!(near(
        runner.next_arp_deadline().unwrap(),
        now + Duration::from_secs_f64(0.15)
    ));

    clocks(&mut runner, 75.0, 96 * 2);
    assert_eq!(runner.clock_bpm().round(), 75.0);
    let due = runner.next_arp_deadline().unwrap();
    runner.display.transients.set_test_now(due);
    assert_eq!(tick(&mut runner).len(), 1);
    assert!(near(
        runner.next_arp_deadline().unwrap(),
        due + Duration::from_secs_f64(15.0 / runner.clock_bpm())
    ));
}

/// Paused with an LFO riding BPM, the Arp's turns and their notes keep the LFO's tempo, the one
/// the Gates play at, rather than the set BPM.
#[test]
fn a_paused_arp_plays_at_the_lfos_tempo() {
    let mut runner = keyboard_runner("keys");
    runner.layers[0].link.arp.mode = ArpMode::Up;
    super::super::tempo_lfo::lfo_on(&mut runner, "transport.bpm", "1/4", 50);
    play_key(&mut runner);
    internal_pulses(&mut runner, 5);
    let start = Instant::now() + Duration::from_secs(1);
    runner.display.transients.set_test_now(start);
    play_key(&mut runner);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    let bpm = runner.clock_bpm();
    assert!((bpm - 120.0).abs() > 1.0, "{bpm}");

    let pressed = send_note(&mut runner, [0x90, 60, 90]);
    let lengths = pressed
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => events.as_slice(),
            _ => &[],
        })
        .filter_map(|event| match event {
            platform_core::MusicalEvent::NoteOn { duration_ms, .. } => *duration_ms,
            _ => None,
        })
        .collect::<Vec<_>>();
    let gate = f64::from(runner.layers[0].link.arp.gate_pct) / 100.0;
    assert_eq!(lengths, [(15_000.0 / bpm * gate) as u32]);
    assert!(near(
        runner.next_arp_deadline().unwrap(),
        start + Duration::from_secs_f64(15.0 / bpm)
    ));
}
