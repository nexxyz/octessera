//! A layer's note stamps: in Stamp mode each tile plays the note stamped on it, whatever the
//! scale, and an unstamped tile plays nothing. Link > Note Mapping > Assign paints the Tile Note
//! on tiles as Sample Assign does.

use super::led_color::LedColor;
use super::{NativeRunner, PitchDto, GRID_HEIGHT, GRID_WIDTH};
use crate::native_menu::format_values::format_note_with_midi;
use crate::native_menu::NativeMenuModel;
use serde_json::{json, Value};
use std::sync::Arc;

const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;

platform_core::wire_name_enum! {
    /// How a layer's tiles find their notes: by the scale, or each by the note stamped on it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) enum NoteMode {
        #[default]
        Scale => "scale",
        Stamp => "stamp",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NoteStamps {
    pub(crate) mode: NoteMode,
    /// What Assign stamps: the Tile Note row.
    pub(crate) selected: u8,
    /// Each tile's stamped note, row-major from the lower left.
    pub(crate) tiles: [Option<u8>; TILE_COUNT],
}

impl Default for NoteStamps {
    fn default() -> Self {
        Self {
            mode: NoteMode::Scale,
            selected: 60,
            tiles: [None; TILE_COUNT],
        }
    }
}

impl NoteStamps {
    /// Each tile's note as the layer's mapping plays it, `current` itself when it already holds
    /// them; None in Scale mode.
    pub(super) fn stamped_notes(
        &self,
        current: Option<&Arc<[Option<u8>]>>,
    ) -> Option<Arc<[Option<u8>]>> {
        if self.mode == NoteMode::Scale {
            return None;
        }
        Some(match current {
            Some(current) if **current == self.tiles => Arc::clone(current),
            _ => Arc::from(self.tiles),
        })
    }

    /// `pitch`, the saved `link.pitch`, with the Mode, Tile Note and tile stamps.
    pub(super) fn with_payload(&self, mut pitch: Value) -> Value {
        pitch["mode"] = json!(self.mode.wire_name());
        pitch["tileStamp"] = stamp_payload(self.selected);
        pitch["noteStamps"] = self
            .tiles
            .iter()
            .map(|tile| tile.map_or(Value::Null, stamp_payload))
            .collect();
        pitch
    }

    /// Takes the saved Tile Note and tile stamps; the Mode loads as a Link field.
    pub(super) fn apply_payload(&mut self, pitch: &PitchDto) {
        if let Some(stamp) = &pitch.tile_stamp {
            self.selected = stamp_from_payload(stamp);
        }
        if let Some(tiles) = &pitch.note_stamps {
            for (tile, saved) in self.tiles.iter_mut().zip(tiles) {
                *tile = saved.as_ref().map(stamp_from_payload);
            }
        }
    }

    /// Takes the Tile Note row from the menu.
    pub(super) fn apply_menu_state(&mut self, menu: &NativeMenuModel, prefix: &str) -> bool {
        let before = self.selected;
        if let Some(note) = menu.number_for_key(&format!("{prefix}.pitch.tile.note")) {
            self.selected = note.clamp(0, 127) as u8;
        }
        self.selected != before
    }
}

fn stamp_payload(note: u8) -> Value {
    json!({ "note": note })
}

fn stamp_from_payload(stamp: &super::NoteStampDto) -> u8 {
    stamp.note.map_or(60, |note| note.min(127))
}

impl NativeRunner {
    /// A press stamps the Tile Note on its tile, Shift on its row and Shift+Fn on its
    /// column; a press whose tiles all hold exactly that stamp clears them.
    pub(super) fn handle_note_stamp_grid_press(&mut self, layer_index: usize, x: usize, y: usize) {
        let (tiles, line) = self.stamp_line_tiles(x, y);
        let Some(stamps) = self
            .layers
            .get_mut(layer_index)
            .map(|layer| &mut layer.link.note_stamps)
            .filter(|_| !tiles.is_empty())
        else {
            return;
        };
        let stamp = stamps.selected;
        let clear = tiles
            .iter()
            .all(|(x, y)| stamps.tiles[y * GRID_WIDTH + x] == Some(stamp));
        for (x, y) in tiles {
            stamps.tiles[y * GRID_WIDTH + x] = (!clear).then_some(stamp);
        }
        let text = format_note_with_midi(i32::from(stamp));
        self.show_stamp_toast(clear, line, None, text);
        if layer_index == self.active_layer_index {
            self.refresh_active_mapping_config();
        }
        self.mark_config_dirty();
    }

    /// Tiles holding the Tile Note light gray, tiles of other notes dim gray, unstamped tiles stay
    /// dark.
    pub(super) fn apply_note_stamp_overlay(&self, layer_index: usize, leds: &mut [LedColor]) {
        self.fill_leds(leds, LedColor::BLACK);
        let Some(stamps) = self
            .layers
            .get(layer_index)
            .map(|layer| &layer.link.note_stamps)
        else {
            return;
        };
        for (index, stamp) in stamps.tiles.iter().enumerate() {
            let Some(stamp) = stamp else {
                continue;
            };
            let color = if *stamp == stamps.selected {
                LedColor::SYSTEM
            } else {
                LedColor::SYSTEM.dim(3)
            };
            self.set_display_led(leds, index % GRID_WIDTH, index / GRID_WIDTH, color);
        }
    }
}
