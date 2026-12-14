use super::support::{set_runtime_playing, FakeHost};
use crate::{
    CoreRunner, HostMessage, MidiNote, MusicalEvent, PlaybackRuntime, RunnerMessage, RuntimeConfig,
    SyncSource,
};
use std::time::{Duration, Instant};

pub(crate) fn midi_out_runtime() -> PlaybackRuntime {
    PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: true,
        midi_out_internal_channels: u16::MAX,
        midi_echo_guard: true,
    })
}

pub(crate) fn dispatch_note(
    runtime: &mut PlaybackRuntime,
    runner: &mut impl CoreRunner,
    host: &mut FakeHost,
    bytes: [u8; 3],
) {
    let message: HostMessage = MidiNote::parse(&bytes).unwrap().into();
    runtime
        .dispatch_host_message(message, runner, host)
        .unwrap();
}

/// A sequencer stand-in: every pulse sends one MIDI note; it keeps the keyboard notes it gets.
#[derive(Default)]
struct SequencerRunner {
    keyboard: Vec<HostMessage>,
}

impl CoreRunner for SequencerRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        if matches!(message, HostMessage::MidiNote { .. }) {
            self.keyboard.push(message);
            return Ok(Vec::new());
        }
        Ok(vec![RunnerMessage::MidiEvents {
            events: vec![MusicalEvent::NoteOn {
                channel: 2,
                note: 64,
                velocity: 90,
                duration_ms: Some(30),
            }],
        }])
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

#[test]
fn a_note_the_runtime_played_drops_its_channel_and_key_from_midi_in_for_250_ms() {
    let mut runtime = midi_out_runtime();
    let mut runner = SequencerRunner::default();
    let start = Instant::now();
    let mut host = FakeHost {
        clock: Some(start),
        ..FakeHost::default()
    };
    set_runtime_playing(&mut runtime, &mut host);
    host.midi_message_at.clear();
    runtime.advance(100, &mut runner, &mut host).unwrap();
    let sent_at = host
        .midi_messages
        .iter()
        .zip(&host.midi_message_at)
        .filter(|(bytes, _)| *bytes == &vec![0x92, 64, 90])
        .filter_map(|(_, at)| *at)
        .max()
        .expect("the sequencer note goes out stamped");
    runner.keyboard.clear();

    host.clock = Some(sent_at + Duration::from_millis(5));
    dispatch_note(&mut runtime, &mut runner, &mut host, [0x92, 64, 90]);
    assert!(runner.keyboard.is_empty(), "its echo is dropped");
    host.clock = Some(sent_at + Duration::from_millis(200));
    dispatch_note(&mut runtime, &mut runner, &mut host, [0x92, 64, 1]);
    assert!(
        runner.keyboard.is_empty(),
        "a slow echo at any velocity is dropped"
    );

    dispatch_note(&mut runtime, &mut runner, &mut host, [0x92, 65, 90]);
    dispatch_note(&mut runtime, &mut runner, &mut host, [0x93, 64, 90]);
    assert_eq!(runner.keyboard.len(), 2, "another key or channel plays");

    host.clock = Some(sent_at + Duration::from_millis(251));
    dispatch_note(&mut runtime, &mut runner, &mut host, [0x92, 64, 90]);
    assert_eq!(
        runner.keyboard.len(),
        3,
        "250 ms after the runtime's note that key plays again"
    );
}

#[test]
fn a_key_up_right_after_a_sequenced_note_off_on_the_same_note_reaches_the_runner() {
    let mut runtime = midi_out_runtime();
    let mut runner = SequencerRunner::default();
    let start = Instant::now();
    let mut host = FakeHost {
        clock: Some(start),
        ..FakeHost::default()
    };
    set_runtime_playing(&mut runtime, &mut host);
    host.midi_message_at.clear();
    runtime.advance(100, &mut runner, &mut host).unwrap();
    let off_at = host
        .midi_messages
        .iter()
        .zip(&host.midi_message_at)
        .find(|(bytes, _)| *bytes == &vec![0x82, 64, 64])
        .and_then(|(_, at)| *at)
        .expect("the sequenced note-off goes out");
    runner.keyboard.clear();

    host.clock = Some(off_at + Duration::from_millis(5));
    dispatch_note(&mut runtime, &mut runner, &mut host, [0x82, 64, 64]);
    assert_eq!(
        runner.keyboard,
        vec![HostMessage::MidiNote {
            channel: 2,
            note: 64,
            velocity: 0,
        }],
        "a note-off is never an echo, so the key-up releases the held note"
    );
}

#[test]
fn a_player_pressing_a_key_the_runtime_played_within_250_ms_is_not_heard() {
    let mut runtime = midi_out_runtime();
    let mut runner = SequencerRunner::default();
    let start = Instant::now();
    let mut host = FakeHost {
        clock: Some(start),
        ..FakeHost::default()
    };
    set_runtime_playing(&mut runtime, &mut host);
    host.midi_message_at.clear();
    runtime.advance(100, &mut runner, &mut host).unwrap();
    let sent_at = host
        .midi_messages
        .iter()
        .zip(&host.midi_message_at)
        .filter(|(bytes, _)| *bytes == &vec![0x92, 64, 90])
        .filter_map(|(_, at)| *at)
        .max()
        .expect("the sequencer note goes out stamped");
    runner.keyboard.clear();

    host.clock = Some(sent_at + Duration::from_millis(200));
    dispatch_note(&mut runtime, &mut runner, &mut host, [0x92, 64, 110]);
    host.clock = Some(sent_at + Duration::from_millis(240));
    dispatch_note(&mut runtime, &mut runner, &mut host, [0x82, 64, 64]);
    assert_eq!(
        runner.keyboard,
        vec![HostMessage::MidiNote {
            channel: 2,
            note: 64,
            velocity: 0,
        }],
        "the press can't be told from an echo, so it is dropped; its key-up still arrives"
    );
}

/// Send MIDI copies a One-Shot internal note with its Gate; a note-off that cuts the note before
/// its Gate ends cuts the copy too, once, and leaves no note-off scheduled.
#[test]
fn a_cut_one_shot_note_cuts_its_send_midi_copy() {
    let mut runtime = midi_out_runtime();
    let mut host = FakeHost::default();
    let events = |event| {
        vec![RunnerMessage::MusicalEvents {
            events: vec![event],
        }]
    };
    let note_on = MusicalEvent::NoteOn {
        channel: 1,
        note: 64,
        velocity: 90,
        duration_ms: Some(500),
    };
    let note_off = MusicalEvent::NoteOff {
        channel: 1,
        note: 64,
    };
    runtime
        .ingest_runner_messages(events(note_on), &mut host)
        .unwrap();
    runtime
        .ingest_runner_messages(events(note_off), &mut host)
        .unwrap();

    assert_eq!(host.midi_messages, [vec![0x91, 64, 90], vec![0x81, 64, 64]]);
    assert!(!runtime.has_scheduled_midi());
}

/// A MIDI Inst on a copied internal channel strikes the note a One-Shot copy sounds: the strike
/// takes the note over, so the internal note's later cut leaves the MIDI Inst's note and its
/// scheduled end alone.
#[test]
fn a_cut_one_shot_note_leaves_a_midi_inst_note_on_its_channel() {
    let mut runtime = midi_out_runtime();
    let mut host = FakeHost::default();
    let note_on = |duration_ms| MusicalEvent::NoteOn {
        channel: 1,
        note: 64,
        velocity: 90,
        duration_ms: Some(duration_ms),
    };
    let internal = |event| {
        vec![RunnerMessage::MusicalEvents {
            events: vec![event],
        }]
    };
    let midi = |event| {
        vec![RunnerMessage::MidiEvents {
            events: vec![event],
        }]
    };
    runtime
        .ingest_runner_messages(internal(note_on(500)), &mut host)
        .unwrap();
    runtime
        .ingest_runner_messages(midi(note_on(400)), &mut host)
        .unwrap();
    host.midi_messages.clear();
    let cut = MusicalEvent::NoteOff {
        channel: 1,
        note: 64,
    };
    runtime
        .ingest_runner_messages(internal(cut), &mut host)
        .unwrap();

    assert!(host.midi_messages.is_empty(), "{:?}", host.midi_messages);
    assert!(runtime.has_scheduled_midi());
}

/// A MIDI Inst on a copied internal channel strikes the note a held internal note's copy
/// sounds: the strike takes the note over, so the internal note's release leaves the MIDI Inst's
/// held note sounding.
#[test]
fn a_released_held_internal_note_leaves_a_midi_inst_note_on_its_channel() {
    let mut runtime = midi_out_runtime();
    let mut host = FakeHost::default();
    let held = MusicalEvent::NoteOn {
        channel: 1,
        note: 64,
        velocity: 90,
        duration_ms: None,
    };
    let internal = |event| {
        vec![RunnerMessage::MusicalEvents {
            events: vec![event],
        }]
    };
    let midi = |event| {
        vec![RunnerMessage::MidiEvents {
            events: vec![event],
        }]
    };
    runtime
        .ingest_runner_messages(internal(held.clone()), &mut host)
        .unwrap();
    runtime
        .ingest_runner_messages(midi(held), &mut host)
        .unwrap();
    host.midi_messages.clear();
    let release = MusicalEvent::NoteOff {
        channel: 1,
        note: 64,
    };
    runtime
        .ingest_runner_messages(internal(release), &mut host)
        .unwrap();

    assert!(host.midi_messages.is_empty(), "{:?}", host.midi_messages);
}

/// A MIDI Inst strikes the note a held internal note's copy sounds, as a sequencer restrikes a
/// key a Notes In key holds: MIDI out keeps one note per channel and pitch, so the copy ends
/// before the strike, and the key's release then adds no second note-off. Every note-on on the
/// wire has its note-off.
#[test]
fn a_midi_inst_strike_over_a_held_copy_ends_the_copy_first() {
    let mut runtime = midi_out_runtime();
    let mut host = FakeHost::default();
    let note_on = |duration_ms| MusicalEvent::NoteOn {
        channel: 1,
        note: 64,
        velocity: 90,
        duration_ms,
    };
    let internal = |event| {
        vec![RunnerMessage::MusicalEvents {
            events: vec![event],
        }]
    };
    let midi = |event| {
        vec![RunnerMessage::MidiEvents {
            events: vec![event],
        }]
    };
    runtime
        .ingest_runner_messages(internal(note_on(None)), &mut host)
        .unwrap();
    runtime
        .ingest_runner_messages(midi(note_on(Some(30))), &mut host)
        .unwrap();
    let release = MusicalEvent::NoteOff {
        channel: 1,
        note: 64,
    };
    runtime
        .ingest_runner_messages(internal(release), &mut host)
        .unwrap();

    assert_eq!(
        host.midi_messages,
        [vec![0x91, 64, 90], vec![0x81, 64, 64], vec![0x91, 64, 90]]
    );
}

/// With MIDI In and MIDI Out on different devices nothing can echo, so a key the sequence just
/// played is heard when the player hits it too.
#[test]
fn with_in_and_out_on_different_devices_a_key_the_runtime_played_is_heard() {
    let mut runtime = midi_out_runtime();
    runtime.set_config(RuntimeConfig {
        midi_echo_guard: false,
        ..runtime.config().clone()
    });
    let mut runner = SequencerRunner::default();
    let mut host = FakeHost {
        clock: Some(Instant::now()),
        ..FakeHost::default()
    };
    set_runtime_playing(&mut runtime, &mut host);
    runtime.advance(100, &mut runner, &mut host).unwrap();
    assert!(host.midi_messages.contains(&vec![0x92, 64, 90]));
    runner.keyboard.clear();

    dispatch_note(&mut runtime, &mut runner, &mut host, [0x92, 64, 90]);
    assert_eq!(runner.keyboard.len(), 1, "the player's key plays");
}

/// Every pulse sends CC 74 on channel 3; keeps the Control Changes it gets from MIDI In.
#[derive(Default)]
struct CcRunner {
    heard: Vec<HostMessage>,
}

impl CoreRunner for CcRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        if matches!(message, HostMessage::MidiControlChange { .. }) {
            self.heard.push(message);
            return Ok(Vec::new());
        }
        Ok(vec![RunnerMessage::MidiEvents {
            events: vec![MusicalEvent::Cc {
                channel: 2,
                controller: 74,
                value: 40,
            }],
        }])
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

/// A CC Octessera sent (an X/Y lane's CC 74, say) that comes straight back is its echo, so it
/// cannot move a CC In target; another controller or channel is heard.
#[test]
fn a_cc_the_runtime_sent_is_dropped_from_midi_in_for_250_ms() {
    let mut runtime = midi_out_runtime();
    let mut runner = CcRunner::default();
    let start = Instant::now();
    let mut host = FakeHost {
        clock: Some(start),
        ..FakeHost::default()
    };
    set_runtime_playing(&mut runtime, &mut host);
    host.midi_message_at.clear();
    runtime.advance(100, &mut runner, &mut host).unwrap();
    let sent_at = host
        .midi_messages
        .iter()
        .zip(&host.midi_message_at)
        .filter(|(bytes, _)| *bytes == &vec![0xB2, 74, 40])
        .filter_map(|(_, at)| *at)
        .max()
        .expect("the CC goes out stamped");
    let cc = |channel, controller| HostMessage::MidiControlChange {
        channel,
        controller,
        value: 40,
        detail: 0,
    };

    host.clock = Some(sent_at + Duration::from_millis(5));
    for message in [cc(2, 74), cc(2, 71), cc(3, 74)] {
        runtime
            .dispatch_host_message(message, &mut runner, &mut host)
            .unwrap();
    }
    assert_eq!(runner.heard, [cc(2, 71), cc(3, 74)]);

    runtime.set_config(RuntimeConfig {
        midi_echo_guard: false,
        ..runtime.config().clone()
    });
    runtime
        .dispatch_host_message(cc(2, 74), &mut runner, &mut host)
        .unwrap();
    assert_eq!(runner.heard.last(), Some(&cc(2, 74)), "no loop, no guard");
}

/// Panic's All Sound Off, Reset All Controllers and All Notes Off are sent CCs like any other, so
/// a device echoing them back cannot let the player's held Notes In keys up.
#[test]
fn panics_ccs_coming_back_are_dropped_as_its_echo() {
    let mut runtime = midi_out_runtime();
    let mut runner = CcRunner::default();
    let start = Instant::now();
    let mut host = FakeHost {
        clock: Some(start),
        ..FakeHost::default()
    };
    let cc = |controller| HostMessage::MidiControlChange {
        channel: 5,
        controller,
        value: 0,
        detail: 0,
    };

    runtime.panic(&mut host).unwrap();
    host.clock = Some(start + Duration::from_millis(5));
    for controller in [120, 121, 123] {
        runtime
            .dispatch_host_message(cc(controller), &mut runner, &mut host)
            .unwrap();
    }
    assert!(runner.heard.is_empty(), "{:?}", runner.heard);

    host.clock = Some(start + Duration::from_millis(300));
    runtime
        .dispatch_host_message(cc(123), &mut runner, &mut host)
        .unwrap();
    assert_eq!(runner.heard, [cc(123)]);
}
