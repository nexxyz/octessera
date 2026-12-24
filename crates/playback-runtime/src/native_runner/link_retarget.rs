//! A change to a layer's Link, from the menu or a binding, lands here with the Link's routing as
//! it was before the edit. A change to where the layer's presses and releases go (a row's
//! instrument or action, Scan Mode, Axis, Sections or Lanes, the Arp turned on or off, the gate
//! closing) drains the instruments the old note-on rows and Live Inst played; a Live Inst change
//! lets up only the layer's live keys; a Scan Dir flip turns the line round. Other Arp edits
//! leave its pools going: each turn plays the Arp as it is then; a Mode or Octaves change only
//! forgets where the note played last sorts, as the new order ranks notes another way.

use super::{
    scan_line_strategy, ArpMode, NativeLinkLayer, NativeRunner, ScanAxis, ScanDirection, ScanLanes,
    ScanMode, TriggerAction, TriggerProbabilityMode,
};
use platform_core::{NativeBehavior, PlayStyle};
use realtime_engine::synth::{FILTER_CUTOFF_CC, FILTER_RESONANCE_CC};

/// What of a layer's Link decides where its presses and releases go; cheap to copy before an
/// edit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LinkRouting {
    rows: [(usize, TriggerAction); 3],
    live_slot: usize,
    note_preview: bool,
    scan_mode: ScanMode,
    scan_axis: ScanAxis,
    scan_direction: ScanDirection,
    scan_sections: u8,
    scan_lanes: ScanLanes,
    arp_mode: ArpMode,
    arp_octaves: u8,
    gate: TriggerProbabilityMode,
    /// Whether an X, Y or Intensity lane is on: Filter Cutoff, Filter Res and Bend.
    lanes_on: [bool; 3],
}

impl LinkRouting {
    pub(super) fn of(link: &NativeLinkLayer) -> Self {
        Self {
            rows: [
                (link.activate.slot, link.activate.action),
                (link.stable.slot, link.stable.action),
                (link.deactivate.slot, link.deactivate.action),
            ],
            live_slot: link.live_slot,
            note_preview: link.note_preview,
            scan_mode: link.scan_mode,
            scan_axis: link.scan_axis,
            scan_direction: link.scan_direction,
            scan_sections: link.scan_sections,
            scan_lanes: link.scan_lanes,
            arp_mode: link.arp.mode,
            arp_octaves: link.arp.octave_spread,
            gate: link.trigger_probability_mode,
            lanes_on: [
                [
                    link.x.filter_cutoff,
                    link.y.filter_cutoff,
                    link.intensity.filter_cutoff,
                ],
                [
                    link.x.filter_resonance,
                    link.y.filter_resonance,
                    link.intensity.filter_resonance,
                ],
                [link.x.bend, link.y.bend, link.intensity.bend],
            ]
            .map(|lanes| lanes.iter().any(|lane| lane.enabled)),
        }
    }

    /// The scan the line ran on, as the engine reads it.
    fn scan_strategy(&self) -> platform_core::TickStrategy {
        scan_line_strategy(
            self.scan_axis,
            self.scan_direction,
            self.scan_sections,
            false,
        )
    }

    /// Whether going to `after` moves where the layer's presses and releases go.
    fn retargets(&self, after: &Self) -> bool {
        let lanes = |routing: &Self| {
            (
                routing.scan_mode,
                routing.scan_axis,
                routing.scan_sections,
                routing.scan_lanes,
                routing.arp_mode == ArpMode::None,
            )
        };
        self.rows != after.rows || lanes(self) != lanes(after)
    }

    fn closes_gate(&self, after: &Self) -> bool {
        self.gate != TriggerProbabilityMode::Zero && after.gate == TriggerProbabilityMode::Zero
    }

    /// The instrument slots the On, Hold and Off rows and Live Inst play notes on, as a bit mask.
    fn target_slots(&self) -> u16 {
        self.rows
            .iter()
            .filter(|(_, action)| *action == TriggerAction::NoteOn)
            .map(|(slot, _)| *slot)
            .chain([self.live_slot])
            .fold(0, |slots, slot| {
                slots
                    | u32::try_from(slot)
                        .ok()
                        .and_then(|slot| 1_u16.checked_shl(slot))
                        .unwrap_or(0)
            })
    }
}

impl NativeRunner {
    /// Follows a change of layer `index`'s Link from `before`.
    pub(super) fn apply_link_change(&mut self, index: usize, before: LinkRouting) {
        let Some(layer) = self.layers.get_mut(index) else {
            return;
        };
        let after = LinkRouting::of(&layer.link);
        let primed_before =
            super::algorithm::primed_at_play(layer.engine.behavior(), before.scan_mode);
        if before.scan_direction != after.scan_direction && before.scan_mode == ScanMode::Scanning {
            layer.engine.turn_scan_line_round(&before.scan_strategy());
            // The layer's step count turns with it, so an engine rebuilt from it keeps the line.
            let tick = layer.engine.interpretation_tick() as u64;
            if let Some(layer_tick) = self.transport.layer_ticks.get_mut(index) {
                *layer_tick = tick;
            }
        }
        if before.closes_gate(&after) {
            layer.trigger_gate_restore_mode = Some(before.gate);
        } else if after.gate != TriggerProbabilityMode::Zero {
            layer.trigger_gate_restore_mode = None;
        }
        if (before.arp_mode, before.arp_octaves) != (after.arp_mode, after.arp_octaves) {
            for pool in &mut self.link_arp.pools[index] {
                pool.played = None;
                pool.turned = false;
            }
        }
        if before.live_slot != after.live_slot {
            self.let_up_layer_live_keys(index);
            self.queue_slot_bends();
        }
        if before.retargets(&after) {
            self.drain_layer_notes(index, before.target_slots());
        } else if before.closes_gate(&after) {
            self.drain_layer_for_closed_gate(index, before.target_slots());
        }
        self.follow_play_origin(index, primed_before);
        self.queue_slot_bends();
        let off = |kind: usize| before.lanes_on[kind] && !after.lanes_on[kind];
        if off(0) || off(1) || off(2) {
            self.neutralize_lanes(before.target_slots(), [off(0), off(1), off(2)]);
        }
        let left = before.target_slots() & !after.target_slots();
        let kept = |kind: usize| before.lanes_on[kind] && after.lanes_on[kind];
        if left != 0 && (kept(0) || kept(1) || kept(2)) {
            self.neutralize_lanes(left, [kept(0), kept(1), kept(2)]);
        }
    }

    /// A lane switched off, or the `slots` its layer no longer plays, give their latched value
    /// back, each kind unless a lane of that kind still reaches the slot: Filter Cutoff and Res
    /// forget their CC on an internal slot, and Bend goes back to the slot's own bend. Gear on a
    /// MIDI channel gets that CC, 74 or 71, at 64, the middle, once per channel, from a MIDI Inst.
    /// or MIDI Drum on it or an internal slot Send MIDI copies there, and not while a lane of that
    /// kind still plays another slot on that channel. An Off slot gets no filter CC.
    fn neutralize_lanes(&mut self, slots: u16, [cutoff, resonance, bend]: [bool; 3]) {
        let reached = [0, 1, 2].map(|kind| self.lane_reached_slots(kind));
        let copied = self.midi_internal_note_channels();
        let driven = [0, 1].map(|kind| {
            (0..super::INSTRUMENT_COUNT)
                .filter(|slot| reached[kind] >> slot & 1 == 1)
                .filter_map(|slot| self.filter_destination(slot, copied)?.1)
                .fold(0u16, |channels, channel| channels | 1 << channel)
        });
        let mut reset = [0u16; 2];
        for slot in (0..super::INSTRUMENT_COUNT).filter(|slot| slots >> slot & 1 == 1) {
            let free = |kind: usize| reached[kind] >> slot & 1 == 0;
            for (kind, on, controller) in [
                (0, cutoff, FILTER_CUTOFF_CC),
                (1, resonance, FILTER_RESONANCE_CC),
            ] {
                if on && free(kind) {
                    let busy = driven[kind] | reset[kind];
                    reset[kind] |= self.neutralize_filter_cc(slot, controller, busy, copied);
                }
            }
            if bend && free(2) {
                self.forget_lane_bend(slot);
            }
        }
    }

    /// The slots a lane of `kind` (Filter Cutoff, Filter Res, Bend) reaches on any layer.
    fn lane_reached_slots(&self, kind: usize) -> u16 {
        self.layers
            .iter()
            .map(|layer| LinkRouting::of(&layer.link))
            .filter(|routing| routing.lanes_on[kind])
            .fold(0u16, |mask, routing| mask | routing.target_slots())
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
                controller: realtime_engine::synth::FORGET_FILTER_CC,
                value: controller,
            });
        }
        claimed.map_or(0, |channel| 1 << channel)
    }

    /// A layer that picks `behavior` takes its play style's scan setup and Note Preview: a grid
    /// sequencer scans with a line moving left to right and previews presses, a generative world
    /// plays directly and previews them, immediate play and games play directly and leave a press
    /// to the behavior; Scan Dir starts forward. All stay editable until the next behavior pick;
    /// a patch load keeps the saved values.
    pub(super) fn apply_behavior_link_defaults(&mut self, index: usize, behavior: NativeBehavior) {
        let Some(link) = self.layers.get_mut(index).map(|layer| &mut layer.link) else {
            return;
        };
        let before = LinkRouting::of(link);
        let style = behavior.play_style();
        link.scan_mode = if style == PlayStyle::GridSequencer {
            link.scan_axis = ScanAxis::Columns;
            ScanMode::Scanning
        } else {
            ScanMode::None
        };
        link.scan_direction = ScanDirection::Forward;
        link.note_preview = matches!(style, PlayStyle::GridSequencer | PlayStyle::Generative);
        if LinkRouting::of(link) == before {
            return;
        }
        self.apply_link_change(index, before);
        let sense = &self.layers[index].link;
        self.menu.show_link_scanning_rows(index, sense);
        self.menu.set_bool_value_for_key(
            &format!("layers.{index}.link.notePreview"),
            sense.note_preview,
        );
        if index == self.active_layer_index {
            self.refresh_active_mapping_config();
            self.refresh_active_interpretation_profile();
        }
    }
}

/// The instrument slots `link`'s On, Hold and Off rows and Live Inst play notes on, as a bit
/// mask.
pub(super) fn target_slots(link: &NativeLinkLayer) -> u16 {
    LinkRouting::of(link).target_slots()
}
