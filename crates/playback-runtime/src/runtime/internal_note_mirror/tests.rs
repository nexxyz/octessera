use crate::protocol::{PadEvent, PadHit};
use crate::tests::support::FakeHost;
use crate::{
    CoreRunner, HostMessage, MusicalEvent, PlaybackRuntime, RunnerMessage, RuntimeConfig,
    RuntimeStatus, RuntimeStatusState, RuntimeStoreResult, RuntimeTransportState, SyncSource,
};
use std::time::{Duration, Instant};

const HIT: PadEvent = PadEvent::Hit(PadHit {
    instrument_slot: 2,
    voice: 0,
    pad: 5,
    pitch_cents: 0,
    velocity: 100,
    length_ms: None,
    midi_note: 38,
});

/// Plays, one pulse at a time, the messages its script holds for each pulse.
struct ScriptRunner {
    pulse: u64,
    script: Vec<(u64, RunnerMessage)>,
}

impl CoreRunner for ScriptRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        let HostMessage::TransportPulseStep { pulses, .. } = message else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for _ in 0..pulses {
            self.pulse += 1;
            let due = self.script.iter().filter(|(pulse, _)| *pulse == self.pulse);
            out.extend(due.map(|(_, message)| message.clone()));
        }
        out.push(status(self.pulse));
        Ok(out)
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

fn status(pulse: u64) -> RunnerMessage {
    RunnerMessage::RuntimeStatus {
        status: RuntimeStatus {
            state: RuntimeStatusState::Running,
            transport: RuntimeTransportState::Playing,
            current_ppqn_pulse: pulse,
            pending_resync: false,
            sync_source: SyncSource::Internal,
            message: None,
            error: None,
        },
    }
}

/// A runtime at 120 BPM copying every internal instrument to MIDI out, started at the host's
/// clock.
fn copying() -> (PlaybackRuntime, FakeHost, Instant) {
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        bpm: 120.0,
        sync_source: SyncSource::Internal,
        midi_clock_out_enabled: false,
        midi_out_enabled: true,
        midi_out_internal_channels: u16::MAX,
        midi_echo_guard: true,
    });
    let origin = Instant::now();
    let mut host = FakeHost {
        clock: Some(origin),
        ..FakeHost::default()
    };
    let mut stopped = status(0);
    if let RunnerMessage::RuntimeStatus { status } = &mut stopped {
        status.transport = RuntimeTransportState::Stopped;
    }
    runtime
        .ingest_runner_messages(vec![stopped], &mut host)
        .unwrap();
    runtime
        .ingest_runner_messages(vec![status(0)], &mut host)
        .unwrap();
    (runtime, host, origin)
}

fn advance(
    runtime: &mut PlaybackRuntime,
    runner: &mut ScriptRunner,
    host: &mut FakeHost,
    by: Duration,
) {
    host.clock = host.clock.map(|now| now + by);
    runtime.advance_duration(by, runner, host).unwrap();
}

/// When the MIDI message `bytes` went out: its stamp, or the host's clock when it has none.
fn sent_at(host: &FakeHost, bytes: &[u8], unstamped: Instant) -> Vec<Instant> {
    let messages = host.midi_messages.iter().zip(&host.midi_message_at);
    messages
        .filter(|(sent, _)| sent.as_slice() == bytes)
        .map(|(_, at)| at.unwrap_or(unstamped))
        .collect()
}

/// A stall whose catch-up sends a Drum hit's MIDI copy after the copy before it already ended:
/// the new copy sounds no earlier than that note-off, which would otherwise cut it as it starts.
#[test]
fn a_tile_hits_midi_copy_never_sounds_before_its_keys_latest_note_off() {
    let (mut runtime, mut host, _) = copying();
    let hits = RunnerMessage::PadEvents { events: vec![HIT] };
    let mut runner = ScriptRunner {
        pulse: 0,
        script: vec![(1, hits.clone()), (4, hits)],
    };
    advance(
        &mut runtime,
        &mut runner,
        &mut host,
        Duration::from_micros(20_834),
    );
    advance(
        &mut runtime,
        &mut runner,
        &mut host,
        Duration::from_micros(100_200),
    );

    let now = host.clock.unwrap();
    let ons = sent_at(&host, &[0x92, 38, 100], now);
    let offs = sent_at(&host, &[0x82, 38, 64], now);
    assert_eq!((ons.len(), offs.len()), (2, 1));
    assert!(
        ons[1] >= offs[0],
        "on {:?} before off {:?}",
        ons[1],
        offs[0]
    );
}

/// A live MIDI Inst. One-Shot on the channel and pitch of a held note's MIDI copy that still
/// waits for its stamp sounds no earlier than the copy, so its scheduled end cannot silence the
/// later Hold.
#[test]
fn a_live_midi_note_never_sounds_before_a_waiting_copy_of_its_key() {
    let (mut runtime, mut host, _) = copying();
    let note = |velocity, duration_ms| MusicalEvent::NoteOn {
        channel: 1,
        note: 60,
        velocity,
        duration_ms,
    };
    let held = RunnerMessage::MusicalEvents {
        events: vec![note(100, None)],
    };
    let mut runner = ScriptRunner {
        pulse: 0,
        script: vec![(1, held)],
    };
    advance(
        &mut runtime,
        &mut runner,
        &mut host,
        Duration::from_micros(20_834),
    );
    let live = RunnerMessage::MidiEvents {
        events: vec![note(90, Some(50))],
    };
    runtime
        .ingest_runner_messages(vec![live], &mut host)
        .unwrap();

    let now = host.clock.unwrap();
    let copy = sent_at(&host, &[0x91, 60, 100], now);
    let one_shot = sent_at(&host, &[0x91, 60, 90], now);
    assert_eq!((copy.len(), one_shot.len()), (1, 1));
    assert!(copy[0] > now, "the copy {:?} does not wait", copy[0]);
    assert!(
        one_shot[0] >= copy[0],
        "One-Shot {:?} before the copy {:?}",
        one_shot[0],
        copy[0]
    );
}

/// A slot muted just after its held note's MIDI copy went out ahead of its pulse: the copy's
/// note-off sounds no earlier than the copy, so it cannot leave the copy sounding.
#[test]
fn a_held_copy_ended_by_a_mute_ends_no_earlier_than_it_starts() {
    let (mut runtime, mut host, _) = copying();
    let note = MusicalEvent::NoteOn {
        channel: 1,
        note: 60,
        velocity: 100,
        duration_ms: None,
    };
    let mut runner = ScriptRunner {
        pulse: 0,
        script: vec![(1, RunnerMessage::MusicalEvents { events: vec![note] })],
    };
    advance(
        &mut runtime,
        &mut runner,
        &mut host,
        Duration::from_micros(20_834),
    );
    let muted = RuntimeConfig {
        midi_out_internal_channels: !(1 << 1),
        midi_echo_guard: true,
        ..runtime.config().clone()
    };
    runtime
        .ingest_runner_messages(
            vec![RunnerMessage::RuntimeConfigChanged { config: muted }],
            &mut host,
        )
        .unwrap();

    let now = host.clock.unwrap();
    let on = sent_at(&host, &[0x91, 60, 100], now);
    let off = sent_at(&host, &[0x81, 60, 64], now);
    assert_eq!((on.len(), off.len()), (1, 1));
    assert!(off[0] >= on[0], "off {:?} before on {:?}", off[0], on[0]);
}

/// Send MIDI All copies an internal slot's bend as the share of its Bend Range, 14 bits with 8192
/// the center, the way a keyboard's bend passes through.
#[test]
fn an_internal_slots_bend_is_copied_as_a_standard_pitch_bend() {
    let (mut runtime, mut host, _) = copying();
    let position = 12288_u16;
    let cc = |controller, value| MusicalEvent::Cc {
        channel: 2,
        controller,
        value,
    };
    let events = RunnerMessage::MusicalEvents {
        events: vec![
            cc(realtime_engine::synth::BEND_MSB, 77),
            cc(realtime_engine::synth::BEND_LSB, 5),
            cc(
                realtime_engine::synth::MIRROR_BEND_MSB,
                (position >> 7) as u8,
            ),
            cc(
                realtime_engine::synth::MIRROR_BEND_LSB,
                (position & 0x7F) as u8,
            ),
        ],
    };
    runtime
        .ingest_runner_messages(vec![events], &mut host)
        .unwrap();
    let engine_controllers = host
        .musical_events
        .iter()
        .map(|event| match event {
            MusicalEvent::Cc { controller, .. } => *controller,
            other => panic!("unexpected engine event {other:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(
        engine_controllers,
        vec![
            realtime_engine::synth::BEND_MSB,
            realtime_engine::synth::BEND_LSB
        ]
    );
    let bends = host
        .midi_messages
        .iter()
        .filter(|bytes| bytes[0] == 0xE2)
        .collect::<Vec<_>>();
    assert_eq!(bends.len(), 1);
    let sent = u16::from(bends[0][2]) << 7 | u16::from(bends[0][1]);
    assert_eq!(
        sent, 12288,
        "the normalized share, whatever the engine span"
    );
}

fn bend_share(position: u16) -> RunnerMessage {
    let cc = |controller, value| MusicalEvent::Cc {
        channel: 2,
        controller,
        value,
    };
    RunnerMessage::MusicalEvents {
        events: vec![
            cc(
                realtime_engine::synth::MIRROR_BEND_MSB,
                (position >> 7) as u8,
            ),
            cc(
                realtime_engine::synth::MIRROR_BEND_LSB,
                (position & 0x7F) as u8,
            ),
        ],
    }
}

fn pitch_bends(host: &FakeHost) -> Vec<u16> {
    host.midi_messages
        .iter()
        .filter(|bytes| bytes[0] == 0xE2)
        .map(|bytes| u16::from(bytes[2]) << 7 | u16::from(bytes[1]))
        .collect()
}

fn config_with(runtime: &PlaybackRuntime, channels: u16) -> RunnerMessage {
    RunnerMessage::RuntimeConfigChanged {
        config: RuntimeConfig {
            midi_out_internal_channels: channels,
            ..runtime.config().clone()
        },
    }
}

#[test]
fn muting_a_bent_slot_leaves_midi_out_at_center_and_unmuting_catches_up_to_its_bend() {
    let (mut runtime, mut host, _) = copying();
    runtime
        .ingest_runner_messages(vec![bend_share(12288)], &mut host)
        .unwrap();
    assert_eq!(pitch_bends(&host), vec![12288]);
    runtime
        .ingest_runner_messages(vec![config_with(&runtime, !(1 << 2))], &mut host)
        .unwrap();
    assert_eq!(pitch_bends(&host), vec![12288, 8192]);
    runtime
        .ingest_runner_messages(vec![bend_share(14000)], &mut host)
        .unwrap();
    assert_eq!(
        pitch_bends(&host).len(),
        2,
        "a muted slot's bend stays home"
    );
    runtime
        .ingest_runner_messages(vec![config_with(&runtime, u16::MAX)], &mut host)
        .unwrap();
    assert_eq!(pitch_bends(&host), vec![12288, 8192, 14000]);
}

#[test]
fn a_slot_bent_while_nothing_was_copied_is_sent_its_bend_when_copying_starts() {
    let (mut runtime, mut host, _) = copying();
    runtime
        .ingest_runner_messages(vec![config_with(&runtime, 0)], &mut host)
        .unwrap();
    runtime
        .ingest_runner_messages(vec![bend_share(4000)], &mut host)
        .unwrap();
    assert!(pitch_bends(&host).is_empty());
    runtime
        .ingest_runner_messages(vec![config_with(&runtime, u16::MAX)], &mut host)
        .unwrap();
    assert_eq!(pitch_bends(&host), vec![4000]);
}

#[test]
fn a_bend_lane_batch_with_copying_off_reaches_the_engine_and_is_sent_when_copying_starts() {
    let (mut runtime, mut host, _) = copying();
    runtime
        .ingest_runner_messages(
            vec![RunnerMessage::RuntimeConfigChanged {
                config: RuntimeConfig {
                    midi_out_enabled: false,
                    ..runtime.config().clone()
                },
            }],
            &mut host,
        )
        .unwrap();
    let cc = |controller, value| MusicalEvent::Cc {
        channel: 2,
        controller,
        value,
    };
    let events = vec![
        cc(realtime_engine::synth::BEND_MSB, 77),
        cc(realtime_engine::synth::BEND_LSB, 5),
        cc(realtime_engine::synth::MIRROR_BEND_MSB, 96),
        cc(realtime_engine::synth::MIRROR_BEND_LSB, 0),
    ];
    runtime
        .ingest_runner_messages(vec![RunnerMessage::MusicalEvents { events }], &mut host)
        .unwrap();
    assert_eq!(host.musical_events.len(), 2);
    assert!(pitch_bends(&host).is_empty());
    runtime
        .ingest_runner_messages(
            vec![RunnerMessage::RuntimeConfigChanged {
                config: RuntimeConfig {
                    midi_out_enabled: true,
                    ..runtime.config().clone()
                },
            }],
            &mut host,
        )
        .unwrap();
    assert_eq!(pitch_bends(&host), vec![12288]);
}

#[test]
fn a_controller_number_above_127_is_never_sent_as_a_plain_cc() {
    let (mut runtime, mut host, _) = copying();
    let cc = |controller| MusicalEvent::Cc {
        channel: 2,
        controller,
        value: 9,
    };
    let events = RunnerMessage::MidiEvents {
        events: vec![cc(127), cc(140), cc(255)],
    };
    runtime
        .ingest_runner_messages(vec![events], &mut host)
        .unwrap();
    let sent = host.midi_messages.iter().filter(|bytes| bytes[0] == 0xB2);
    assert_eq!(sent.collect::<Vec<_>>(), vec![&vec![0xB2, 127, 9]]);
}

/// Internal instruments' CC 74, CC 71 and bend reach MIDI out only where Send MIDI copies their
/// notes, like the notes themselves.
#[test]
fn an_internal_slots_controls_follow_send_midi_like_its_notes() {
    let send = |channels: u16| {
        let (mut runtime, mut host, _) = copying();
        runtime.config.midi_out_internal_channels = channels;
        let cc = |controller, value| MusicalEvent::Cc {
            channel: 2,
            controller,
            value,
        };
        let events = RunnerMessage::MusicalEvents {
            events: vec![cc(74, 90), cc(71, 20), cc(133, 80), cc(134, 0), cc(135, 0)],
        };
        runtime
            .ingest_runner_messages(vec![events], &mut host)
            .unwrap();
        host.midi_messages
            .iter()
            .filter(|bytes| matches!(bytes[0], 0xB2 | 0xE2))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(send(0).is_empty(), "Send MIDI at MIDI copies no controls");
    let all = send(u16::MAX);
    assert!(all.contains(&vec![0xB2, 74, 90]) && all.contains(&vec![0xB2, 71, 20]));
    assert!(all.iter().any(|bytes| bytes[0] == 0xE2));
    assert!(
        !all.contains(&vec![0xB2, 121, 0]) && !all.iter().any(|bytes| bytes[1] == 127),
        "the engine's forget-filter message is never Reset All Controllers: {all:?}"
    );
}

/// A note-on at velocity 0 is its note's note-off for the engine, on MIDI out and among the notes
/// still down, so the note-off after it ends nothing more: as an internal note, and a MIDI Inst.'s.
#[test]
fn a_note_on_at_velocity_0_ends_its_note_everywhere() {
    let on = |velocity| MusicalEvent::NoteOn {
        channel: 1,
        note: 60,
        velocity,
        duration_ms: None,
    };
    let off = MusicalEvent::NoteOff {
        channel: 1,
        note: 60,
    };
    let events = vec![on(100), on(0), off.clone()];
    let internal = RunnerMessage::MusicalEvents {
        events: events.clone(),
    };
    for (message, heard) in [
        (internal, vec![on(100), off]),
        (RunnerMessage::MidiEvents { events }, vec![]),
    ] {
        let (mut runtime, mut host, _) = copying();
        runtime
            .ingest_runner_messages(vec![message], &mut host)
            .unwrap();
        assert_eq!(host.musical_events, heard);
        host.midi_messages.retain(|bytes| bytes[0] & 0x0F == 1);
        assert_eq!(host.midi_messages, [[0x91, 60, 100], [0x81, 60, 64]]);
    }
}
