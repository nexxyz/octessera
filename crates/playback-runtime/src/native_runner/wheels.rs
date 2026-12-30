//! The wheels of the MIDI keyboards: pitch wheel, mod wheel and channel pressure on channel n steer
//! the lanes and mapping slots of layer Ln's Link, as a tile's column, row and intensity do. A wheel
//! counts from its first move, plays at once on every instrument the layer's notes go to, and rests
//! when its keyboard goes; where it stands is live only, no part of the patch.

use super::lane_sources::LaneKind;
use super::link_events::LinkEvent;
use super::link_retarget::{target_slots, LinkRouting};
use super::midi_cc_in::cc_normalized;
use super::modulation::source::ModulationAxis;
use super::modulation::tile_routing::{lane_values, wheel_bend, LayerLanes, TilePlace};
use super::slot_control::{ControlValue, SlotControl};
use super::{NativeRunner, INSTRUMENT_COUNT, LAYER_COUNT};
use crate::runtime::{MidiControlChange, CHANNEL_PRESSURE, PITCH_BEND};

const MOD_WHEEL: u8 = 1;
const WHEEL_COUNT: usize = ModulationAxis::ALL.len() - ModulationAxis::PitchWheel as usize;

/// Where each wheel of a layer's keyboard stands, 0 to 1 with its middle at one half; none until it
/// first moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct WheelPositions([Option<f64>; WHEEL_COUNT]);

impl WheelPositions {
    /// Where `source` stands; none too for a source that is no wheel.
    pub(super) fn position(&self, source: ModulationAxis) -> Option<f64> {
        self.0[source.wheel()?]
    }
}

/// The wheel a MIDI message moves.
fn wheel_of(change: &MidiControlChange) -> Option<ModulationAxis> {
    match change.controller {
        PITCH_BEND => Some(ModulationAxis::PitchWheel),
        MOD_WHEEL => Some(ModulationAxis::ModWheel),
        CHANNEL_PRESSURE => Some(ModulationAxis::Pressure),
        _ => None,
    }
}

impl NativeRunner {
    /// A wheel of the keyboard on `change`'s channel moves, with Notes In on: its Bend, Filter
    /// Cutoff, Filter Res and Slots follow at once, its Velocity from the next note on.
    pub(super) fn move_wheel(&mut self, change: &MidiControlChange) {
        let layer_index = usize::from(change.channel);
        let Some(wheel) = wheel_of(change).filter(|_| self.midi.notes_in) else {
            return;
        };
        let Some(layer) = self.layers.get_mut(layer_index) else {
            return;
        };
        let value = if wheel == ModulationAxis::PitchWheel {
            change.bend14()
        } else {
            u16::from(change.value)
        };
        let position = cc_normalized(change.controller, value);
        if let Some(index) = wheel.wheel() {
            layer.wheels.0[index] = Some(position);
        }
        self.queue_slot_bends();
        self.send_wheel_filter(layer_index, wheel);
        if self.move_layer_slots(layer_index, wheel, Some(position as f32)) {
            self.apply_moved_sources();
        }
    }

    /// The Filter Cutoff and Filter Res `wheel` has a lane of, as the layer's lanes of that kind
    /// give them together for the tile it played last, on every instrument its notes go to. Its
    /// hits still waiting on a Delay Stamp land with the new values.
    fn send_wheel_filter(&mut self, layer_index: usize, wheel: ModulationAxis) {
        let layer = &self.layers[layer_index];
        let own = layer.link.lanes(wheel).map(|lane| lane.enabled);
        let follows = |value: &ControlValue| match value {
            ControlValue::Cutoff(_) => own[LaneKind::FilterCutoff as usize],
            ControlValue::Resonance(_) => own[LaneKind::FilterResonance as usize],
            ControlValue::Bend(_) => false,
        };
        let slots = target_slots(&layer.link);
        for value in lane_values(layer.played_tile, layer.lanes()).filter(follows) {
            for slot in (0..INSTRUMENT_COUNT as u8).filter(|slot| slots >> slot & 1 == 1) {
                let control = SlotControl { slot, value };
                if let Some(place) = control.place(&self.instruments) {
                    control.send_filter(place, &mut self.pending_note_offs);
                }
            }
        }
        let lanes = layer.lanes();
        if let Some(waiting) = self.delayed_link_events.get_mut(layer_index) {
            for entry in waiting {
                follow_wheels(&mut entry.events, lanes, follows);
            }
        }
    }

    /// The share of its Bend Range the wheels bend each instrument by: every layer whose notes go
    /// there adds its own.
    pub(super) fn wheel_bends(&self) -> [f32; INSTRUMENT_COUNT] {
        let mut bends = [0.0; INSTRUMENT_COUNT];
        for layer in &self.layers {
            let bend = wheel_bend(layer.lanes());
            if bend != 0.0 {
                let slots = target_slots(&layer.link);
                for (slot, slot_bend) in bends.iter_mut().enumerate() {
                    if slots >> slot & 1 == 1 {
                        *slot_bend += bend;
                    }
                }
            }
        }
        bends
    }

    /// The wheels at rest, as if they had never moved: Reset All Controllers on `channel`, the
    /// keyboard going, or a Panic, on every channel when `channel` is none. Their lanes give the
    /// bend and the filter back; a mapping slot lets go of its target, which keeps the value it set.
    pub(super) fn rest_wheels(&mut self, channel: Option<u8>) {
        self.rest_wheel_lanes(channel);
        let mut moved = false;
        for layer in 0..LAYER_COUNT {
            if channel.is_none_or(|channel| usize::from(channel) == layer) {
                for wheel in ModulationAxis::ALL {
                    if wheel.wheel().is_some() {
                        moved |= self.clear_layer_slots(layer, wheel);
                    }
                }
            }
        }
        if moved {
            self.apply_moved_sources();
        }
    }

    /// The lanes of the wheels at rest: the instruments get their bend and filter back, their
    /// filter unless another lane still moves it.
    pub(super) fn rest_wheel_lanes(&mut self, channel: Option<u8>) {
        for index in 0..self.layers.len() {
            let layer = &mut self.layers[index];
            if channel.is_some_and(|channel| usize::from(channel) != index)
                || layer.wheels == WheelPositions::default()
            {
                continue;
            }
            let before = LinkRouting::of(layer);
            layer.wheels = WheelPositions::default();
            let after = LinkRouting::of(layer);
            let lanes = layer.lanes();
            if let Some(waiting) = self.delayed_link_events.get_mut(index) {
                for entry in waiting {
                    follow_wheels(&mut entry.events, lanes, |value| {
                        !matches!(value, ControlValue::Bend(_))
                    });
                }
            }
            self.give_back_left_lanes(&before, &after);
        }
        self.queue_slot_bends();
    }
}

/// Gives the filter values in `events` that `follows` names the value `lanes` have now for the
/// tile of the press each rides with, and drops one no lane gives any more.
fn follow_wheels(
    events: &mut Vec<LinkEvent>,
    lanes: LayerLanes<'_>,
    follows: impl Fn(&ControlValue) -> bool,
) {
    let mut tile = None;
    for index in (0..events.len()).rev() {
        match &mut events[index] {
            LinkEvent::Press(press) => tile = Some(TilePlace::of_intent(&press.intent)),
            LinkEvent::Control(control) if follows(&control.value) => {
                let kind = std::mem::discriminant(&control.value);
                let now =
                    lane_values(tile, lanes).find(|value| std::mem::discriminant(value) == kind);
                match now {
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
