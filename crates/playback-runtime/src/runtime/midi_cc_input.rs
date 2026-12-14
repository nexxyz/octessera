//! Incoming MIDI Control Change messages, kept as the latest value per channel and controller
//! until the host drains them into runner messages once per runtime tick.

use crate::protocol::HostMessage;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MidiControlChange {
    /// 0-15.
    pub channel: u8,
    /// 0-127, or one of the expression messages that ride the same path: `PITCH_BEND`,
    /// `CHANNEL_PRESSURE` or `POLY_PRESSURE`.
    pub controller: u8,
    /// The pitch bend's most significant 7 bits, the pressure, or the Control Change value.
    pub value: u8,
    /// The pitch bend's least significant 7 bits, or the key of a poly pressure; 0 otherwise.
    pub detail: u8,
}

pub const PITCH_BEND: u8 = 128;
pub const CHANNEL_PRESSURE: u8 = 129;
pub const POLY_PRESSURE: u8 = 130;

impl MidiControlChange {
    /// A Control Change, pitch bend (0xE0), channel pressure (0xD0) or poly pressure (0xA0).
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let channel = bytes.first()? & 0x0F;
        let (controller, value, detail) = match (bytes.first()? & 0xF0, bytes) {
            (0xB0, [_, controller, value]) if *controller < 0x80 => (*controller, *value, 0),
            (0xE0, [_, lsb, msb]) => (PITCH_BEND, *msb, *lsb),
            (0xD0, [_, pressure]) => (CHANNEL_PRESSURE, *pressure, 0),
            (0xA0, [_, note, pressure]) if *note < 0x80 => (POLY_PRESSURE, *pressure, *note),
            _ => return None,
        };
        (value < 0x80 && detail < 0x80).then_some(Self {
            channel,
            controller,
            value,
            detail,
        })
    }

    /// The pitch bend as 14 bits, 8192 at center.
    pub fn bend14(&self) -> u16 {
        u16::from(self.value) << 7 | u16::from(self.detail)
    }

    /// The raw MIDI bytes of this message.
    pub fn to_bytes(self) -> Vec<u8> {
        match self.controller {
            PITCH_BEND => vec![0xE0 | self.channel, self.detail, self.value],
            CHANNEL_PRESSURE => vec![0xD0 | self.channel, self.value],
            POLY_PRESSURE => vec![0xA0 | self.channel, self.detail, self.value],
            controller => vec![0xB0 | self.channel, controller, self.value],
        }
    }

    /// All Sound Off (CC 120), All Notes Off (CC 123) or a channel mode change (CC 124-127, which
    /// MIDI 1.0 says also end all notes): the keys held on its channel go up.
    pub fn lets_keys_up(&self) -> bool {
        matches!(self.controller, 120 | 123..=127)
    }
}

/// A knob sweep between two ticks becomes one message per channel and controller.
#[derive(Debug, Default)]
pub struct MidiControlChangeBatch(Vec<MidiControlChange>);

impl MidiControlChangeBatch {
    pub fn push(&mut self, change: MidiControlChange) {
        match self.0.iter_mut().find(|held| {
            held.channel == change.channel
                && held.controller == change.controller
                && (change.controller != POLY_PRESSURE || held.detail == change.detail)
        }) {
            Some(held) => *held = change,
            None => self.0.push(change),
        }
    }
}

impl IntoIterator for MidiControlChangeBatch {
    type Item = MidiControlChange;
    type IntoIter = std::vec::IntoIter<MidiControlChange>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl From<MidiControlChange> for HostMessage {
    fn from(change: MidiControlChange) -> Self {
        Self::MidiControlChange {
            channel: change.channel,
            controller: change.controller,
            value: change.value,
            detail: change.detail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::support::{FakeHost, FakeRunner};
    use crate::{PlaybackRuntime, RuntimeConfig, RuntimeDispatchInput, SyncSource};

    #[test]
    fn only_three_byte_control_changes_parse() {
        assert_eq!(
            MidiControlChange::parse(&[0xB3, 74, 100]),
            Some(MidiControlChange {
                channel: 3,
                controller: 74,
                value: 100,
                detail: 0
            })
        );
        let bend = MidiControlChange::parse(&[0xE1, 0x7F, 0x7F]).unwrap();
        assert_eq!((bend.controller, bend.bend14()), (PITCH_BEND, 16383));
        assert_eq!(
            MidiControlChange::parse(&[0xE0, 0, 64]).unwrap().bend14(),
            8192
        );
        assert_eq!(bend.to_bytes(), vec![0xE1, 0x7F, 0x7F]);
        let pressure = MidiControlChange::parse(&[0xD2, 99]).unwrap();
        assert_eq!(
            (pressure.controller, pressure.value),
            (CHANNEL_PRESSURE, 99)
        );
        assert_eq!(pressure.to_bytes(), vec![0xD2, 99]);
        let poly = MidiControlChange::parse(&[0xA0, 60, 50]).unwrap();
        assert_eq!(
            (poly.controller, poly.detail, poly.value),
            (POLY_PRESSURE, 60, 50)
        );
        assert_eq!(poly.to_bytes(), vec![0xA0, 60, 50]);
        assert_eq!(MidiControlChange::parse(&[0x90, 60, 100]), None);
        assert_eq!(MidiControlChange::parse(&[0xB0, 74]), None);
        assert_eq!(MidiControlChange::parse(&[0xB0, 74, 0x80]), None);
        assert_eq!(MidiControlChange::parse(&[0xF8]), None);
    }

    #[test]
    fn a_batch_keeps_the_latest_value_per_channel_and_controller() {
        let mut batch = MidiControlChangeBatch::default();
        for (status, controller, value) in
            [(0xB0, 74, 1), (0xB0, 71, 2), (0xB0, 74, 3), (0xB1, 74, 4)]
        {
            batch.push(MidiControlChange::parse(&[status, controller, value]).unwrap());
        }
        let messages = batch.into_iter().map(HostMessage::from).collect::<Vec<_>>();
        assert_eq!(
            messages,
            vec![
                HostMessage::MidiControlChange {
                    channel: 0,
                    controller: 74,
                    value: 3,
                    detail: 0
                },
                HostMessage::MidiControlChange {
                    channel: 0,
                    controller: 71,
                    value: 2,
                    detail: 0
                },
                HostMessage::MidiControlChange {
                    channel: 1,
                    controller: 74,
                    value: 4,
                    detail: 0
                },
            ]
        );
    }

    #[test]
    fn a_control_change_burst_follows_the_clock_pulses_of_its_drain_as_one_message() {
        let mut runtime = PlaybackRuntime::new(RuntimeConfig {
            bpm: 120.0,
            sync_source: SyncSource::External,
            midi_clock_out_enabled: false,
            midi_out_enabled: true,
            midi_out_internal_channels: u16::MAX,
            midi_echo_guard: true,
        });
        let mut runner = FakeRunner::default();
        let mut host = FakeHost::default();
        let mut control_changes = MidiControlChangeBatch::default();
        let drained: [&[u8]; 5] = [
            &[0xB0, 74, 10],
            &[0xF8],
            &[0xB0, 74, 20],
            &[0xF8],
            &[0xB0, 74, 127],
        ];

        for bytes in drained {
            match MidiControlChange::parse(bytes) {
                Some(change) => control_changes.push(change),
                None => runtime
                    .handle_midi_realtime_bytes(bytes, &mut runner, &mut host)
                    .unwrap(),
            }
        }
        for change in control_changes {
            runtime
                .dispatch(
                    RuntimeDispatchInput::HostMessage(change.into()),
                    &mut runner,
                    &mut host,
                )
                .unwrap();
        }

        assert_eq!(
            runner.seen,
            vec![
                HostMessage::MidiRealtimeClock {
                    pulses: 1,
                    arrival: None
                },
                HostMessage::MidiRealtimeClock {
                    pulses: 1,
                    arrival: None
                },
                HostMessage::MidiControlChange {
                    channel: 0,
                    controller: 74,
                    value: 127,
                    detail: 0
                },
            ]
        );
    }
}
