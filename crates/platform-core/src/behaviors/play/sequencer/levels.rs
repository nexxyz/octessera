//! The sequencer's tile levels. Each lit tile names a level, Low, Med or High, never a raw
//! value, so moving a level row moves every tile at that level. The Levels row picks whether
//! the levels play (Low/Med/High) or every lit tile plays the On Level (On/Off); either way the
//! tiles keep the level they name.
use crate::behavior::BehaviorConfigItem;
use crate::behaviors::native_impl::config_items::{enum_item, number_item};
use crate::behaviors::native_impl::state_codec::{number_field, text_field};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A tile's stored level: off (unlit), then Low, Med and High.
pub const OFF: u8 = 0;
pub const MED: u8 = 2;
const HIGH: u8 = 3;

const MODES: &[&str] = &["on_off", "low_med_high"];
const LEVELS: &[&str] = &["low", "med", "high"];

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
    /// The level an on tile plays in On/Off, and the level a tap switches a tile on at.
    #[serde(rename = "onLevel")]
    pub on_level: String,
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
            on_level: "med".into(),
            low: 64,
            med: 96,
            high: 127,
        }
    }
}

impl LevelRows {
    pub const KEYS: [&'static str; 5] =
        ["levelMode", "onLevel", "levelLow", "levelMed", "levelHigh"];

    pub fn config_items() -> Vec<BehaviorConfigItem> {
        vec![
            enum_item("levelMode", "Levels", MODES),
            enum_item("onLevel", "On Level", LEVELS),
            number_item("levelLow", "Low", 0, 127, 1),
            number_item("levelMed", "Med", 0, 127, 1),
            number_item("levelHigh", "High", 0, 127, 1),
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
            on_level: text_field(data, "onLevel")
                .filter(|level| LEVELS.contains(level))
                .unwrap_or("med")
                .into(),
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

    /// The level a tap switches a tile on at.
    pub fn on_code(&self) -> u8 {
        LEVELS
            .iter()
            .position(|level| *level == self.on_level)
            .map_or(MED, |index| index as u8 + 1)
    }

    fn value(&self, code: u8) -> u8 {
        match code {
            1 => self.low,
            HIGH => self.high,
            _ => self.med,
        }
    }

    /// The intensity a tile at level `code` plays: its level's in Low/Med/High, the On Level's
    /// in On/Off. An unlit tile plays the On Level too, for an Off mapped to a note.
    pub fn intensity(&self, lit: bool, code: u8) -> u8 {
        match (self.mode, lit) {
            (LevelMode::LowMedHigh, true) => self.value(code),
            _ => self.value(self.on_code()),
        }
    }

    /// The level `delta` turns steps a tile at `code` to, through off, Low, Med and High; None
    /// in On/Off, where a turn changes no tile.
    pub fn stepped(&self, code: u8, delta: i8) -> Option<u8> {
        (self.mode == LevelMode::LowMedHigh)
            .then(|| (i16::from(code) + i16::from(delta)).clamp(0, i16::from(HIGH)) as u8)
    }

    /// The lit color of a tile at level `code`: in Low/Med/High the palette's `color` at three
    /// readable shades, full at High, a half at Med and a quarter at Low; None in On/Off.
    pub fn shade(&self, code: u8, color: [u8; 3]) -> Option<[u8; 3]> {
        let divisor = match code {
            1 => 4,
            HIGH => 1,
            _ => 2,
        };
        (self.mode == LevelMode::LowMedHigh).then(|| color.map(|channel| channel / divisor))
    }

    /// The name of the level a tile plays, for the OLED: Off, then On in On/Off, else its level.
    pub fn label(&self, lit: bool, code: u8) -> &'static str {
        match (lit, self.mode, code) {
            (false, _, _) => "Off",
            (true, LevelMode::OnOff, _) => "On",
            (true, _, 1) => "Low",
            (true, _, HIGH) => "High",
            _ => "Med",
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
            Some(code @ 1..=HIGH) => code,
            _ => MED,
        })
        .collect()
}

/// Whether a save may leave the levels out: every lit tile at Med, as a save from before levels
/// loads.
pub fn all_default(levels: &[u8]) -> bool {
    levels.iter().all(|code| matches!(*code, OFF | MED))
}
