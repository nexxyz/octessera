//! The filter CCs an instrument slot holds: where they go, in the engine and on the wire, and how
//! the slot lets go of one when no Link lane sends it any more.

use super::NativeRunner;
use realtime_engine::synth::FORGET_FILTER_CC;

impl NativeRunner {
    /// Where `slot`'s filter CCs go: whether it is a MIDI slot rather than an internal one, and
    /// the MIDI channel they reach gear on, a MIDI Inst.'s or MIDI Drum's own or an internal
    /// slot's own number while Send MIDI copies it (`copied`). None for an Off slot.
    pub(super) fn filter_destination(
        &self,
        slot: usize,
        copied: u16,
    ) -> Option<(bool, Option<u8>)> {
        let instrument = self.instruments.get(slot)?;
        if instrument.kind.sounds_internally() {
            return Some((false, (copied >> slot & 1 == 1).then_some(slot as u8)));
        }
        instrument
            .kind
            .is_midi()
            .then(|| (true, instrument.midi_output_channel()))
    }

    /// Gives `slot` `controller` back: an internal slot forgets it, and its MIDI channel gets it at
    /// 64 unless that channel is in `busy`, an internal slot's 64 going out as its Send MIDI copy.
    /// Returns the channel bit it reset, if any.
    pub(super) fn neutralize_filter_cc(
        &mut self,
        slot: usize,
        controller: u8,
        busy: u16,
        copied: u16,
    ) -> u16 {
        let Some((midi, wire)) = self.filter_destination(slot, copied) else {
            return 0;
        };
        let claimed = wire.filter(|channel| busy >> channel & 1 == 0);
        let middle = |channel| platform_core::MusicalEvent::Cc {
            channel,
            controller,
            value: 64,
        };
        if midi {
            self.pending_note_offs.midi.extend(claimed.map(middle));
        } else {
            let audio = &mut self.pending_note_offs.audio;
            audio.extend(claimed.map(|_| middle(slot as u8)));
            audio.push(platform_core::MusicalEvent::Cc {
                channel: slot as u8,
                controller: FORGET_FILTER_CC,
                value: controller,
            });
        }
        claimed.map_or(0, |channel| 1 << channel)
    }
}
