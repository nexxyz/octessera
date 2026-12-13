//! A layer's note stamps: in Stamp mode each tile plays the note stamped on it at its stamp's
//! velocity level, whatever the scale, and an unstamped tile plays nothing. Link > Note Mapping >
//! Assign paints the Tile Note and Tile Level on tiles as Sample Assign does.

use super::led_color::LedColor;
use super::overlays::stamp_level_color;
use super::tile_stamp::level_toast_name;
use super::{NativeRunner, PitchDto, GRID_HEIGHT, GRID_WIDTH};
use crate::native_menu::format_values::format_note_with_midi;
use crate::native_menu::{NativeMenuModel, TILE_STAMP_LEVELS};
use platform_core::StampedNote;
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

/// A stamp's velocity: Base plays the trigger's, High, Medium and Low the layer's Vel Levels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum StampLevel {
    #[default]
    Base,
    High,
    Medium,
    Low,
}

impl StampLevel {
    /// In the order of the Tile Level options.
    pub(crate) const ALL: [Self; 4] = [Self::Base, Self::High, Self::Medium, Self::Low];

    /// Its saved name; Base saves as null.
    pub(crate) const fn wire_name(self) -> Option<&'static str> {
        match self {
            Self::Base => None,
            Self::High => Some("high"),
            Self::Medium => Some("medium"),
            Self::Low => Some("low"),
        }
    }

    fn from_wire_name(value: Option<&str>) -> Self {
        Self::ALL
            .into_iter()
            .find(|level| level.wire_name() == value)
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NoteStamp {
    pub(crate) note: u8,
    pub(crate) level: StampLevel,
}

impl Default for NoteStamp {
    fn default() -> Self {
        Self {
            note: 60,
            level: StampLevel::Base,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NoteStamps {
    pub(crate) mode: NoteMode,
    /// What Assign stamps: the Tile Note and Tile Level rows.
    pub(crate) selected: NoteStamp,
    /// The High, Medium and Low velocities.
    pub(crate) velocity_levels: [u8; 3],
    /// Each tile's stamp, row-major from the lower left.
    pub(crate) tiles: [Option<NoteStamp>; TILE_COUNT],
}

impl Default for NoteStamps {
    fn default() -> Self {
        Self {
            mode: NoteMode::Scale,
            selected: NoteStamp::default(),
            velocity_levels: [120, 85, 45],
            tiles: [None; TILE_COUNT],
        }
    }
}

impl NoteStamps {
    /// Each tile's note and velocity as the layer's mapping plays them, `current` itself when it
    /// already holds them; None in Scale mode.
    pub(super) fn stamped_notes(
        &self,
        current: Option<&Arc<[Option<StampedNote>]>>,
    ) -> Option<Arc<[Option<StampedNote>]>> {
        if self.mode == NoteMode::Scale {
            return None;
        }
        let notes = self.tiles.iter().map(|tile| {
            tile.map(|stamp| StampedNote {
                note: stamp.note,
                velocity: self.velocity(stamp.level),
            })
        });
        Some(match current {
            Some(current) if current.iter().copied().eq(notes.clone()) => Arc::clone(current),
            _ => notes.collect(),
        })
    }

    /// The velocity of the level stamped on tile (`x`, `y`) in Stamp mode; None at Base, on an
    /// unstamped tile and in Scale mode.
    pub(crate) fn level_velocity_at(&self, x: usize, y: usize) -> Option<u8> {
        if self.mode == NoteMode::Scale {
            return None;
        }
        let stamp = self.tiles.get(y * GRID_WIDTH + x).copied().flatten()?;
        self.velocity(stamp.level)
    }

    fn velocity(&self, level: StampLevel) -> Option<u8> {
        let [high, medium, low] = self.velocity_levels;
        match level {
            StampLevel::Base => None,
            StampLevel::High => Some(high),
            StampLevel::Medium => Some(medium),
            StampLevel::Low => Some(low),
        }
    }

    /// `pitch`, the saved `link.pitch`, with the Mode, Tile Note and Level, Vel Levels and tile
    /// stamps.
    pub(super) fn with_payload(&self, mut pitch: Value) -> Value {
        let [high, medium, low] = self.velocity_levels;
        pitch["mode"] = json!(self.mode.wire_name());
        pitch["tileStamp"] = stamp_payload(self.selected);
        pitch["velocityLevels"] = json!({ "high": high, "medium": medium, "low": low });
        pitch["noteStamps"] = self
            .tiles
            .iter()
            .map(|tile| tile.map_or(Value::Null, stamp_payload))
            .collect();
        pitch
    }

    /// Takes the saved Tile Note and Level and tile stamps; the Mode and Vel Levels load as Link
    /// fields.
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

    /// Takes the Tile Note and Tile Level rows from the menu.
    pub(super) fn apply_menu_state(&mut self, menu: &NativeMenuModel, prefix: &str) -> bool {
        let before = self.selected;
        if let Some(note) = menu.number_for_key(&format!("{prefix}.pitch.tile.note")) {
            self.selected.note = note.clamp(0, 127) as u8;
        }
        if let Some(level) = menu
            .value_for_key(&format!("{prefix}.pitch.tile.level"))
            .and_then(|label| TILE_STAMP_LEVELS.iter().position(|option| *option == label))
        {
            self.selected.level = StampLevel::ALL[level];
        }
        self.selected != before
    }
}

fn stamp_payload(stamp: NoteStamp) -> Value {
    json!({ "note": stamp.note, "level": stamp.level.wire_name() })
}

fn stamp_from_payload(stamp: &super::NoteStampDto) -> NoteStamp {
    NoteStamp {
        note: stamp.note.map_or(60, |note| note.min(127)),
        level: StampLevel::from_wire_name(stamp.level.as_deref()),
    }
}

impl NativeRunner {
    /// A press stamps the Tile Note and Level on its tile, Shift on its row and Shift+Fn on its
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
        let text = format!(
            "{} {}",
            format_note_with_midi(i32::from(stamp.note)),
            level_toast_name(stamp.level.wire_name())
        );
        self.show_stamp_toast(clear, line, None, text);
        if layer_index == self.active_layer_index {
            self.refresh_active_mapping_config();
        }
        self.mark_config_dirty();
    }

    /// Tiles holding the Tile Note light by their level, tiles of other notes dim gray, unstamped
    /// tiles stay dark.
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
            let color = if stamp.note == stamps.selected.note {
                stamp_level_color(stamp.level.wire_name())
            } else {
                LedColor::SYSTEM.dim(3)
            };
            self.set_display_led(leds, index % GRID_WIDTH, index / GRID_WIDTH, color);
        }
    }
}
