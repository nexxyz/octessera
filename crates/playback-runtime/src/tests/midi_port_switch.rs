//! A One-Shot MIDI note's Gate note-off still waiting when MIDI Out moves to another port (a MIDI
//! Out pick, or the runner's cue that USB MIDI or the USB role moves) leaves at once, to the port
//! its note went to, instead of later to the new one; a device setting that moves no MIDI port
//! leaves it waiting.

use crate::tests::support::FakeHost;
use crate::{
    MusicalEvent, PlaybackRuntime, RunnerMessage, RuntimeConfig, RuntimePlatformEffect,
    RuntimeStatus, RuntimeStatusState, RuntimeTransportState, SyncSource,
};
use std::time::Instant;

fn playing() -> RunnerMessage {
    RunnerMessage::RuntimeStatus {
        status: RuntimeStatus {
            state: RuntimeStatusState::Running,
            transport: RuntimeTransportState::Playing,
            current_ppqn_pulse: 0,
            pending_resync: false,
            sync_source: SyncSource::Internal,
            message: None,
            error: None,
        },
    }
}

fn gated_note_off_after(message: RunnerMessage) -> (Vec<Vec<u8>>, bool) {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        midi_out_enabled: true,
        ..RuntimeConfig::default()
    });
    let mut host = FakeHost {
        clock: Some(Instant::now()),
        ..FakeHost::default()
    };
    let note_on = RunnerMessage::MidiEvents {
        events: vec![MusicalEvent::NoteOn {
            channel: 2,
            note: 62,
            velocity: 90,
            duration_ms: Some(500),
        }],
    };
    runtime
        .ingest_runner_messages(vec![playing(), note_on], &mut host)
        .unwrap();
    assert!(runtime.has_scheduled_midi(), "the Gate holds the note-off");
    host.midi_messages.clear();
    runtime
        .ingest_runner_messages(vec![message], &mut host)
        .unwrap();
    (host.midi_messages, runtime.has_scheduled_midi())
}

fn effect(effect: RuntimePlatformEffect) -> RunnerMessage {
    RunnerMessage::PlatformEffects {
        effects: vec![effect],
    }
}

#[test]
fn a_midi_out_pick_sends_a_waiting_gate_note_off_first() {
    let (sent, waiting) = gated_note_off_after(effect(RuntimePlatformEffect::MidiSelectOutput {
        id: Some("out-2".into()),
    }));
    assert_eq!(sent, vec![vec![0x82, 62, 64]]);
    assert!(!waiting);
}

#[test]
fn a_usb_midi_move_sends_a_waiting_gate_note_off_first() {
    let (sent, waiting) = gated_note_off_after(RunnerMessage::SendWaitingMidiNoteOffs);
    assert_eq!(sent, vec![vec![0x82, 62, 64]]);
    assert!(!waiting);
}

#[test]
fn a_device_setting_that_moves_no_midi_port_leaves_the_gate_waiting() {
    let (sent, waiting) = gated_note_off_after(effect(RuntimePlatformEffect::ApplyDeviceConfig {
        payload: serde_json::json!({}),
    }));
    assert!(sent.is_empty(), "{sent:?}");
    assert!(waiting);
}
