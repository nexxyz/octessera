use super::*;

struct RetriggerRunner {
    pulse: u64,
}

impl CoreRunner for RetriggerRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        let HostMessage::TransportPulseStep { pulses, .. } = message else {
            return Ok(Vec::new());
        };
        self.pulse += u64::from(pulses);
        let events = if matches!(self.pulse, 1 | 3) {
            vec![MusicalEvent::NoteOn {
                channel: 2,
                note: 62,
                velocity: 90,
                duration_ms: Some(100),
            }]
        } else {
            Vec::new()
        };
        Ok(vec![
            RunnerMessage::MidiEvents { events },
            status(RuntimeTransportState::Playing, self.pulse),
        ])
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

#[test]
fn retriggered_midi_note_ends_the_held_one_first_and_keeps_only_its_own_note_off() {
    let (mut runtime, mut host, origin) = started(true);
    host.midi_messages.clear();
    host.midi_message_at.clear();
    let mut runner = RetriggerRunner { pulse: 0 };
    for _ in 0..250 {
        runtime
            .advance_duration(Duration::from_millis(1), &mut runner, &mut host)
            .unwrap();
    }

    let first = origin + pulse_offset(1);
    let retrigger = origin + pulse_offset(3);
    let note_bytes: Vec<_> = host
        .midi_messages
        .iter()
        .zip(&host.midi_message_at)
        .filter(|(bytes, _)| bytes.get(1) == Some(&62))
        .map(|(bytes, at)| (bytes.clone(), *at))
        .collect();
    assert_eq!(
        note_bytes,
        vec![
            (vec![0x92, 62, 90], Some(first)),
            (vec![0x82, 62, 64], Some(retrigger)),
            (vec![0x92, 62, 90], Some(retrigger)),
            (
                vec![0x82, 62, 64],
                Some(retrigger + Duration::from_millis(100))
            ),
        ]
    );
}

/// A 30 ms One-Shot MIDI note 15 ms into pulse 1, struck again at pulse 3, before the first one's
/// stamped end but after its end went out.
struct RatchetRunner {
    pulse: u64,
}

impl CoreRunner for RatchetRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        let HostMessage::TransportPulseStep { pulses, .. } = message else {
            return Ok(Vec::new());
        };
        self.pulse += u64::from(pulses);
        let strike = RunnerMessage::MidiEvents {
            events: vec![MusicalEvent::NoteOn {
                channel: 2,
                note: 62,
                velocity: 90,
                duration_ms: Some(30),
            }],
        };
        let mut messages = match self.pulse {
            1 => vec![RunnerMessage::SequencedOffset { nanos: 15_000_000 }, strike],
            3 => vec![strike],
            _ => Vec::new(),
        };
        messages.push(status(RuntimeTransportState::Playing, self.pulse));
        Ok(messages)
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

/// The first strike's note-off, already sent with its stamp, holds the second strike back to it,
/// so it cannot cut the new note a few milliseconds in.
#[test]
fn a_one_shot_midi_strike_never_sounds_before_the_last_note_off_sent_of_its_key() {
    let (mut runtime, mut host, _) = started(true);
    host.midi_messages.clear();
    host.midi_message_at.clear();
    let mut runner = RatchetRunner { pulse: 0 };
    for _ in 0..250 {
        runtime
            .advance_duration(Duration::from_millis(1), &mut runner, &mut host)
            .unwrap();
    }

    let note_bytes: Vec<_> = host
        .midi_messages
        .iter()
        .zip(&host.midi_message_at)
        .filter(|(bytes, _)| bytes.get(1) == Some(&62))
        .map(|(bytes, at)| (bytes[0], at.unwrap()))
        .collect();
    assert_eq!(note_bytes.len(), 4, "{note_bytes:?}");
    assert!(
        note_bytes.windows(2).all(|pair| pair[0].1 <= pair[1].1),
        "{note_bytes:?}"
    );
}

/// A one-shot MIDI note on pulse 1 that a note-off cuts on pulse 2.
struct CutRunner {
    pulse: u64,
}

impl CoreRunner for CutRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        let HostMessage::TransportPulseStep { pulses, .. } = message else {
            return Ok(Vec::new());
        };
        self.pulse += u64::from(pulses);
        let events = match self.pulse {
            1 => vec![MusicalEvent::NoteOn {
                channel: 2,
                note: 62,
                velocity: 90,
                duration_ms: Some(100),
            }],
            2 => vec![MusicalEvent::NoteOff {
                channel: 2,
                note: 62,
            }],
            _ => Vec::new(),
        };
        Ok(vec![
            RunnerMessage::MidiEvents { events },
            status(RuntimeTransportState::Playing, self.pulse),
        ])
    }

    fn send_system_store_result(
        &mut self,
        _message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        Ok((Vec::new(), None))
    }
}

#[test]
fn a_note_off_that_cuts_a_one_shot_midi_note_is_its_only_note_off() {
    let (mut runtime, mut host, origin) = started(true);
    host.midi_messages.clear();
    host.midi_message_at.clear();
    let mut runner = CutRunner { pulse: 0 };
    for _ in 0..250 {
        runtime
            .advance_duration(Duration::from_millis(1), &mut runner, &mut host)
            .unwrap();
    }

    let note_bytes: Vec<_> = host
        .midi_messages
        .iter()
        .zip(&host.midi_message_at)
        .filter(|(bytes, _)| bytes.get(1) == Some(&62))
        .map(|(bytes, at)| (bytes.clone(), *at))
        .collect();
    assert_eq!(
        note_bytes,
        vec![
            (vec![0x92, 62, 90], Some(origin + pulse_offset(1))),
            (vec![0x82, 62, 64], Some(origin + pulse_offset(2))),
        ]
    );
}
