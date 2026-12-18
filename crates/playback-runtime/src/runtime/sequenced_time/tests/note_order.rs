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

/// Plays each pulse's scripted messages, the copies' as internal notes Send MIDI copies.
struct SharedKeyRunner {
    pulse: u64,
    script: Vec<(u64, RunnerMessage)>,
}

impl CoreRunner for SharedKeyRunner {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        let HostMessage::TransportPulseStep { pulses, .. } = message else {
            return Ok(Vec::new());
        };
        let mut messages = Vec::new();
        for _ in 0..pulses {
            self.pulse += 1;
            let due = self.script.iter().filter(|(pulse, _)| *pulse == self.pulse);
            messages.extend(due.map(|(_, message)| message.clone()));
        }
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

/// Channel 2's 62 struck at `velocity` for `duration_ms`.
fn shared_note(velocity: u8, duration_ms: u32) -> MusicalEvent {
    MusicalEvent::NoteOn {
        channel: 2,
        note: 62,
        velocity,
        duration_ms: Some(duration_ms),
    }
}

/// Plays `script` from pulse 1, then pulse 2 in a stall's catch-up, and returns channel 2's 62
/// on the wire as (status, velocity, stamp), after checking they leave in stamp order: a MIDI
/// Inst. note and a Send MIDI copy share their channel and pitch there, and the sender sends by
/// stamp.
fn shared_key_after_catch_up(script: Vec<(u64, RunnerMessage)>) -> Vec<(u8, u8, Instant)> {
    let (mut runtime, mut host, _) = started(true);
    host.midi_messages.clear();
    host.midi_message_at.clear();
    let mut runner = SharedKeyRunner { pulse: 0, script };
    let mut advance = |by: Duration, host: &mut FakeHost| {
        host.clock = host.clock.map(|now| now + by);
        runtime.advance_duration(by, &mut runner, host).unwrap();
    };
    for _ in 0..25 {
        advance(Duration::from_millis(1), &mut host);
    }
    advance(Duration::from_millis(150), &mut host);

    let now = host.clock.unwrap();
    let key: Vec<_> = host
        .midi_messages
        .iter()
        .zip(&host.midi_message_at)
        .filter(|(bytes, _)| bytes.get(1) == Some(&62))
        .map(|(bytes, at)| (bytes[0], bytes[2], at.unwrap_or(now)))
        .collect();
    assert!(key.windows(2).all(|pair| pair[0].2 <= pair[1].2), "{key:?}");
    key
}

/// A press of either lane never goes out stamped before one of the other sent ahead of it in
/// the same catch-up, or the later press would take the key over first and its cut note-off
/// leave the MIDI Inst. One-Shot sounding past its Gate.
#[test]
fn a_catch_up_keeps_a_shared_keys_presses_of_both_lanes_in_order_on_the_wire() {
    let copy = || RunnerMessage::MusicalEvents {
        events: vec![shared_note(80, 1_000)],
    };
    let one_shot = RunnerMessage::MidiEvents {
        events: vec![shared_note(90, 100)],
    };
    let key = shared_key_after_catch_up(vec![(1, copy()), (2, one_shot), (2, copy())]);
    assert!(key.iter().any(|k| (k.0, k.1) == (0x92, 90)), "{key:?}");
}

/// A MIDI Inst. note-off after a copy's press sent ahead of it in the same catch-up never goes
/// out before that press, or it would end the key before the copy sounds and take the copy's
/// own end with it, leaving the copy sounding.
#[test]
fn a_catch_up_keeps_a_shared_keys_release_after_the_other_lanes_press_on_the_wire() {
    let one_shot = RunnerMessage::MidiEvents {
        events: vec![shared_note(90, 1_000)],
    };
    let copy = RunnerMessage::MusicalEvents {
        events: vec![shared_note(80, 100)],
    };
    let release = RunnerMessage::MidiEvents {
        events: vec![MusicalEvent::NoteOff {
            channel: 2,
            note: 62,
        }],
    };
    let key = shared_key_after_catch_up(vec![(1, one_shot), (2, copy), (2, release)]);
    let copy_on = key.iter().position(|k| (k.0, k.1) == (0x92, 80));
    assert!(
        copy_on.is_some_and(|at| key[at..].iter().any(|k| k.0 == 0x82)),
        "{key:?}"
    );
}
