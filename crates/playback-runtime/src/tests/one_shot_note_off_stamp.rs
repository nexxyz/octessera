//! A runner note-off or new note-on of a key that reaches a One-Shot MIDI note before its Gate
//! ends, but is stamped later than that, as a swung one is, still ends the note at its Gate,
//! whether the note-on was stamped or went out at once.

use crate::tests::support::FakeHost;
use crate::{
    CoreRunner, HostMessage, MusicalEvent, PlaybackRuntime, RunnerMessage, RuntimeConfig,
    RuntimeStatus, RuntimeStatusState, RuntimeStoreResult, RuntimeTransportState, SyncSource,
};
use std::time::{Duration, Instant};

const GATE: Duration = Duration::from_millis(100);
const MS: Duration = Duration::from_millis(1);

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

fn note_on() -> RunnerMessage {
    RunnerMessage::MidiEvents {
        events: vec![MusicalEvent::NoteOn {
            channel: 2,
            note: 62,
            velocity: 90,
            duration_ms: Some(GATE.as_millis() as u32),
        }],
    }
}

/// How the note starts and what cuts it.
#[derive(Clone, Copy)]
struct Case {
    /// Whether the note-on is sequenced on pulse 1, or else sent at once, unstamped, just after
    /// playing starts.
    sequenced_on: bool,
    /// Whether a new note-on of the key cuts it, or else a note-off.
    cut_by_note_on: bool,
}

/// The note-on on pulse 1 unless it went out at once, and before its 100 ms Gate ends, on
/// pulse 5, or pulse 4 after an unstamped note-on, the cut, swung 20 or 25 ms later, past the
/// Gate's end.
struct SwungCutRunner {
    pulse: u64,
    case: Case,
}

impl CoreRunner for SwungCutRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        let HostMessage::TransportPulseStep { pulses, .. } = message else {
            return Ok(Vec::new());
        };
        self.pulse += u64::from(pulses);
        let Case {
            sequenced_on,
            cut_by_note_on,
        } = self.case;
        let mut out = Vec::new();
        match self.pulse {
            1 if sequenced_on => out.push(note_on()),
            pulse if pulse == 5 - u64::from(!sequenced_on) => {
                let swing_ms = if sequenced_on { 20 } else { 25 };
                out.push(RunnerMessage::SequencedOffset {
                    nanos: swing_ms * 1_000_000,
                });
                out.push(if cut_by_note_on {
                    note_on()
                } else {
                    RunnerMessage::MidiEvents {
                        events: vec![MusicalEvent::NoteOff {
                            channel: 2,
                            note: 62,
                        }],
                    }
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

/// How long the first note sounds on the wire, each message leaving at its stamp, or with none
/// when the host got it.
fn wire_gate(case: Case) -> Duration {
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
    let mut ingested = vec![
        vec![status(RuntimeTransportState::Stopped, 0)],
        vec![status(RuntimeTransportState::Playing, 0)],
    ];
    if !case.sequenced_on {
        ingested.push(vec![note_on()]);
    }
    for messages in ingested {
        runtime.ingest_runner_messages(messages, &mut host).unwrap();
    }
    let mut left = vec![host.clock.unwrap(); host.midi_messages.len()];
    let mut runner = SwungCutRunner { pulse: 0, case };
    for _ in 0..250 {
        host.clock = host.clock.map(|now| now + MS);
        runtime
            .advance_duration(MS, &mut runner, &mut host)
            .unwrap();
        left.resize(host.midi_messages.len(), host.clock.unwrap());
    }
    let wire = |status: u8| {
        let messages = host.midi_messages.iter().zip(&host.midi_message_at);
        let mut times = messages
            .zip(&left)
            .filter(|((bytes, _), _)| bytes.starts_with(&[status, 62]))
            .map(|((_, at), handed)| at.map_or(*handed, |at| at.max(*handed)))
            .collect::<Vec<_>>();
        times.sort();
        times
    };
    let (ons, offs) = (wire(0x92), wire(0x82));
    let notes = 1 + usize::from(case.cut_by_note_on);
    assert_eq!((ons.len(), offs.len()), (notes, notes), "{ons:?} {offs:?}");
    offs[0] - ons[0]
}

#[test]
fn a_one_shot_midi_note_cut_by_a_later_stamped_note_off_ends_at_its_gate() {
    let case = Case {
        sequenced_on: true,
        cut_by_note_on: false,
    };
    assert_eq!(wire_gate(case), GATE);
}

#[test]
fn an_unstamped_one_shot_midi_note_cut_by_a_later_stamped_note_off_ends_at_its_gate() {
    let case = Case {
        sequenced_on: false,
        cut_by_note_on: false,
    };
    let gate = wire_gate(case);
    assert!(gate.abs_diff(GATE) <= MS, "{gate:?}");
}

#[test]
fn an_unstamped_one_shot_midi_note_struck_again_later_stamped_ends_at_its_gate() {
    let case = Case {
        sequenced_on: false,
        cut_by_note_on: true,
    };
    let gate = wire_gate(case);
    assert!(gate.abs_diff(GATE) <= MS, "{gate:?}");
}
