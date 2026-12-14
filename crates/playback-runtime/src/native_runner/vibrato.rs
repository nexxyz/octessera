//! An internal instrument slot's Vibrato rows: On, Depth, Rate, Delay and Phase. The patch saves
//! them with the slot; the engine runs the LFO on every voice of the slot.

use super::modulation::target_table::FieldTag::{Live, Stepped};
use super::voice_shaping_rows::{row, row_in, ShapingRow};
use super::Value;
use crate::protocol::RuntimeAudioCommand;
use serde_json::json;

pub(crate) const ENABLED_FIELD: &str = "vibrato.enabled";

/// Depth in cents, Rate in hundredths of a hertz (as the FX Rate rows), Delay in ms and Phase in
/// degrees; the engine clamps to the same ranges.
pub(crate) const VIBRATO_ROWS: [ShapingRow; 4] = [
    row(&["depthCents"], "Depth", (0, 100), 1, 20, Live),
    row(&["rateHz"], "Rate", (50, 1200), 10, 550, Live),
    row(&["delayMs"], "Delay", (0, 2000), 10, 0, Stepped),
    row(&["phaseDeg"], "Phase", (0, 360), 5, 0, Stepped),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeVibrato {
    pub(crate) enabled: bool,
    /// The values of `VIBRATO_ROWS`, in order.
    pub(crate) values: [i32; 4],
}

impl Default for NativeVibrato {
    fn default() -> Self {
        Self {
            enabled: false,
            values: VIBRATO_ROWS.map(|row| row.default),
        }
    }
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
        let mut payload = json!({ "enabled": self.enabled });
        for (row, value) in VIBRATO_ROWS.iter().zip(self.values) {
            payload[row.path[0]] = Value::from(value);
        }
        payload
    }

    /// Takes the keys a saved `vibrato` object has, each clamped to its row.
    pub(crate) fn apply_payload(&mut self, payload: &super::config_dto::VibratoDto) {
        if let Some(enabled) = payload.enabled {
            self.enabled = enabled;
        }
        let saved = [
            payload.depth_cents,
            payload.rate_hz,
            payload.delay_ms,
            payload.phase_deg,
        ];
        for ((value, row), saved) in self.values.iter_mut().zip(&VIBRATO_ROWS).zip(saved) {
            if let Some(saved) = saved {
                *value = clamp_row(row, f64::from(saved));
            }
        }
    }

    /// The stored value of a number row field.
    pub(crate) fn number(&self, field: &str) -> Option<f64> {
        vibrato_row(field).map(|(index, _)| f64::from(self.values[index]))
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

/// The engine command setting `field` (`vibrato.rateHz`) of slot `index`; On takes `1` or `0`.
pub(crate) fn vibrato_audio_command(index: usize, field: &str, value: f32) -> RuntimeAudioCommand {
    RuntimeAudioCommand::SetVibratoParam {
        instrument_slot: index,
        generation: 0,
        path: field.into(),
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
    fn the_payload_round_trips_and_clamps_what_it_loads() {
        let mut vibrato = NativeVibrato::default();
        assert_eq!(
            vibrato.payload(),
            json!({ "enabled": false, "depthCents": 20, "rateHz": 550, "delayMs": 0, "phaseDeg": 0 })
        );
        vibrato.apply_payload(
            &serde_json::from_value(json!({ "enabled": true, "depthCents": 400, "phaseDeg": 90 }))
                .unwrap(),
        );
        assert_eq!(vibrato.values, [100, 550, 0, 90]);
        assert!(vibrato.enabled);
        let mut copy = NativeVibrato::default();
        copy.apply_payload(&serde_json::from_value(vibrato.payload()).unwrap());
        assert_eq!(copy, vibrato);
    }

    #[test]
    fn the_rows_match_the_engine_ranges() {
        use realtime_engine::synth::{
            VibratoConfig, VIBRATO_DELAY_MS_MAX, VIBRATO_DEPTH_CENTS_MAX, VIBRATO_PHASE_DEG_MAX,
            VIBRATO_RATE_CENTI_HZ,
        };
        let ranges = VIBRATO_ROWS.map(|row| (row.range.0 as f32, row.range.1 as f32));
        assert_eq!(
            ranges,
            [
                (0.0, VIBRATO_DEPTH_CENTS_MAX),
                VIBRATO_RATE_CENTI_HZ,
                (0.0, VIBRATO_DELAY_MS_MAX),
                (0.0, VIBRATO_PHASE_DEG_MAX),
            ]
        );
        let engine: VibratoConfig =
            serde_json::from_value(NativeVibrato::default().payload()).unwrap();
        assert_eq!(engine, VibratoConfig::default());
    }
}
