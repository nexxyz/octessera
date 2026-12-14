//! The sustain pedal (CC 64) of a MIDI keyboard on channel n, which holds the keys of layer Ln
//! that came up while it was down: they stay down in their layer's live keys, its Arp pool
//! included, and let go together when the pedal comes up. A Drum slot ignores it, as its
//! hits do not wait for a key-up.

use super::midi_note_in::HeldKeyboardNote;
use super::modulation::RoutedMusicalEvents;
use super::{InstrumentType, NativeRunner, LAYER_COUNT};
use crate::runtime::MidiControlChange;

pub(super) const SUSTAIN_PEDAL: u8 = 64;

impl NativeRunner {
    /// Takes a key-up on `channel` while the pedal is down: the key stays down, sustained,
    /// unless its slot is a Drum.
    pub(super) fn sustain_keyboard_note(&mut self, channel: u8, note: u8) -> RoutedMusicalEvents {
        let Some(held) = self
            .keyboard_notes
            .iter_mut()
            .find(|held| (held.layer(), held.note()) == (channel, note))
        else {
            return RoutedMusicalEvents::default();
        };
        if self.instruments[usize::from(held.slot())].kind == InstrumentType::Drum {
            return self.let_up_keyboard_note(channel, note);
        }
        held.sustained = true;
        RoutedMusicalEvents::default()
    }

    /// A pedal move on its channel: down holds the keys that come up, up lets the held ones go.
    pub(super) fn move_sustain_pedal(&mut self, change: &MidiControlChange) {
        let layer = usize::from(change.channel);
        if !self.midi.notes_in || layer >= LAYER_COUNT {
            return;
        }
        if change.value >= 64 {
            self.sustain_down[layer] = true;
        } else {
            self.release_sustained_keys(Some(change.channel));
        }
    }

    /// Lets the sustained keys of `channel`, or of every channel, go and clears their pedals.
    pub(super) fn release_sustained_keys(&mut self, channel: Option<u8>) {
        let mut released = RoutedMusicalEvents::default();
        let (letting_up, kept): (Vec<HeldKeyboardNote>, Vec<HeldKeyboardNote>) =
            std::mem::take(&mut self.keyboard_notes)
                .into_iter()
                .partition(|held| held.sustained && channel.is_none_or(|ch| held.layer() == ch));
        self.keyboard_notes = kept;
        for held in letting_up {
            released.extend(self.let_go_of_keyboard_note(held));
        }
        for (layer, down) in self.sustain_down.iter_mut().enumerate() {
            if channel.is_none_or(|channel| usize::from(channel) == layer) {
                *down = false;
            }
        }
        self.sound_keys(&mut released);
        self.pending_note_offs.extend(released);
    }
}
