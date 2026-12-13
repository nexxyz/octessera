//! A runner note-off or new note-on of a key that reaches a One-Shot MIDI note before its Gate
//! ends, but is stamped later than that, as a swung one is, still ends the note at its Gate,
//! whether the note-on was stamped or went out at once, and its note-off leaves before a new
//! note-on of the key even when the runtime runs late.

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

/// How the note starts, what cuts it and how late the runtime runs after the cut.
#[derive(Clone, Copy)]
struct Case {
    /// Whether the note-on is sequenced on pulse 1, or else sent at once, unstamped, just after
    /// playing starts.
    sequenced_on: bool,
    /// Whether a new note-on of the key cuts it, or else a note-off.
    cut_by_note_on: bool,
    /// How far the cut is swung past its pulse, which comes before the Gate ends: pulse 5
    /// (104.2 ms) after a sequenced note-on, pulse 4 (83.3 ms) after an unstamped one.
    swing: Duration,
    /// How long the runtime's loop stalls right after the cut.
    stall: Duration,
}

impl Case {
    fn cut_pulse(self) -> u64 {
        if self.sequenced_on {
            5
        } else {
            4
        }
    }
}

/// The note-on on pulse 1 unless it went out at once, and the swung cut on its pulse.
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
        let case = self.case;
        let mut out = Vec::new();
        if self.pulse == 1 && case.sequenced_on {
            out.push(note_on());
        } else if self.pulse == case.cut_pulse() {
            out.push(RunnerMessage::SequencedOffset {
                nanos: case.swing.as_nanos() as u64,
            });
            out.push(if case.cut_by_note_on {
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

/// When the key's note-ons and note-offs leave the wire, in order, each at its stamp, or with
/// none when the host got it.
fn wire(case: Case) -> (Vec<Instant>, Vec<Instant>) {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: true,
        midi_out_internal_channels: 0,
        midi_echo_guard: true,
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
    let mut stalled = false;
    for _ in 0..250 {
        let step = if runner.pulse == case.cut_pulse() && !stalled {
            stalled = true;
            case.stall.max(MS)
        } else {
            MS
        };
        host.clock = host.clock.map(|now| now + step);
        runtime
            .advance_duration(step, &mut runner, &mut host)
            .unwrap();
        left.resize(host.midi_messages.len(), host.clock.unwrap());
    }
    // The wire's order: by when each leaves, then, as the sender keeps it, by hand-over.
    let mut on_wire = host
        .midi_messages
        .iter()
        .zip(&host.midi_message_at)
        .zip(&left)
        .enumerate()
        .filter(|(_, ((bytes, _), _))| bytes[1..].starts_with(&[62]))
        .map(|(handed, ((bytes, at), left))| {
            (at.map_or(*left, |at| at.max(*left)), handed, bytes[0])
        })
        .collect::<Vec<_>>();
    on_wire.sort();
    let notes = 1 + usize::from(case.cut_by_note_on);
    let statuses = on_wire.iter().map(|(_, _, status)| *status);
    assert!(
        statuses.eq([0x92, 0x82].repeat(notes)),
        "each note-off leaves after its note-on and before the next: {on_wire:?}"
    );
    let times = |status: u8| {
        on_wire
            .iter()
            .filter(|(_, _, sent)| *sent == status)
            .map(|(at, _, _)| *at)
            .collect::<Vec<_>>()
    };
    (times(0x92), times(0x82))
}

/// How long the first note sounds on the wire.
fn wire_gate(case: Case) -> Duration {
    let (ons, offs) = wire(case);
    offs[0] - ons[0]
}

fn unstamped(cut_by_note_on: bool, swing_micros: u64) -> Case {
    Case {
        sequenced_on: false,
        cut_by_note_on,
        swing: Duration::from_micros(swing_micros),
        stall: Duration::ZERO,
    }
}

#[test]
fn a_one_shot_midi_note_cut_by_a_later_stamped_note_off_ends_at_its_gate() {
    let case = Case {
        sequenced_on: true,
        cut_by_note_on: false,
        swing: Duration::from_millis(20),
        stall: Duration::ZERO,
    };
    assert_eq!(wire_gate(case), GATE);
}

#[test]
fn an_unstamped_one_shot_midi_note_cut_by_a_later_stamped_note_off_ends_at_its_gate() {
    let gate = wire_gate(unstamped(false, 25_000));
    assert!(gate.abs_diff(GATE) <= MS, "{gate:?}");
}

#[test]
fn an_unstamped_one_shot_midi_note_struck_again_later_stamped_ends_at_its_gate() {
    let gate = wire_gate(unstamped(true, 25_000));
    assert!(gate.abs_diff(GATE) <= MS, "{gate:?}");
}

/// The cut is stamped 104 ms after the unstamped note-on, within the 8 ms output delay of its
/// Gate's end.
#[test]
fn an_unstamped_one_shot_midi_note_cut_just_after_its_gate_ends_at_its_gate() {
    let gate = wire_gate(unstamped(false, 12_667));
    assert!(gate.abs_diff(GATE) <= MS, "{gate:?}");
}

/// The runtime stalls 36 ms right after the swung restrike reaches it, so it runs again only
/// after the old note's Gate and the restrike's stamp: the old note's note-off still leaves
/// before the restrike's note-on.
#[test]
fn an_unstamped_one_shot_midi_note_struck_again_before_a_stall_ends_before_the_new_note() {
    let case = Case {
        stall: Duration::from_millis(36),
        ..unstamped(true, 25_000)
    };
    let (ons, offs) = wire(case);
    let gate = offs[0] - ons[0];
    assert!(gate.abs_diff(GATE) <= MS, "{gate:?}");
}
