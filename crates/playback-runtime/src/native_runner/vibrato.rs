//! An internal instrument slot's Vibrato rows: On, Depth, Rate Mode, Rate in Hz or as a note with
//! Phase Lock, Delay and Phase. The patch saves them with the slot; the engine runs the LFO on
//! every voice of the slot, a note on its tempo clock.

use super::modulation::target_table::FieldTag::{Live, Named, Stepped};
use super::timing_rows::{mode_value, note_pulses, timing_groups, TimingGroup, TimingSection};
use super::voice_shaping_rows::{row, row_in, ShapingRow};
use super::Value;
use crate::protocol::RuntimeAudioCommand;
use serde_json::json;

pub(crate) const ENABLED_FIELD: &str = "vibrato.enabled";
pub(crate) const RATE_MODE_FIELD: &str = "vibrato.rateMode";
pub(crate) const PHASE_LOCK_FIELD: &str = "vibrato.phaseLock";

/// Rate Note, an index into `LFO_PERIOD_OPTIONS` from 1/32T to 1/1, 1/16 to start.
pub(crate) const RATE_NOTE_ROW: ShapingRow = row(&["rateNote"], "Rate Note", (0, 11), 1, 3, Named);

/// Depth in cents, Rate in hundredths of a hertz (as the FX Rate rows), Rate Note an index into
/// `LFO_PERIOD_OPTIONS` from 1/32T to 1/1, Delay in ms and Phase in degrees; the engine clamps to
/// the same ranges.
pub(crate) const VIBRATO_ROWS: [ShapingRow; 5] = [
    row(&["depthCents"], "Depth", (0, 100), 1, 20, Live),
    row(&["rateHz"], "Rate", (50, 1200), 10, 550, Live),
    RATE_NOTE_ROW,
    row(&["delayMs"], "Delay", (0, 2000), 10, 0, Stepped),
    row(&["phaseDeg"], "Phase", (0, 360), 5, 0, Stepped),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeVibrato {
    pub(crate) enabled: bool,
    /// Rate Mode: the Rate Note row on the tempo clock rather than Rate in Hz.
    pub(crate) by_note: bool,
    pub(crate) phase_lock: bool,
    /// The values of `VIBRATO_ROWS`, in order.
    pub(crate) values: [i32; 5],
}

impl Default for NativeVibrato {
    fn default() -> Self {
        Self {
            enabled: false,
            by_note: false,
            phase_lock: true,
            values: VIBRATO_ROWS.map(|row| row.default),
        }
    }
}

/// The Vibrato's Rate Mode row and the rows it switches.
pub(crate) fn rate_group() -> &'static TimingGroup {
    timing_groups(TimingSection::Instrument, "vibrato")
        .next()
        .expect("the Vibrato timing group")
}

/// The row at `field` (`vibrato.depthCents`) and its index in `VIBRATO_ROWS`.
pub(crate) fn vibrato_row(field: &str) -> Option<(usize, &'static ShapingRow)> {
    let row = row_in(&VIBRATO_ROWS, field.strip_prefix("vibrato.")?)?;
    Some((
        VIBRATO_ROWS
            .iter()
            .position(|known| known.path == row.path)?,
        row,
    ))
}

impl NativeVibrato {
    pub(crate) fn payload(&self) -> Value {
        let mut payload = json!({
            "enabled": self.enabled,
            "rateMode": i32::from(self.by_note),
            "phaseLock": self.phase_lock,
        });
        for (row, value) in VIBRATO_ROWS.iter().zip(self.values) {
            payload[row.path[0]] = Value::from(value);
        }
        payload
    }

    /// The payload as the engine takes it: each note row as the clock pulses it plays.
    pub(crate) fn engine_payload(&self) -> Value {
        let mut payload = self.payload();
        let group = rate_group();
        if let Value::Object(fields) = &mut payload {
            for (note, pulses) in group.note.iter().zip(group.pulses) {
                if let Some(index) = fields.remove(*note).and_then(|index| index.as_i64()) {
                    fields.insert((*pulses).into(), Value::from(note_pulses(index)));
                }
            }
        }
        payload
    }

    /// Which rows the Rate Mode hides: the Hz row in Note mode, Rate Note and Phase Lock in Hz.
    pub(crate) fn hides(&self, field: &str) -> bool {
        rate_group().hides(i64::from(self.by_note), field)
    }

    /// Whether the Rate Mode silences `field` (`vibrato.rateHz` in Note mode): a mapped or
    /// modulated value there leaves the Vibrato alone until the Mode goes back to Hz.
    pub(crate) fn silences(&self, field: &str) -> bool {
        field
            .strip_prefix("vibrato.")
            .is_some_and(|row| rate_group().silences(row, Some(i64::from(self.by_note))))
    }

    /// Takes the keys a saved `vibrato` object has; validation has range-checked them.
    pub(crate) fn apply_payload(&mut self, payload: &super::config_dto::VibratoDto) {
        if let Some(enabled) = payload.enabled {
            self.enabled = enabled;
        }
        if let Some(mode) = payload.rate_mode {
            self.by_note = mode == 1;
        }
        if let Some(lock) = payload.phase_lock {
            self.phase_lock = lock;
        }
        let saved = [
            payload.depth_cents,
            payload.rate_hz,
            payload.rate_note,
            payload.delay_ms,
            payload.phase_deg,
        ];
        for (value, saved) in self.values.iter_mut().zip(saved) {
            if let Some(saved) = saved {
                *value = i32::from(saved);
            }
        }
    }

    /// The stored value of a number row field.
    pub(crate) fn number(&self, field: &str) -> Option<f64> {
        vibrato_row(field).map(|(index, _)| f64::from(self.values[index]))
    }

    /// A Rate Mode switch from Note back to Hz writes the rate the note played at `bpm` into Rate,
    /// as on a bus slot, so the speed stays put; returns the Rate to send the engine when it moved.
    pub(crate) fn keep_note_rate(&mut self, field: &str, value: &Value, bpm: f64) -> Option<f32> {
        if field != RATE_MODE_FIELD || !self.by_note || switch_value(field, value) != Some(false) {
            return None;
        }
        let values = self.values;
        let note_index =
            |note: &str| vibrato_row(&format!("vibrato.{note}")).map(|(i, _)| i64::from(values[i]));
        let (fixed, played) = rate_group().fixed_from_notes(note_index, bpm).next()?;
        let (index, row) = vibrato_row(&format!("vibrato.{fixed}"))?;
        let kept = clamp_row(row, played * 100.0);
        (std::mem::replace(&mut self.values[index], kept) != kept).then_some(kept as f32)
    }

    /// Stores a switch row's value, On or Phase Lock `true` or `false`, Rate Mode its unit or
    /// `note` (or 0 or 1); the engine value it sends when it changed.
    pub(crate) fn set_switch(&mut self, field: &str, value: &Value) -> Option<Option<f32>> {
        let set = switch_value(field, value)?;
        let stored = match field {
            ENABLED_FIELD => &mut self.enabled,
            PHASE_LOCK_FIELD => &mut self.phase_lock,
            _ => &mut self.by_note,
        };
        Some((std::mem::replace(stored, set) != set).then_some(f32::from(u8::from(set))))
    }

    /// Stores a number row's value; true when it changed.
    pub(crate) fn set_number(&mut self, field: &str, value: f64) -> bool {
        let Some((index, row)) = vibrato_row(field) else {
            return false;
        };
        let value = clamp_row(row, value);
        std::mem::replace(&mut self.values[index], value) != value
    }
}

fn clamp_row(row: &ShapingRow, value: f64) -> i32 {
    value
        .round()
        .clamp(f64::from(row.range.0), f64::from(row.range.1)) as i32
}

/// What a switch row's `value` sets: On or Phase Lock, or Rate Mode `true` for Note; `None` for
/// any other row or value.
pub(crate) fn switch_value(field: &str, value: &Value) -> Option<bool> {
    match field {
        ENABLED_FIELD | PHASE_LOCK_FIELD => value.as_bool(),
        RATE_MODE_FIELD => mode_value(value).map(|mode| mode == 1),
        _ => None,
    }
}

/// The engine command setting `field` (`vibrato.rateHz`) of slot `index`; On, Rate Mode and
/// Phase Lock take `1` or `0`, and Rate Note goes out as the clock pulses it plays.
pub(crate) fn vibrato_audio_command(index: usize, field: &str, value: f32) -> RuntimeAudioCommand {
    let pulses = field
        .strip_prefix("vibrato.")
        .and_then(|row| rate_group().pulses_key(row));
    let (path, value) = match pulses {
        Some(pulses) => (
            format!("vibrato.{pulses}"),
            note_pulses(i64::from(value.round() as i32)) as f32,
        ),
        None => (field.to_string(), value),
    };
    RuntimeAudioCommand::SetVibratoParam {
        instrument_slot: index,
        generation: 0,
        path,
        value,
    }
}

/// What the engine takes for a modulated number row: between menu steps, so an LFO on Depth or
/// Rate glides.
pub(crate) fn vibrato_engine_value(field: &str, value: f64) -> Option<f32> {
    let (_, row) = vibrato_row(field)?;
    Some(value.clamp(f64::from(row.range.0), f64::from(row.range.1)) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_payload_round_trips() {
        let mut vibrato = NativeVibrato::default();
        assert_eq!(
            vibrato.payload(),
            json!({
                "enabled": false, "depthCents": 20, "rateMode": 0, "rateHz": 550, "rateNote": 3,
                "phaseLock": true, "delayMs": 0, "phaseDeg": 0
            })
        );
        vibrato.apply_payload(
            &serde_json::from_value(json!({ "enabled": true, "depthCents": 40, "phaseDeg": 90 }))
                .unwrap(),
        );
        assert_eq!(vibrato.values, [40, 550, 3, 0, 90]);
        assert!(vibrato.enabled);
        let mut copy = NativeVibrato::default();
        copy.apply_payload(&serde_json::from_value(vibrato.payload()).unwrap());
        assert_eq!(copy, vibrato);
    }

    #[test]
    fn the_rows_match_the_engine_ranges() {
        use realtime_engine::synth::{
            VibratoConfig, VIBRATO_DELAY_MS_MAX, VIBRATO_DEPTH_CENTS_MAX, VIBRATO_PHASE_DEG_MAX,
            VIBRATO_RATE_CENTI_HZ, VIBRATO_RATE_PULSES,
        };
        let ranges = VIBRATO_ROWS.map(|row| (row.range.0 as f32, row.range.1 as f32));
        let pulses = |index: f32| note_pulses(index as i64) as f32;
        assert_eq!(
            [
                ranges[0],
                ranges[1],
                (pulses(ranges[2].0), pulses(ranges[2].1)),
                ranges[3],
                ranges[4]
            ],
            [
                (0.0, VIBRATO_DEPTH_CENTS_MAX),
                VIBRATO_RATE_CENTI_HZ,
                VIBRATO_RATE_PULSES,
                (0.0, VIBRATO_DELAY_MS_MAX),
                (0.0, VIBRATO_PHASE_DEG_MAX),
            ]
        );
        let engine: VibratoConfig =
            serde_json::from_value(NativeVibrato::default().engine_payload()).unwrap();
        assert_eq!(engine, VibratoConfig::default());
    }
}
