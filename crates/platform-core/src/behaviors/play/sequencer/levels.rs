//! The sequencer's tile levels. Each lit tile names a level, Low, Med or High, never a raw
//! value, so moving a level row moves every tile at that level. The Levels row picks whether
//! the levels play (Low/Med/High) or every lit tile plays the Intensity row (On/Off); either way
//! the tiles keep the level they name and the rows their values.
use crate::behavior::{BehaviorConfigItem, ShownWhile};
use crate::behaviors::native_impl::config_items::{enum_item, number_item};
use crate::behaviors::native_impl::state_codec::{number_field, text_field};
use crate::palette;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A tile's stored level: off (unlit), then Low, Med and High.
pub const OFF: u8 = 0;
const LOW: u8 = 1;
pub const MED: u8 = 2;
const HIGH: u8 = 3;

const MODES: &[&str] = &["on_off", "low_med_high"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LevelMode {
    #[default]
    OnOff,
    LowMedHigh,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelRows {
    #[serde(rename = "levelMode")]
    pub mode: LevelMode,
    /// What every lit tile plays in On/Off.
    pub intensity: u8,
    #[serde(rename = "levelLow")]
    pub low: u8,
    #[serde(rename = "levelMed")]
    pub med: u8,
    #[serde(rename = "levelHigh")]
    pub high: u8,
}

impl Default for LevelRows {
    fn default() -> Self {
        Self {
            mode: LevelMode::OnOff,
            intensity: 96,
            low: 64,
            med: 96,
            high: 127,
        }
    }
}

impl LevelRows {
    pub const KEYS: [&'static str; 5] = [
        "levelMode",
        "intensity",
        "levelLow",
        "levelMed",
        "levelHigh",
    ];

    pub fn config_items() -> Vec<BehaviorConfigItem> {
        let row_in = |mode, key, label| BehaviorConfigItem {
            shown_while: Some(ShownWhile::Picked {
                field: "levelMode",
                option: mode,
            }),
            ..number_item(key, label, 0, 127, 1)
        };
        vec![
            enum_item("levelMode", "Levels", MODES),
            row_in("on_off", "intensity", "Intensity"),
            row_in("low_med_high", "levelLow", "Low"),
            row_in("low_med_high", "levelMed", "Med"),
            row_in("low_med_high", "levelHigh", "High"),
        ]
    }

    /// The rows a save or config holds, each unreadable one at its default.
    pub fn read(data: &Value) -> LevelRows {
        let defaults = LevelRows::default();
        let number = |key, default: u8| number_field(data, key, u64::from(default), 0, 127) as u8;
        LevelRows {
            mode: match text_field(data, "levelMode") {
                Some("low_med_high") => LevelMode::LowMedHigh,
                _ => LevelMode::OnOff,
            },
            intensity: number("intensity", defaults.intensity),
            low: number("levelLow", defaults.low),
            med: number("levelMed", defaults.med),
            high: number("levelHigh", defaults.high),
        }
    }

    /// Sets the row `key` to `value`, already fitted to the row; false for no such row.
    pub fn set(&mut self, key: &str, value: &Value) -> bool {
        if !LevelRows::KEYS.contains(&key) {
            return false;
        }
        let mut data = serde_json::to_value(&*self).unwrap_or_default();
        data[key] = value.clone();
        *self = LevelRows::read(&data);
        true
    }

    /// Leaves out of a save every row at its default, so a pattern that never touched them saves
    /// as before the rows existed.
    pub fn strip_defaults(&self, object: &mut Map<String, Value>) {
        let defaults = serde_json::to_value(LevelRows::default()).unwrap_or_default();
        for key in LevelRows::KEYS {
            if object.get(key) == defaults.get(key) {
                object.remove(key);
            }
        }
    }

    /// The intensity a tile at level `code` plays: its level's in Low/Med/High, Intensity in
    /// On/Off. An unlit tile plays Med or Intensity, for an Off mapped to a note.
    pub fn tile_intensity(&self, code: u8) -> u8 {
        match (self.mode, code) {
            (LevelMode::OnOff, _) => self.intensity,
            (_, LOW) => self.low,
            (_, HIGH) => self.high,
            _ => self.med,
        }
    }

    /// The level a press steps a tile at `code` to: off, Med, High, Low and off again in
    /// Low/Med/High, off and Med in On/Off.
    pub fn after_press(&self, code: u8) -> u8 {
        match (self.mode, code) {
            (_, OFF) => MED,
            (LevelMode::LowMedHigh, MED) => HIGH,
            (LevelMode::LowMedHigh, HIGH) => LOW,
            _ => OFF,
        }
    }
}

/// Every lit tile's level fitted to 1..=3, a missing one at Med, and every unlit tile off.
pub fn fitted(tiles: &[bool], levels: &[u8]) -> Vec<u8> {
    tiles
        .iter()
        .enumerate()
        .map(|(index, lit)| match levels.get(index).copied() {
            _ if !lit => OFF,
            Some(code @ LOW..=HIGH) => code,
            _ => MED,
        })
        .collect()
}

/// The lit color of a tile at level `code` in Low/Med/High: the palette's soft-to-strong ramp,
/// Low green, Med yellow and High magenta.
pub fn color(code: u8) -> [u8; 3] {
    match code {
        LOW => palette::LEVEL_LOW,
        HIGH => palette::LEVEL_HIGH,
        _ => palette::LEVEL_MEDIUM,
    }
}

/// Whether a save may leave the levels out: every lit tile at Med, as a save from before levels
/// loads.
pub fn all_default(levels: &[u8]) -> bool {
    levels.iter().all(|code| matches!(*code, OFF | MED))
}
