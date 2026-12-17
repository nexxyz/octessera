//! How a slot's bend goes out: two 7-bit controllers to the engine slot, with Send MIDI's copy
//! of its share, or to its MIDI channel.

use super::SentBend;
use platform_core::MusicalEvent;
use realtime_engine::synth::{BEND_LSB, BEND_MSB, MIRROR_BEND_LSB, MIRROR_BEND_MSB};

pub(super) fn cc_pair(channel: u8, position: u16) -> [MusicalEvent; 2] {
    cc_pair_on(channel, position, BEND_MSB, BEND_LSB)
}

pub(super) fn cc_pair_on(channel: u8, position: u16, msb: u8, lsb: u8) -> [MusicalEvent; 2] {
    [
        MusicalEvent::Cc {
            channel,
            controller: msb,
            value: (position >> 7) as u8,
        },
        MusicalEvent::Cc {
            channel,
            controller: lsb,
            value: (position & 0x7F) as u8,
        },
    ]
}

/// Sends `bend` to the engine slot, with Send MIDI's copy of its share when `mirrors`, or to its
/// MIDI channel.
pub(super) fn send_bend(
    bend: SentBend,
    mirrors: bool,
    audio: &mut Vec<MusicalEvent>,
    midi: &mut Vec<MusicalEvent>,
) {
    if bend.external {
        midi.extend(cc_pair(bend.channel, bend.position));
        return;
    }
    audio.extend(cc_pair(bend.channel, bend.position));
    if mirrors {
        audio.extend(cc_pair_on(
            bend.channel,
            bend.share,
            MIRROR_BEND_MSB,
            MIRROR_BEND_LSB,
        ));
    }
}
