use crate::{
    CoreRunner, HostAdapter, HostMessage, MusicalEvent, PlaybackRuntime, RunnerMessage,
    RuntimeAdapterError, RuntimeAudioCommand, RuntimeConfig, RuntimePlatformRequest, RuntimeStatus,
    RuntimeStatusState, RuntimeStoreResult, RuntimeTransportState, SyncSource, TimedMidiSender,
};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const DELAY: Duration = Duration::from_millis(200);
const MARKER: [u8; 1] = [0xFE];

/// A host whose MIDI goes through a real timed sender, to see the order on the wire.
struct SenderHost {
    sender: TimedMidiSender,
}

impl HostAdapter for SenderHost {
    fn handle_tempo_anchor(
        &mut self,
        _anchor: &crate::protocol::TempoAnchor,
        _at: Option<std::time::Instant>,
    ) -> Result<(), crate::protocol::RuntimeAdapterError> {
        Ok(())
    }

    fn handle_musical_event(
        &mut self,
        _event: &MusicalEvent,
        _at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn handle_platform_effect(
        &mut self,
        _request: &RuntimePlatformRequest,
    ) -> Result<Vec<crate::HostMessage>, RuntimeAdapterError> {
        Ok(Vec::new())
    }

    fn handle_audio_command(
        &mut self,
        _command: &RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn handle_midi_message(
        &mut self,
        bytes: &[u8],
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        Ok(self.sender.send(at, bytes)?)
    }

    fn flush_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(self.sender.flush()?)
    }

    fn silence_internal_audio(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(())
    }

    fn panic_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        Ok(self.sender.panic()?)
    }
}

fn sender_host() -> (SenderHost, Receiver<Vec<u8>>) {
    let (tx, rx) = mpsc::channel();
    let mut sender = TimedMidiSender::new("midi-flush-test", || {});
    sender
        .set_sink(Some(Box::new(move |bytes| {
            tx.send(bytes.to_vec()).map_err(|error| error.to_string())
        })))
        .unwrap();
    (SenderHost { sender }, rx)
}

/// What reaches the wire before the marker.
fn wire_until_marker(rx: &Receiver<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut wire = Vec::new();
    loop {
        let bytes = rx
            .recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD)
            .unwrap();
        if bytes == MARKER {
            return wire;
        }
        wire.push(bytes);
    }
}

fn status(transport: RuntimeTransportState) -> RunnerMessage {
    RunnerMessage::RuntimeStatus {
        status: RuntimeStatus {
            state: match transport {
                RuntimeTransportState::Playing => RuntimeStatusState::Running,
                RuntimeTransportState::Paused => RuntimeStatusState::Paused,
                RuntimeTransportState::Stopped => RuntimeStatusState::Idle,
            },
            transport,
            current_ppqn_pulse: 0,
            pending_resync: false,
            sync_source: SyncSource::Internal,
            message: None,
            error: None,
        },
    }
}

/// A One-Shot note sounded on Play waits in the sender for its stamp, its note-off in the
/// runtime for its length; Pause, with the note-off the runner sends for every key but a live
/// one, or Stop, before the stamp ends it rather than letting the note-on out after its
/// note-off, and nothing sounds after Stop's All Notes Off.
#[test]
fn pause_and_stop_never_send_a_waiting_one_shot_note_on_after_its_note_off() {
    for stop in [false, true] {
        let (mut host, rx) = sender_host();
        let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
        runtime.set_sequenced_output_delay(DELAY);
        let note_on = MusicalEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
            duration_ms: Some(1_000),
        };
        let played = vec![
            status(RuntimeTransportState::Playing),
            RunnerMessage::MidiEvents {
                events: vec![note_on],
            },
        ];
        runtime.ingest_runner_messages(played, &mut host).unwrap();
        let ended_by = if stop {
            MusicalEvent::Cc {
                channel: 0,
                controller: 123,
                value: 0,
            }
        } else {
            MusicalEvent::NoteOff {
                channel: 0,
                note: 60,
            }
        };
        let mut ended = vec![RunnerMessage::MidiEvents {
            events: vec![ended_by],
        }];
        ended.push(status(if stop {
            RuntimeTransportState::Stopped
        } else {
            RuntimeTransportState::Paused
        }));
        runtime.ingest_runner_messages(ended, &mut host).unwrap();
        host.sender
            .send(Some(Instant::now() + DELAY * 2), &MARKER)
            .unwrap();

        let wire = wire_until_marker(&rx);
        let notes: Vec<_> = wire
            .iter()
            .filter(|bytes| bytes.len() == 3 && bytes[0] & 0xE0 == 0x80 && bytes[1] == 60)
            .collect();
        let last_on = notes.last().is_some_and(|bytes| bytes[0] & 0xF0 == 0x90);
        assert!(!last_on, "stop {stop}: {wire:?}");
        let cc = wire.iter().position(|bytes| bytes[..] == [0xB0, 123, 0]);
        assert_eq!(cc.is_some(), stop, "{wire:?}");
        if let Some(cc) = cc {
            let after = &wire[cc + 1..];
            let on_after = after.iter().any(|bytes| bytes[0] & 0xF0 == 0x90);
            assert!(!on_after, "stop {stop}: {wire:?}");
        }
    }
}

/// Answers a MIDI Stop with the All Notes Off of its sounded channel and the stopped status.
struct StopRunner;

impl CoreRunner for StopRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        Ok(match message {
            HostMessage::MidiRealtimeStop => vec![
                RunnerMessage::MidiEvents {
                    events: vec![MusicalEvent::Cc {
                        channel: 0,
                        controller: 123,
                        value: 0,
                    }],
                },
                status(RuntimeTransportState::Stopped),
            ],
            _ => Vec::new(),
        })
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

/// A MIDI Stop stamps its All Notes Off from its arrival, ahead of now; the flush at Stop sends
/// it after the note-offs instead of dropping it with the rest of what waits.
#[test]
fn a_stamped_midi_stop_sends_its_all_notes_off() {
    let (mut host, rx) = sender_host();
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    runtime.set_sequenced_output_delay(DELAY);
    runtime
        .ingest_runner_messages(vec![status(RuntimeTransportState::Playing)], &mut host)
        .unwrap();
    runtime
        .handle_midi_realtime_bytes_with_output(
            &[0xFC],
            Some(Instant::now()),
            &mut StopRunner,
            &mut host,
        )
        .unwrap();
    host.sender
        .send(Some(Instant::now() + DELAY * 2), &MARKER)
        .unwrap();
    let wire = wire_until_marker(&rx);
    assert!(wire.contains(&vec![0xB0, 123, 0]), "{wire:?}");
}

/// Counts the pulses it is stepped through, as the runner's playing status does, and takes a
/// MIDI Start as a rewind to the top.
#[derive(Default)]
struct PulseRunner {
    pulse: u64,
}

impl CoreRunner for PulseRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        let pulses = match message {
            HostMessage::TransportPulseStep { pulses, .. } => pulses,
            HostMessage::MidiRealtimeStart => {
                self.pulse = 0;
                0
            }
            _ => return Ok(Vec::new()),
        };
        self.pulse += u64::from(pulses);
        Ok(vec![pulse_status(
            RuntimeTransportState::Playing,
            self.pulse,
        )])
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

fn pulse_status(transport: RuntimeTransportState, pulse: u64) -> RunnerMessage {
    let RunnerMessage::RuntimeStatus { mut status } = status(transport) else {
        unreachable!();
    };
    status.current_ppqn_pulse = pulse;
    RunnerMessage::RuntimeStatus { status }
}

/// The clocks of pulses played before Pause still wait in the sender for their stamps; they go
/// out ahead of the Pause, so a follower has counted every pulse Octessera played when it stops.
#[test]
fn pause_sends_every_played_clock_before_its_stop() {
    let (mut host, rx) = sender_host();
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        midi_clock_out_enabled: true,
        midi_out_enabled: true,
        ..RuntimeConfig::default()
    });
    runtime.set_sequenced_output_delay(DELAY);
    let mut runner = PulseRunner::default();
    runtime
        .ingest_runner_messages(
            vec![pulse_status(RuntimeTransportState::Playing, 0)],
            &mut host,
        )
        .unwrap();
    runtime.advance(100, &mut runner, &mut host).unwrap();
    assert!(runner.pulse > 0);
    runtime
        .ingest_runner_messages(
            vec![pulse_status(RuntimeTransportState::Paused, runner.pulse)],
            &mut host,
        )
        .unwrap();
    host.sender
        .send(Some(Instant::now() + DELAY * 2), &MARKER)
        .unwrap();

    let wire = wire_until_marker(&rx);
    let stop = wire.iter().position(|bytes| bytes[..] == [0xFC]);
    let clocks_before_stop = wire[..stop.unwrap_or(wire.len())]
        .iter()
        .filter(|bytes| bytes[..] == [0xF8])
        .count() as u64;
    assert_eq!(clocks_before_stop, 1 + runner.pulse, "{wire:?}");
    assert_eq!(stop, Some(wire.len() - 1), "{wire:?}");
}

/// A MIDI Start taken while playing goes out after the clocks of the pulses already played, so
/// a follower restarts on the same downbeat instead of counting those clocks after it.
#[test]
fn an_accepted_midi_start_while_playing_follows_every_played_clock() {
    let (mut host, rx) = sender_host();
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        midi_clock_out_enabled: true,
        midi_out_enabled: true,
        ..RuntimeConfig::default()
    });
    runtime.set_sequenced_output_delay(DELAY);
    let mut runner = PulseRunner::default();
    runtime
        .ingest_runner_messages(
            vec![pulse_status(RuntimeTransportState::Playing, 0)],
            &mut host,
        )
        .unwrap();
    for (stamped, play) in [(true, 1), (false, 0)] {
        runtime.advance(100, &mut runner, &mut host).unwrap();
        let played = runner.pulse as usize;
        assert!(played > 0);
        std::thread::sleep(PAST_ECHO);
        let received_at = stamped.then(Instant::now);
        runtime
            .handle_midi_realtime_bytes_with_output(&[0xFA], received_at, &mut runner, &mut host)
            .unwrap();
        host.sender
            .send(Some(Instant::now() + DELAY * 2), &MARKER)
            .unwrap();
        let wire = wire_until_marker(&rx);
        let tail = wire.len().saturating_sub(2);
        assert_eq!(wire[tail..], [vec![0xFA], vec![0xF8]], "{wire:?}");
        let mut clocks = vec![vec![0xFA]; play];
        clocks.extend(vec![vec![0xF8]; play + played]);
        assert_eq!(wire[..tail], clocks, "{wire:?}");
    }
}

/// An external Start comes this long after Octessera's own Start went on the wire (its stamp
/// waits out the output delay), past the window in which it would be taken for its echo.
const PAST_ECHO: Duration = Duration::from_millis(DELAY.as_millis() as u64 + 300);

/// A device that echoes MIDI back sends Octessera's own Start back in; taken as a real Start it
/// would rewind and send Start again, and every echo would restart the song once more. A Start can
/// come back through a chain of devices too, so this guard holds even with differently named In
/// and Out.
#[test]
fn an_echoed_midi_start_neither_rewinds_nor_sends_start_again() {
    let (mut host, rx) = sender_host();
    let mut runtime = PlaybackRuntime::new(RuntimeConfig {
        midi_out_enabled: true,
        midi_echo_guard: false,
        ..RuntimeConfig::default()
    });
    runtime.set_sequenced_output_delay(DELAY);
    let mut runner = PulseRunner::default();
    runtime
        .ingest_runner_messages(
            vec![pulse_status(RuntimeTransportState::Playing, 0)],
            &mut host,
        )
        .unwrap();
    let before = Instant::now();
    runtime.advance(100, &mut runner, &mut host).unwrap();
    let played = runner.pulse;
    assert!(played > 0);

    let echo = wire_until_start(&rx);
    let received_at = before + DELAY + Duration::from_millis(10);
    runtime
        .handle_midi_realtime_bytes_with_output(&echo, Some(received_at), &mut runner, &mut host)
        .unwrap();
    host.sender
        .send(Some(Instant::now() + DELAY * 2), &MARKER)
        .unwrap();

    assert_eq!(runner.pulse, played, "the echo did not rewind");
    assert!(wire_until_marker(&rx).is_empty(), "no second Start");
}

/// Waits for Octessera's Start on the wire, as a device that echoes it receives it.
fn wire_until_start(rx: &Receiver<Vec<u8>>) -> Vec<u8> {
    loop {
        let bytes = rx
            .recv_timeout(crate::test_hang_guard::TEST_HANG_GUARD)
            .unwrap();
        if bytes == [0xFA] {
            return bytes;
        }
    }
}
