use super::play_pages::{ActivePlayMode, PlayMode, PLAY_PAGES};
use super::*;
use crate::native_menu::section_labels::{BUILD_LABEL, LINK_LABEL, PLAY_LABEL, SHAPE_LABEL};

/// The one grid assignment a press stamps; entering one replaces any other.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum GridAssign {
    /// Stamps the FX the Play FX page shows as it is at each press.
    PlayFx,
    /// Stamps the instrument's Sample Slot as it is at each press.
    Sample {
        slot: usize,
    },
    /// Stamps the kit's selected Voice as it is at each press.
    Drum {
        slot: usize,
    },
    MidiDrum {
        slot: usize,
    },
    TriggerProbability(usize),
    DelayStamp(usize),
    NoteStamp(usize),
    ArpPattern(usize),
    /// Stamps the Tile Map as it is at each press.
    FaderTiles,
}

impl NativeRunner {
    /// Stamps a press into the active grid assignment; false when none is active.
    pub(super) fn handle_grid_assign_press(&mut self, x: usize, y: usize) -> bool {
        match self.grid_assign {
            None => return false,
            Some(GridAssign::PlayFx) => self.handle_play_fx_assignment_grid_press(x, y),
            Some(GridAssign::Sample { slot }) => {
                let sample_slot = self.assigned_sample_slot(slot);
                self.handle_sample_assignment_grid_press(slot, sample_slot, x, y);
            }
            Some(GridAssign::Drum { slot }) => {
                let voice = self.assigned_drum_voice(slot);
                self.handle_drum_assignment_grid_press(slot, voice, x, y);
            }
            Some(GridAssign::MidiDrum { slot }) => {
                self.handle_midi_drum_assignment_grid_press(slot, x, y);
            }
            Some(GridAssign::TriggerProbability(layer)) => {
                self.handle_trigger_probability_grid_press(layer, x, y);
            }
            Some(GridAssign::DelayStamp(layer)) => self.handle_delay_stamp_grid_press(layer, x, y),
            Some(GridAssign::NoteStamp(layer)) => self.handle_note_stamp_grid_press(layer, x, y),
            Some(GridAssign::ArpPattern(layer)) => self.handle_arp_pattern_grid_press(layer, x, y),
            Some(GridAssign::FaderTiles) => self.handle_fader_tile_assignment_press(x, y),
        }
        true
    }

    /// The tiles a press stamps and, for a whole row or column, that line's toast word.
    pub(super) fn stamp_line_tiles(
        &self,
        x: usize,
        y: usize,
    ) -> (Vec<(usize, usize)>, Option<&'static str>) {
        if x >= GRID_WIDTH || y >= GRID_HEIGHT {
            (Vec::new(), None)
        } else if self.display.ui.combined_modifier_held {
            ((0..GRID_HEIGHT).map(|row| (x, row)).collect(), Some("col"))
        } else if self.display.ui.shift_held {
            (
                (0..GRID_WIDTH).map(|column| (column, y)).collect(),
                Some("row"),
            )
        } else {
            (vec![(x, y)], None)
        }
    }

    /// A line toast names the line instead of the slot, so `row -24 +100c Base` still fits.
    pub(super) fn show_stamp_toast(
        &mut self,
        cleared: bool,
        line: Option<&str>,
        slot: Option<String>,
        stamp: String,
    ) {
        let message = if cleared {
            line.map_or_else(|| "Cleared".into(), |line| format!("Cleared {line}"))
        } else {
            match line.map(str::to_owned).or(slot) {
                Some(target) => format!("{target} {stamp}"),
                None => stamp,
            }
        };
        self.show_toast(message);
    }

    fn handle_trigger_probability_grid_press(&mut self, layer_index: usize, x: usize, y: usize) {
        let (tiles, line) = self.stamp_line_tiles(x, y);
        if tiles.is_empty() {
            return;
        }
        let next = self.next_probability_state(layer_index, x, y);
        for (x, y) in tiles {
            self.set_probability_tile(layer_index, x, y, next);
        }
        self.mark_config_dirty();
        let pct = next.pct(&self.layers[layer_index].link);
        self.show_stamp_toast(false, line, None, format!("{pct}%"));
    }

    pub(super) fn next_probability_state(
        &self,
        layer_index: usize,
        x: usize,
        y: usize,
    ) -> TileProbability {
        self.layers
            .get(layer_index)
            .map(|layer| &layer.trigger_probability_map)
            .and_then(|map| map.get(y * GRID_WIDTH + x))
            .copied()
            .unwrap_or(TileProbability::Zero)
            .next()
    }

    pub(super) fn set_probability_tile(
        &mut self,
        layer_index: usize,
        x: usize,
        y: usize,
        value: TileProbability,
    ) {
        let Some(map) = self
            .layers
            .get_mut(layer_index)
            .map(|layer| &mut layer.trigger_probability_map)
        else {
            return;
        };
        if let Some(tile) = map.get_mut(y * GRID_WIDTH + x) {
            *tile = value;
        }
    }

    /// The Sample Slot a Sample Assign on instrument `slot` stamps now.
    pub(super) fn assigned_sample_slot(&self, slot: usize) -> usize {
        self.instruments
            .get(slot)
            .map_or(0, |instrument| instrument.selected_sample_slot)
    }

    /// The Voice a Drum Assign on instrument `slot` stamps now.
    pub(super) fn assigned_drum_voice(&self, slot: usize) -> u8 {
        self.drum_selected_voices.get(slot).copied().unwrap_or(0) as u8
    }

    pub(super) fn enter_root_group(&mut self, label: Option<&str>) {
        match label {
            Some(PLAY_LABEL) => {
                self.active_play_mode = ActivePlayMode::Page(self.play_mode);
            }
            Some(BUILD_LABEL) => {
                self.menu.state.cursor = self.active_layer_index.min(GRID_HEIGHT.saturating_sub(1));
                self.active_play_mode = ActivePlayMode::None;
            }
            Some(LINK_LABEL) => {
                let active_label = format!("L{}:", self.active_layer_index + 1);
                let _ = self.menu.focus_current_group_label(&active_label);
                self.active_play_mode = ActivePlayMode::None;
            }
            Some(SHAPE_LABEL) | Some("System") => {
                self.active_play_mode = ActivePlayMode::None;
            }
            _ => {}
        }
    }

    pub(super) fn enter_nested_group(
        &mut self,
        stack_depth_before: usize,
        label: Option<&str>,
    ) -> Result<(), String> {
        if stack_depth_before == 1 {
            if let Some(label) = label {
                if let Some(mode) = play_mode_from_page_label(label) {
                    self.play_mode = mode;
                    self.active_play_mode = ActivePlayMode::Page(self.play_mode);
                    return Ok(());
                }
                if let Some(layer) = label
                    .strip_prefix('L')
                    .and_then(|rest| rest.split(':').next())
                {
                    if let Ok(index) = layer.parse::<usize>() {
                        self.select_active_layer(index.saturating_sub(1))?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn play_mode_from_page_label(label: &str) -> Option<PlayMode> {
    PLAY_PAGES
        .iter()
        .find(|page| page.label == label)
        .map(|page| page.mode)
}
