//! What Link moves on an instrument slot besides its keys: its filter's Cutoff and Res and its
//! bend. Where a filter value goes, in the engine and on the wire, and how a slot gives one back
//! when no Link lane sends it any more or its instrument moves, is worked out here; the bend is
//! `slot_bend`'s.

use super::link_retarget::target_slots;
use super::modulation::tile_routing::lane_values;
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
    /// slot, MIDI Inst. or MIDI Drum, and for a bend also a MIDI Drum that is on.
    pub(super) fn place(self, instruments: &[NativeInstrumentSlot]) -> Option<ControlPlace> {
        let instrument = instruments.get(usize::from(self.slot))?;
        if matches!(self.value, ControlValue::Bend(_)) && !instrument.kind.can_bend() {
            return None;
        }
        control_place(instrument)
    }

    /// Whether it moves Cutoff (0) or Res (1); none for a bend.
    fn filter_kind(self) -> Option<usize> {
        match self.value {
            ControlValue::Cutoff(_) => Some(0),
            ControlValue::Resonance(_) => Some(1),
            ControlValue::Bend(_) => None,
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

fn control_place(instrument: &NativeInstrumentSlot) -> Option<ControlPlace> {
    if instrument.kind.is_midi() {
        return instrument.midi_output_channel().map(ControlPlace::Midi);
    }
    let sounds = instrument.kind.sounds_internally();
    sounds.then_some(ControlPlace::Engine)
}

/// Where each slot's filter plays; none for an Off slot.
pub(super) type FilterPlaces = [Option<ControlPlace>; INSTRUMENT_COUNT];

pub(super) fn filter_places(instruments: &[NativeInstrumentSlot]) -> FilterPlaces {
    std::array::from_fn(|slot| control_place(instruments.get(slot)?))
}

/// The MIDI channel gear hears a filter of `slot` at `place` on: a MIDI Inst.'s or MIDI Drum's own,
/// or an internal slot's own number while Send MIDI copies it (`copied`).
fn filter_wire(slot: usize, place: ControlPlace, copied: u16) -> Option<u8> {
    match place {
        ControlPlace::Engine => (copied >> slot & 1 == 1).then_some(slot as u8),
        ControlPlace::Midi(channel) => Some(channel),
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
        let places = filter_places(&self.instruments);
        let mut busy = self.driven_channels([reached[0], reached[1]], copied);
        for slot in slots_of(slots) {
            let free = |kind: usize| gives_back[kind] && reached[kind] >> slot & 1 == 0;
            self.neutralize_filter(slot, places[slot], [free(0), free(1)], &mut busy, copied);
            if free(2) {
                self.forget_lane_bend(slot);
            }
        }
    }

    /// The MIDI channels the slots a Cutoff or Res lane reaches (`reached`, a slot mask each) send it
    /// on.
    fn driven_channels(&self, reached: [u16; 2], copied: u16) -> [u16; 2] {
        let places = filter_places(&self.instruments);
        reached.map(|reached| {
            slots_of(reached)
                .filter_map(|slot| filter_wire(slot, places[slot]?, copied))
                .fold(0u16, |channels, channel| channels | 1 << channel)
        })
    }

    /// Gives `slot`'s Cutoff and Res back at `place`, each if `gives_back` names it: an internal slot
    /// forgets it, and its MIDI channel gets it at 64 unless that channel is in `busy`, which takes
    /// the channels reset; an internal slot's 64 goes out as its Send MIDI copy.
    fn neutralize_filter(
        &mut self,
        slot: usize,
        place: Option<ControlPlace>,
        gives_back: [bool; 2],
        busy: &mut [u16; 2],
        copied: u16,
    ) {
        let Some(place) = place else {
            return;
        };
        let out = &mut self.pending_note_offs;
        for kind in (0..2).filter(|kind| gives_back[*kind]) {
            let controller = [FILTER_CUTOFF_CC, FILTER_RESONANCE_CC][kind];
            let wire =
                filter_wire(slot, place, copied).filter(|channel| busy[kind] >> channel & 1 == 0);
            busy[kind] |= wire.map_or(0, |channel| 1 << channel);
            let middle = wire.map(|channel| middle(channel, controller));
            if place == ControlPlace::Engine {
                out.audio.extend(middle);
                out.audio.push(MusicalEvent::Cc {
                    channel: slot as u8,
                    controller: FORGET_FILTER_CC,
                    value: controller,
                });
            } else {
                out.midi.extend(middle);
            }
        }
    }

    /// An instrument that moved to another type or MIDI channel gives the filter lanes moved back
    /// where it was, and plays it where it is now.
    pub(super) fn move_filters(&mut self) {
        let places = filter_places(&self.instruments);
        if places == self.filter_places {
            return;
        }
        let left = std::mem::replace(&mut self.filter_places, places);
        let reached = [0, 1].map(|kind| self.lane_reached_slots(kind));
        let copied = self.midi_internal_note_channels();
        let mut busy = self.driven_channels(reached, copied);
        let moved = (0..INSTRUMENT_COUNT).filter(|slot| left[*slot] != places[*slot]);
        let moved = moved.fold(0u16, |slots, slot| slots | 1 << slot);
        for slot in slots_of(moved) {
            let lanes = [0, 1].map(|kind| reached[kind] >> slot & 1 == 1);
            self.neutralize_filter(slot, left[slot], lanes, &mut busy, copied);
        }
        self.resend_filters(moved, [true; 2]);
    }

    /// A patch load: every filter a lane moved goes back, before the lanes and instruments go.
    pub(super) fn give_back_every_filter(&mut self) {
        let copied = self.midi_internal_note_channels();
        let places = filter_places(&self.instruments);
        let reached = [0, 1].map(|kind| self.lane_reached_slots(kind));
        let mut busy = [0; 2];
        for slot in slots_of(reached[0] | reached[1]) {
            let lanes = reached.map(|slots| slots >> slot & 1 == 1);
            self.neutralize_filter(slot, places[slot], lanes, &mut busy, copied);
        }
    }

    /// Sends the Cutoff and Res (`kinds`) every layer's lanes play now again to those of `slots` its
    /// notes go to.
    pub(super) fn resend_filters(&mut self, slots: u16, kinds: [bool; 2]) {
        for layer in 0..self.layers.len() {
            self.send_layer_filters(layer, slots, kinds);
        }
    }

    /// Sends the Cutoff and Res (`kinds`) layer `index`'s lanes play now to those of `slots` its
    /// notes go to.
    pub(super) fn send_layer_filters(&mut self, index: usize, slots: u16, kinds: [bool; 2]) {
        for control in self.layer_filters(index, slots, kinds) {
            if let Some(place) = control.place(&self.instruments) {
                control.send_filter(place, &mut self.pending_note_offs);
            }
        }
    }

    /// The Cutoff and Res (`kinds`) layer `index`'s lanes play for its last tile and its wheels, on
    /// each of `slots` its notes go to.
    fn layer_filters(&self, index: usize, slots: u16, kinds: [bool; 2]) -> Vec<SlotControl> {
        let layer = &self.layers[index];
        let slots = slots & target_slots(&layer.link);
        if slots == 0 {
            return Vec::new();
        }
        lane_values(layer.played_tile, layer.lanes())
            .flat_map(|value| {
                slots_of(slots).map(move |slot| SlotControl {
                    slot: slot as u8,
                    value,
                })
            })
            .filter(|control| control.filter_kind().is_some_and(|kind| kinds[kind]))
            .collect()
    }

    /// MIDI Out moves to another port: gear on the old one gets every filter a lane moved back at 64
    /// first. The engine's own filters stay.
    pub(super) fn center_filters_on_old_midi_out(&mut self) {
        let copied = self.midi_internal_note_channels();
        let reached = [0, 1].map(|kind| self.lane_reached_slots(kind));
        for (channels, controller) in self
            .driven_channels(reached, copied)
            .into_iter()
            .zip([FILTER_CUTOFF_CC, FILTER_RESONANCE_CC])
        {
            let channels = (0..16).filter(|channel| channels >> channel & 1 == 1);
            let middles = channels.map(|channel| middle(channel, controller));
            self.pending_note_offs.midi.extend(middles);
        }
    }

    /// MIDI Out is connected: its gear gets the filters lanes play now.
    pub(super) fn send_filters_to_new_midi_out(&mut self) {
        let copied = self.midi_internal_note_channels();
        for layer in 0..self.layers.len() {
            for control in self.layer_filters(layer, u16::MAX, [true; 2]) {
                let wire = control.place(&self.instruments);
                let wire = wire.and_then(|at| filter_wire(usize::from(control.slot), at, copied));
                if let Some(channel) = wire {
                    let gear = ControlPlace::Midi(channel);
                    control.send_filter(gear, &mut self.pending_note_offs);
                }
            }
        }
    }
}

fn middle(channel: u8, controller: u8) -> MusicalEvent {
    MusicalEvent::Cc {
        channel,
        controller,
        value: 64,
    }
}

fn slots_of(mask: u16) -> impl Iterator<Item = usize> {
    (0..INSTRUMENT_COUNT).filter(move |slot| mask >> slot & 1 == 1)
}
