//! A Link change that moves which pitch a tile plays (Root, Set, 1st Note, Low/High Note, Pitch
//! Steps, Range, a section restart, or a modulation of one; in Stamp mode a tile stamped or
//! cleared with another note; a Mode switch) releases every key the instruments of the layer's
//! note-on rows hold, at the layer's next step or press, before the engine steps; on a layer
//! whose Arp is on, in Scale mode before and after, its held keys stay down at their tiles' new
//! pitches (see `link_arp_repitch`), and otherwise the layer drains. A change that
//! leaves every pitch where it was, such as an LFO tick that lands on the same Root, or a stamp's
//! new level, releases nothing. The comparison reads exactly what the layer engine maps pitches
//! from: in Scale mode its mapping's pitch fields and the degree layout of its interpretation
//! profile, in Stamp mode each tile's stamped note.

use super::{NativeRunner, GRID_HEIGHT, GRID_WIDTH};
use platform_core::{DegreeLayout, MappingConfig, RangeMode};

/// What a layer's pitches followed when it last played.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PitchMapping {
    base_midi_note: i32,
    starting_midi_note: i32,
    max_midi_note: i32,
    range_mode: RangeMode,
    row_step_degrees: i32,
    column_step_degrees: i32,
    scale: Vec<i32>,
    layout: DegreeLayout,
    stamped_notes: Option<Vec<Option<u8>>>,
}

fn stamped_notes(mapping: &MappingConfig) -> Option<Vec<Option<u8>>> {
    mapping.note_stamps.as_ref().map(|stamps| {
        stamps
            .iter()
            .map(|stamp| stamp.map(|stamp| stamp.note))
            .collect()
    })
}

impl PitchMapping {
    fn of(mapping: &MappingConfig, layout: DegreeLayout) -> Self {
        Self {
            base_midi_note: mapping.base_midi_note,
            starting_midi_note: mapping.starting_midi_note,
            max_midi_note: mapping.max_midi_note,
            range_mode: mapping.range_mode,
            row_step_degrees: mapping.row_step_degrees,
            column_step_degrees: mapping.column_step_degrees,
            scale: mapping.scale.clone(),
            layout,
            stamped_notes: stamped_notes(mapping),
        }
    }

    fn matches(&self, mapping: &MappingConfig, layout: DegreeLayout) -> bool {
        match (&self.stamped_notes, &mapping.note_stamps) {
            (None, None) => {}
            (Some(notes), Some(stamps)) => {
                return notes
                    .iter()
                    .copied()
                    .eq(stamps.iter().map(|stamp| stamp.map(|stamp| stamp.note)));
            }
            _ => return false,
        }
        (
            self.base_midi_note,
            self.starting_midi_note,
            self.max_midi_note,
            self.range_mode,
            self.row_step_degrees,
            self.column_step_degrees,
            self.layout,
        ) == (
            mapping.base_midi_note,
            mapping.starting_midi_note,
            mapping.max_midi_note,
            mapping.range_mode,
            mapping.row_step_degrees,
            mapping.column_step_degrees,
            layout,
        ) && self.scale == mapping.scale
    }
}

impl NativeRunner {
    /// The slots whose keys `layer_index` releases because its pitch mapping moved since it last
    /// played, with whether it maps through its scale both before and after, so each tile has a
    /// pitch to move to; None when it did not move, or when no row plays a note.
    pub(super) fn changed_pitch_mapping_targets(
        &mut self,
        layer_index: usize,
    ) -> Option<(u16, bool)> {
        let layer = self.layers.get_mut(layer_index)?;
        let mapping = layer.engine.mapping_config();
        let layout = DegreeLayout::of(
            GRID_WIDTH,
            GRID_HEIGHT,
            layer.engine.interpretation_profile(),
        );
        let moved = match &layer.pitch_mapping {
            Some(stored) if stored.matches(mapping, layout) => return None,
            Some(_) => true,
            None => false,
        };
        let scaled = mapping.note_stamps.is_none()
            && layer
                .pitch_mapping
                .as_ref()
                .is_some_and(|stored| stored.stamped_notes.is_none());
        layer.pitch_mapping = Some(PitchMapping::of(mapping, layout));
        moved
            .then(|| self.layer_target_slots(layer_index))
            .filter(|slots| *slots != 0)
            .map(|slots| (slots, scaled))
    }

    /// The instrument slots the layer's On, Hold and Off rows play notes on, as a bit mask.
    pub(super) fn layer_target_slots(&self, layer_index: usize) -> u16 {
        self.layers
            .get(layer_index)
            .map_or(0, |layer| super::link_retarget::target_slots(&layer.link))
    }
}
