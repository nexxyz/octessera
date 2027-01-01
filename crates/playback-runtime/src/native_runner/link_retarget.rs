//! A change to a layer's Link, from the menu or a binding, lands here with the Link's routing as
//! it was before the edit. A change to where the layer's presses and releases go (a row's
//! instrument or action, Scan Mode, Axis, Sections, Mapping or Lanes, the Arp turned on or off, the
//! gate closing) drains the instruments the old note-on rows played; a scan edit puts the scan
//! line in time.
//! Other Arp edits leave its pools going: each turn plays the Arp as it is then; a Mode or Octaves
//! change only forgets where the note played last sorts, as the new order ranks notes another way.

use super::algorithm::LayerClock;
use super::lane_sources::LaneKind;
use super::modulation::tile_routing::lane_average;
use super::slot_control::slots_of;
use super::{
    ArpMode, NativeLayer, NativeLinkLayer, NativeRunner, ScanAxis, ScanDirection, ScanLanes,
    ScanMapping, ScanMode, TriggerAction, TriggerProbabilityMode,
};
use platform_core::{NativeBehavior, PlayStyle};

/// What of a layer's Link decides where its presses and releases go; cheap to copy before an
/// edit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LinkRouting {
    rows: [(usize, TriggerAction); 3],
    note_preview: bool,
    scan_mode: ScanMode,
    scan_axis: ScanAxis,
    scan_sections: u8,
    scan_mapping: ScanMapping,
    scan_lanes: ScanLanes,
    arp_mode: ArpMode,
    arp_octaves: u8,
    gate: TriggerProbabilityMode,
    /// Whether a lane that averages moves them: Filter Cutoff, Filter Res and Bend. A wheel's lane
    /// does from the wheel's first move.
    lanes_on: [bool; 3],
    /// The Cutoff and Res lanes give where a moved wheel has a lane of them on.
    pub(super) wheel_filters: [Option<u8>; 2],
}

impl LinkRouting {
    pub(super) fn of(layer: &NativeLayer) -> Self {
        let link = &layer.link;
        let lanes = layer.lanes();
        Self {
            rows: event_rows(link),
            note_preview: link.note_preview,
            scan_mode: link.scan_mode,
            scan_axis: link.scan_axis,
            scan_sections: link.scan_sections,
            scan_mapping: link.scan_mapping,
            scan_lanes: link.scan_lanes,
            arp_mode: link.arp.mode,
            arp_octaves: link.arp.octave_spread,
            gate: link.trigger_probability_mode,
            lanes_on: [
                LaneKind::FilterCutoff,
                LaneKind::FilterResonance,
                LaneKind::Bend,
            ]
            .map(|kind| lanes.averaged_on(kind).next().is_some()),
            wheel_filters: [LaneKind::FilterCutoff, LaneKind::FilterResonance].map(|kind| {
                lanes
                    .averaged_on(kind)
                    .any(|(source, _)| source.wheel().is_some())
                    .then(|| lane_average(layer.played_tile, lanes, kind))
                    .flatten()
            }),
        }
    }

    /// Whether later sections play with the first one's mapping.
    fn repeats_mapping(&self) -> bool {
        self.scan_mode == ScanMode::Scanning
            && self.scan_sections > 1
            && self.scan_mapping == ScanMapping::Repeat
    }

    /// Whether going to `after` moves where the layer's presses and releases go.
    fn retargets(&self, after: &Self) -> bool {
        let lanes = |routing: &Self| {
            (
                routing.scan_mode,
                routing.scan_axis,
                routing.scan_sections,
                routing.repeats_mapping(),
                routing.scan_lanes,
                routing.arp_mode == ArpMode::None,
            )
        };
        self.rows != after.rows || lanes(self) != lanes(after)
    }

    fn closes_gate(&self, after: &Self) -> bool {
        self.gate != TriggerProbabilityMode::Zero && after.gate == TriggerProbabilityMode::Zero
    }

    /// Of Cutoff, Res and Bend, those whose lanes are all off by `after`, or for the first two their
    /// wheels' lanes.
    fn lanes_gone(&self, after: &Self) -> [bool; 3] {
        let wheel_gone = |kind: usize| {
            let filter = |routing: &Self| routing.wheel_filters.get(kind).copied().flatten();
            filter(self).is_some() && filter(after).is_none()
        };
        [0, 1, 2].map(|kind| self.lanes_on[kind] && !after.lanes_on[kind] || wheel_gone(kind))
    }

    /// The instrument slots the On, Hold and Off rows play notes on, as a bit mask.
    pub(super) fn target_slots(&self) -> u16 {
        noted_slots(&self.rows)
    }
}

impl NativeRunner {
    /// Follows a change of layer `index`'s Link from `before`.
    pub(super) fn apply_link_change(&mut self, index: usize, before: LinkRouting) {
        let Some(layer) = self.layers.get_mut(index) else {
            return;
        };
        if !layer.keeps_played_tile() {
            layer.played_tile = None;
        }
        let after = LinkRouting::of(layer);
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
        if before.retargets(&after) {
            self.drain_layer_notes(index, before.target_slots());
        } else if before.closes_gate(&after) {
            self.drain_layer_for_closed_gate(index, before.target_slots());
        }
        if after.scan_mode == ScanMode::Scanning {
            self.count_in_time(index, LayerClock::Line);
        }
        self.drop_presses_without_a_part(index);
        self.queue_slot_bends();
        let entered = after.target_slots() & !before.target_slots();
        for kind in 0..2 {
            if after.wheel_filters[kind].is_some() {
                let changed = before.wheel_filters[kind] != after.wheel_filters[kind];
                let slots = if changed { u16::MAX } else { entered };
                self.send_layer_filters(index, slots, [kind == 0, kind == 1]);
                self.waiting_hits_follow(index, [0, 1, 2].map(|of| changed && of == kind));
            }
        }
        self.give_back_left_lanes(&[(index, before, after)]);
    }

    /// The layers of `changes` went from the first routing to the second, together: lanes that moved a
    /// filter or bend before and not after let go of it on every slot their layer played and in its
    /// waiting hits, and the others on the slots it no longer plays.
    pub(super) fn give_back_left_lanes(&mut self, changes: &[(usize, LinkRouting, LinkRouting)]) {
        let mut let_go = [0; 3];
        for (index, before, after) in changes {
            let gone = before.lanes_gone(after);
            self.waiting_hits_follow(*index, gone);
            let left = before.target_slots() & !after.target_slots();
            for kind in (0..3).filter(|kind| before.lanes_on[*kind]) {
                let_go[kind] |= if gone[kind] {
                    before.target_slots()
                } else {
                    left
                };
            }
        }
        let [cutoff, resonance, bend] = let_go;
        self.let_filters_go([cutoff, resonance]);
        for slot in slots_of(bend) {
            if !self.bend_lane_reaches(slot) {
                self.forget_lane_bend(slot);
            }
        }
    }

    fn bend_lane_reaches(&self, slot: usize) -> bool {
        self.layers.iter().any(|layer| {
            target_slots(&layer.link) >> slot & 1 == 1
                && layer.lanes().averaged_on(LaneKind::Bend).next().is_some()
        })
    }

    /// A layer that picks `behavior` takes its play style's scan setup and Note Preview: a grid
    /// sequencer scans with a line moving left to right and previews presses, a generative world
    /// plays directly and previews them, immediate play and games play directly and leave a press
    /// to the behavior; Scan Dir starts forward. All stay editable until the next behavior pick;
    /// a patch load keeps the saved values.
    pub(super) fn apply_behavior_link_defaults(&mut self, index: usize, behavior: NativeBehavior) {
        let Some(layer) = self.layers.get_mut(index) else {
            return;
        };
        let before = LinkRouting::of(layer);
        layer.waiting_page = None;
        let link = &mut layer.link;
        let style = behavior.play_style();
        link.scan_mode = if style == PlayStyle::GridSequencer {
            link.scan_axis = ScanAxis::Columns;
            ScanMode::Scanning
        } else {
            ScanMode::None
        };
        link.scan_direction = ScanDirection::Forward;
        link.note_preview = behavior.previews_presses();
        self.apply_link_change(index, before);
        let sense = &self.layers[index].link;
        self.menu.show_link_scanning_rows(index, sense);
        self.menu.set_bool_value_for_key(
            &format!("layers.{index}.link.notePreview"),
            sense.note_preview,
        );
        self.refresh_layer_link(index);
    }
}

/// The instrument slots `link`'s On, Hold and Off rows play notes on, as a bit mask.
pub(super) fn target_slots(link: &NativeLinkLayer) -> u16 {
    noted_slots(&event_rows(link))
}

/// The instrument and action of `link`'s On, Hold and Off rows.
fn event_rows(link: &NativeLinkLayer) -> [(usize, TriggerAction); 3] {
    [link.activate, link.stable, link.deactivate].map(|event| (event.slot, event.action))
}

fn noted_slots(rows: &[(usize, TriggerAction); 3]) -> u16 {
    rows.iter()
        .filter(|(_, action)| *action == TriggerAction::NoteOn)
        .fold(0, |slots, (slot, _)| {
            slots
                | u32::try_from(*slot)
                    .ok()
                    .and_then(|slot| 1_u16.checked_shl(slot))
                    .unwrap_or(0)
        })
}
