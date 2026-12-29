//! What Link moves on an instrument slot besides its keys: its filter's Cutoff and Res and its
//! bend. Where a filter value goes, in the engine and on the wire, and how a slot gives one back
//! when no Link lane sends it any more, is worked out here; the bend is `slot_bend`'s.

use super::modulation::RoutedMusicalEvents;
use super::{NativeInstrumentSlot, NativeRunner, INSTRUMENT_COUNT};
use platform_core::MusicalEvent;
use realtime_engine::synth::{FILTER_CUTOFF_CC, FILTER_RESONANCE_CC, FORGET_FILTER_CC};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ControlValue {
    Cutoff(u8),
    Resonance(u8),
    /// A 14-bit share of the slot's Bend Range.
    Bend(u16),
}

/// Cutoff, Res or Bend = value on slot n.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SlotControl {
    pub(super) slot: u8,
    pub(super) value: ControlValue,
}

/// Where a control plays: in the engine, or on this MIDI channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ControlPlace {
    Engine,
    Midi(u8),
}

impl SlotControl {
    /// Where the control plays as its slot is now; None on a slot that has no use for it: an Off
    /// MIDI Inst. or MIDI Drum, and for a bend also a MIDI Drum and an Off slot.
    pub(super) fn place(self, instruments: &[NativeInstrumentSlot]) -> Option<ControlPlace> {
        let instrument = instruments.get(usize::from(self.slot))?;
        if matches!(self.value, ControlValue::Bend(_)) && !instrument.kind.can_bend() {
            return None;
        }
        if instrument.kind.is_midi() {
            instrument.midi_output_channel().map(ControlPlace::Midi)
        } else {
            Some(ControlPlace::Engine)
        }
    }

    /// Sends a filter value to `place`; a bend goes through the slot's bend instead.
    pub(super) fn send_filter(self, place: ControlPlace, out: &mut RoutedMusicalEvents) {
        let (controller, value) = match self.value {
            ControlValue::Cutoff(value) => (FILTER_CUTOFF_CC, value),
            ControlValue::Resonance(value) => (FILTER_RESONANCE_CC, value),
            ControlValue::Bend(_) => return,
        };
        let (lane, channel) = match place {
            ControlPlace::Engine => (&mut out.audio, self.slot),
            ControlPlace::Midi(channel) => (&mut out.midi, channel),
        };
        lane.push(MusicalEvent::Cc {
            channel,
            controller,
            value,
        });
    }
}

impl NativeRunner {
    /// The `slots` give the controls `gives_back` names, of Cutoff, Res and Bend, back, each
    /// unless a lane still reaches the slot with that control (`reached`, a slot mask each):
    /// Cutoff and Res forget their CC on an internal slot, and Bend goes back to the slot's own
    /// bend. Gear on a MIDI channel gets that CC, 74 or 71, at 64, the middle, once per channel,
    /// from a MIDI Inst. or MIDI Drum on it or an internal slot Send MIDI copies there, and not
    /// while a lane still sends that control to another slot on that channel. An Off slot gets no
    /// filter CC.
    pub(super) fn give_back_controls(
        &mut self,
        slots: u16,
        gives_back: [bool; 3],
        reached: [u16; 3],
    ) {
        let copied = self.midi_internal_note_channels();
        let driven = [0, 1].map(|kind| {
            (0..INSTRUMENT_COUNT)
                .filter(|slot| reached[kind] >> slot & 1 == 1)
                .filter_map(|slot| self.filter_destination(slot, copied)?.1)
                .fold(0u16, |channels, channel| channels | 1 << channel)
        });
        let mut reset = [0u16; 2];
        for slot in (0..INSTRUMENT_COUNT).filter(|slot| slots >> slot & 1 == 1) {
            let free = |kind: usize| gives_back[kind] && reached[kind] >> slot & 1 == 0;
            for (kind, controller) in [FILTER_CUTOFF_CC, FILTER_RESONANCE_CC]
                .into_iter()
                .enumerate()
            {
                if free(kind) {
                    let busy = driven[kind] | reset[kind];
                    reset[kind] |= self.neutralize_filter_cc(slot, controller, busy, copied);
                }
            }
            if free(2) {
                self.forget_lane_bend(slot);
            }
        }
    }

    /// Where `slot`'s filter CCs go: whether it is a MIDI slot rather than an internal one, and
    /// the MIDI channel they reach gear on, a MIDI Inst.'s or MIDI Drum's own or an internal
    /// slot's own number while Send MIDI copies it (`copied`). None for an Off slot.
    fn filter_destination(&self, slot: usize, copied: u16) -> Option<(bool, Option<u8>)> {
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
    fn neutralize_filter_cc(&mut self, slot: usize, controller: u8, busy: u16, copied: u16) -> u16 {
        let Some((midi, wire)) = self.filter_destination(slot, copied) else {
            return 0;
        };
        let claimed = wire.filter(|channel| busy >> channel & 1 == 0);
        let middle = |channel| MusicalEvent::Cc {
            channel,
            controller,
            value: 64,
        };
        if midi {
            self.pending_note_offs.midi.extend(claimed.map(middle));
        } else {
            let audio = &mut self.pending_note_offs.audio;
            audio.extend(claimed.map(|_| middle(slot as u8)));
            audio.push(MusicalEvent::Cc {
                channel: slot as u8,
                controller: FORGET_FILTER_CC,
                value: controller,
            });
        }
        claimed.map_or(0, |channel| 1 << channel)
    }
}
