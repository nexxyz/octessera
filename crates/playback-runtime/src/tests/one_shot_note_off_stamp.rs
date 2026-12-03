//! A runner note-off that reaches a One-Shot MIDI note before its Gate ends, but is stamped later
//! than that, as a swung note-off is, still ends the note at its Gate.

use crate::tests::support::FakeHost;
use crate::{
    CoreRunner, HostMessage, MusicalEvent, PlaybackRuntime, RunnerMessage, RuntimeConfig,
    RuntimeStatus, RuntimeStatusState, RuntimeStoreResult, RuntimeTransportState, SyncSource,
};
use std::time::{Duration, Instant};

const GATE_MS: u32 = 100;

fn status(transport: RuntimeTransportState, pulse: u64) -> RunnerMessage {
    RunnerMessage::RuntimeStatus {
        status: RuntimeStatus {
            state: RuntimeStatusState::Running,
            transport,
            current_ppqn_pulse: pulse,
            pending_resync: false,
            sync_source: SyncSource::Internal,
            message: None,
            error: None,
        },
    }
}

/// A One-Shot MIDI note with a 100 ms Gate on pulse 1, and on pulse 5, 83.3 ms later at 120 BPM,
/// its note-off swung 20 ms later, past the Gate's end.
struct SwungOffRunner {
    pulse: u64,
}

impl CoreRunner for SwungOffRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        let HostMessage::TransportPulseStep { pulses, .. } = message else {
            return Ok(Vec::new());
        };
        self.pulse += u64::from(pulses);
        let mut out = Vec::new();
        match self.pulse {
            1 => out.push(RunnerMessage::MidiEvents {
                events: vec![MusicalEvent::NoteOn {
                    channel: 2,
                    note: 62,
                    velocity: 90,
                    duration_ms: Some(GATE_MS),
                }],
            }),
            5 => {
                out.push(RunnerMessage::SequencedOffset { nanos: 20_000_000 });
                out.push(RunnerMessage::MidiEvents {
                    events: vec![MusicalEvent::NoteOff {
                        channel: 2,
                        note: 62,
                    }],
                });
            }
            _ => {}
        }
        out.push(status(RuntimeTransportState::Playing, self.pulse));
        Ok(out)
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

#[test]
fn a_one_shot_midi_note_cut_by_a_later_stamped_note_off_ends_at_its_gate() {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: true,
        midi_out_internal_channels: 0,
    });
    let mut host = FakeHost {
        clock: Some(Instant::now()),
        ..FakeHost::default()
    };
    for transport in [
        RuntimeTransportState::Stopped,
        RuntimeTransportState::Playing,
    ] {
        runtime
            .ingest_runner_messages(vec![status(transport, 0)], &mut host)
            .unwrap();
    }
    let mut runner = SwungOffRunner { pulse: 0 };
    for _ in 0..250 {
        runtime
            .advance_duration(Duration::from_millis(1), &mut runner, &mut host)
            .unwrap();
    }
    let stamps = |status: u8| {
        let messages = host.midi_messages.iter().zip(&host.midi_message_at);
        messages
            .filter(|(bytes, _)| bytes.starts_with(&[status, 62]))
            .map(|(_, at)| at.unwrap())
            .collect::<Vec<_>>()
    };
    let (ons, offs) = (stamps(0x92), stamps(0x82));
    assert_eq!((ons.len(), offs.len()), (1, 1), "{ons:?} {offs:?}");
    assert_eq!(offs[0] - ons[0], Duration::from_millis(u64::from(GATE_MS)));
}
