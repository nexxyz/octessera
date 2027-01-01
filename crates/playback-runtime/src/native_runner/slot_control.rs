//! What Link moves on an instrument slot besides its keys: its filter's Cutoff and Res and its
//! bend. What a slot's filter was last sent and where is kept here, as `slot_bend` does for its bend,
//! so a filter goes back where it went and only if it moved.

use super::lane_sources::LaneKind;
use super::link_events::LinkEvent;
use super::link_retarget::target_slots;
use super::modulation::tile_routing::{lane_average, lane_values, LayerLanes, TilePlace};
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

impl ControlValue {
    /// Its place in a list of Cutoff, Res and Bend.
    fn kind(self) -> usize {
        match self {
            Self::Cutoff(_) => 0,
            Self::Resonance(_) => 1,
            Self::Bend(_) => 2,
        }
    }
}

/// Cutoff, Res or Bend = value on slot n.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SlotControl {
    pub(super) slot: u8,
    pub(super) value: ControlValue,
}

/// Where a filter plays: in the engine, or on this MIDI channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FilterPlace {
    Engine,
    Midi(u8),
}

/// A filter value sent to a slot, and where; nowhere on an Off slot, which plays it once it is an
/// instrument again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SentFilter {
    place: Option<FilterPlace>,
    value: u8,
}

const FILTER_CCS: [u8; 2] = [FILTER_CUTOFF_CC, FILTER_RESONANCE_CC];
/// Where gear's filter rests.
const MIDDLE: u8 = 64;

/// The Cutoff and Res last sent to each slot; none until one was and once it is given back.
#[derive(Clone, Debug, Default)]
pub(super) struct SlotFilters([[Option<SentFilter>; 2]; INSTRUMENT_COUNT]);

impl SlotFilters {
    /// Sends `control`, a Cutoff or Res, to its slot; a bend goes through the slot's bend instead.
    pub(super) fn send(
        &mut self,
        control: SlotControl,
        instruments: &[NativeInstrumentSlot],
        out: &mut RoutedMusicalEvents,
    ) {
        let (kind, value) = match control.value {
            ControlValue::Cutoff(value) => (0, value),
            ControlValue::Resonance(value) => (1, value),
            ControlValue::Bend(_) => return,
        };
        let slot = usize::from(control.slot);
        let Some(instrument) = instruments.get(slot) else {
            return;
        };
        let place = filter_place(instrument);
        self.0[slot][kind] = Some(SentFilter { place, value });
        match place {
            Some(FilterPlace::Engine) => out.audio.push(cc(control.slot, FILTER_CCS[kind], value)),
            Some(FilterPlace::Midi(channel)) => out.midi.push(cc(channel, FILTER_CCS[kind], value)),
            None => {}
        }
    }

    /// Whether `control`'s slot was last sent just that, where it plays now.
    fn stands_at(&self, control: SlotControl, instruments: &[NativeInstrumentSlot]) -> bool {
        let (ControlValue::Cutoff(value) | ControlValue::Resonance(value)) = control.value else {
            return false;
        };
        let slot = usize::from(control.slot);
        let place = instruments.get(slot).and_then(filter_place);
        self.0[slot][control.value.kind()] == Some(SentFilter { place, value })
    }

    /// The MIDI channel, controller and value of every filter gear hears: a MIDI Inst.'s or MIDI
    /// Drum's on its channel and, of the slots Send MIDI copies (`copied`), an internal one's on its
    /// own number.
    fn on_gear(&self, copied: u16) -> impl DoubleEndedIterator<Item = (u8, u8, u8)> + '_ {
        self.0.iter().enumerate().flat_map(move |(slot, kinds)| {
            kinds.iter().zip(FILTER_CCS).filter_map(move |(sent, cc)| {
                let sent = (*sent)?;
                Some((gear_channel(slot, sent.place?, copied)?, cc, sent.value))
            })
        })
    }
}

fn filter_place(instrument: &NativeInstrumentSlot) -> Option<FilterPlace> {
    if instrument.kind.is_midi() {
        return instrument.midi_output_channel().map(FilterPlace::Midi);
    }
    let sounds = instrument.kind.sounds_internally();
    sounds.then_some(FilterPlace::Engine)
}

fn gear_channel(slot: usize, place: FilterPlace, copied: u16) -> Option<u8> {
    match place {
        FilterPlace::Engine => (copied >> slot & 1 == 1).then_some(slot as u8),
        FilterPlace::Midi(channel) => Some(channel),
    }
}

impl NativeRunner {
    fn send_filter(&mut self, control: SlotControl) {
        let out = &mut self.pending_note_offs;
        self.slot_filters.send(control, &self.instruments, out);
    }

    /// Sends the Cutoff and Res (`kinds`) layer `index`'s lanes play now, for its last tile and its
    /// wheels, to those of `slots` its notes go to.
    pub(super) fn send_layer_filters(&mut self, index: usize, slots: u16, kinds: [bool; 2]) {
        let layer = &self.layers[index];
        let slots = slots & target_slots(&layer.link);
        if slots == 0 || kinds == [false; 2] {
            return;
        }
        let values: Vec<_> = lane_values(layer.played_tile, layer.lanes()).collect();
        for value in values {
            let wanted = kinds.get(value.kind()) == Some(&true);
            for slot in slots_of(slots).filter(|_| wanted) {
                let slot = slot as u8;
                let control = SlotControl { slot, value };
                if !self.slot_filters.stands_at(control, &self.instruments) {
                    self.send_filter(control);
                }
            }
        }
    }

    /// Layer `index`'s hits still waiting on a Delay Stamp land with the Cutoff, Res and Bend
    /// (`kinds`) its lanes give now for the tile of the press each rides with, and without one no
    /// lane gives any more.
    pub(super) fn waiting_hits_follow(&mut self, index: usize, kinds: [bool; 3]) {
        if kinds == [false; 3] {
            return;
        }
        let lanes = self.layers[index].lanes();
        for entry in &mut self.delayed_link_events[index] {
            follow_lanes(&mut entry.events, lanes, kinds);
        }
    }

    /// A lane let go of the Cutoff and Res of `slots` (a mask each): each that was moved goes to the
    /// value a layer still holds for it, or back if none does.
    pub(super) fn let_filters_go(&mut self, slots: [u16; 2]) {
        let mut left = [0; 2];
        for (kind, slots) in slots.into_iter().enumerate() {
            for slot in slots_of(slots) {
                if self.slot_filters.0[slot][kind].is_none() {
                    continue;
                }
                match self.held_filter(slot, kind) {
                    Some(value) => self.send_filter(filter_control(slot, kind, value)),
                    None => self.give_filter_back(slot, kind, &mut left),
                }
            }
        }
        self.leave_channels(left);
    }

    /// The Cutoff (0) or Res (1) the lanes of the layers that play `slot` hold for it; the last
    /// layer's, which sends last in a step too.
    fn held_filter(&self, slot: usize, kind: usize) -> Option<u8> {
        let lanes = [LaneKind::FilterCutoff, LaneKind::FilterResonance][kind];
        let mut playing = self
            .layers
            .iter()
            .rev()
            .filter(|layer| target_slots(&layer.link) >> slot & 1 == 1);
        playing.find_map(|layer| lane_average(layer.played_tile, layer.lanes(), lanes))
    }

    /// An instrument that moved to another type or MIDI channel takes its filter along and gives it
    /// back where it was.
    pub(super) fn move_filters(&mut self) {
        let mut left = [0; 2];
        for slot in 0..INSTRUMENT_COUNT {
            for kind in 0..2 {
                let Some(sent) = self.slot_filters.0[slot][kind] else {
                    continue;
                };
                if sent.place != filter_place(&self.instruments[slot]) {
                    self.give_filter_back(slot, kind, &mut left);
                    self.send_filter(filter_control(slot, kind, sent.value));
                }
            }
        }
        self.leave_channels(left);
    }

    /// A patch load: every filter goes back, before the lanes and instruments go.
    pub(super) fn give_back_every_filter(&mut self) {
        let mut left = [0; 2];
        for slot in 0..INSTRUMENT_COUNT {
            for kind in 0..2 {
                self.give_filter_back(slot, kind, &mut left);
            }
        }
        self.leave_channels(left);
    }

    /// `slot`'s Cutoff (0) or Res (1) goes back where it was sent: the engine returns to the
    /// instrument's own, and the MIDI channel gear heard it on joins `left`.
    fn give_filter_back(&mut self, slot: usize, kind: usize, left: &mut [u16; 2]) {
        let sent = self.slot_filters.0[slot][kind].take();
        let Some(place) = sent.and_then(|sent| sent.place) else {
            return;
        };
        if place == FilterPlace::Engine {
            let forget = cc(slot as u8, FORGET_FILTER_CC, FILTER_CCS[kind]);
            self.pending_note_offs.audio.push(forget);
        }
        if let Some(channel) = gear_channel(slot, place, self.midi_internal_note_channels()) {
            left[kind] |= 1 << channel;
        }
    }

    /// A filter left these MIDI channels (`left`, a mask each for Cutoff and Res): each gets the value
    /// of a slot that stays on it, or the middle.
    fn leave_channels(&mut self, left: [u16; 2]) {
        let copied = self.midi_internal_note_channels();
        for (channels, controller) in left.into_iter().zip(FILTER_CCS) {
            for channel in (0..16).filter(|channel| channels >> channel & 1 == 1) {
                let mut heard = self.slot_filters.on_gear(copied).rev();
                let stays = heard.find(|(on, cc, _)| (*on, *cc) == (channel, controller));
                let value = stays.map_or(MIDDLE, |(_, _, value)| value);
                let out = &mut self.pending_note_offs;
                out.midi.push(cc(channel, controller, value));
            }
        }
    }

    /// MIDI Out moves to another port: the old one's gear gets every filter back and every bend, a
    /// MIDI Inst.'s and Send MIDI's copies, to center. What was sent stays known, for the new port.
    pub(super) fn rest_old_midi_out(&mut self) {
        self.play_all_on_gear(false);
    }

    /// MIDI Out is connected: its gear gets every filter and bend held now, once.
    pub(super) fn play_on_new_midi_out(&mut self) {
        self.queue_slot_bends();
        self.play_all_on_gear(true);
    }

    fn play_all_on_gear(&mut self, held: bool) {
        let copied = self.midi_internal_note_channels();
        let filters = self.slot_filters.on_gear(copied);
        let out = &mut self.pending_note_offs.midi;
        out.extend(filters.map(|(channel, controller, value)| {
            cc(channel, controller, if held { value } else { MIDDLE })
        }));
        self.slot_bends.play_on_gear(copied, held, out);
    }

    /// Send MIDI or a mute changed which slots are `copied`: gear that heard an internal slot's copy gets
    /// its filter back, and gear that hears one from now on gets the one held, as
    /// `runtime::internal_note_mirror` does with bends.
    pub(super) fn follow_send_midi(&mut self, copied: u16) {
        let changed = copied ^ self.midi_internal_note_channels();
        let mut left = [0; 2];
        for (slot, kinds) in self.slot_filters.0.iter().enumerate() {
            for (kind, sent) in kinds.iter().enumerate() {
                if sent.is_some_and(|sent| sent.place == Some(FilterPlace::Engine)) {
                    left[kind] |= changed & 1 << slot;
                }
            }
        }
        self.leave_channels(left);
    }
}

fn follow_lanes(events: &mut Vec<LinkEvent>, lanes: LayerLanes<'_>, kinds: [bool; 3]) {
    let mut tile = None;
    for index in (0..events.len()).rev() {
        match &mut events[index] {
            LinkEvent::Press(press) => tile = Some(TilePlace::of_intent(&press.intent)),
            LinkEvent::Control(control) if kinds[control.value.kind()] => {
                let kind = control.value.kind();
                match lane_values(tile, lanes).find(|value| value.kind() == kind) {
                    Some(value) => control.value = value,
                    None => {
                        events.remove(index);
                    }
                }
            }
            _ => {}
        }
    }
}

fn filter_control(slot: usize, kind: usize, value: u8) -> SlotControl {
    let slot = slot as u8;
    let value = [ControlValue::Cutoff, ControlValue::Resonance][kind](value);
    SlotControl { slot, value }
}

fn cc(channel: u8, controller: u8, value: u8) -> MusicalEvent {
    MusicalEvent::Cc {
        channel,
        controller,
        value,
    }
}

pub(super) fn slots_of(mask: u16) -> impl Iterator<Item = usize> {
    (0..INSTRUMENT_COUNT).filter(move |slot| mask >> slot & 1 == 1)
}
