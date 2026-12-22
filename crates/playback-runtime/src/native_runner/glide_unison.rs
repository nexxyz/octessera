//! An internal instrument slot's voicing rows: Glide (Time, Mode), Unison (Voices, Detune) and Max
//! Voices. The patch saves them with the slot; the engine slides the slot's new notes from its
//! previous chord, sounds each note as Voices detuned copies, and sounds at most Max Voices
//! voices of the slot at once.

use super::modulation::target_table::FieldTag::{Live, Stepped};
use super::voice_shaping_rows::{row, row_in, ShapingRow};
use super::{InstrumentType, Value};
use crate::protocol::RuntimeAudioCommand;
use serde_json::json;

pub(crate) const MODE_FIELD: &str = "glide.mode";
pub(crate) const MAX_VOICES_FIELD: &str = "maxVoices";
pub(crate) const GLIDE_MODES: [&str; 2] = ["always", "legato"];

/// Each row's place in `GLIDE_UNISON_ROWS` and in `NativeGlideUnison::values`.
pub(crate) const GLIDE_TIME: usize = 0;
pub(crate) const UNISON_VOICES: usize = 1;
pub(crate) const UNISON_DETUNE: usize = 2;
pub(crate) const MAX_VOICES: usize = 3;

/// Glide Time in ms (0 is off), Unison Voices, Detune in cents between the outermost copies, and
/// Max Voices, from one voice to the grid's 64; the engine clamps to the same ranges.
pub(crate) const GLIDE_UNISON_ROWS: [ShapingRow; 4] = [
    row(&["glide", "timeMs"], "Time", (0, 2000), 10, 0, Live),
    row(&["unison", "voices"], "Voices", (1, 4), 1, 1, Stepped),
    row(&["unison", "detuneCents"], "Detune", (0, 50), 1, 12, Live),
    row(&[MAX_VOICES_FIELD], "Max Voices", (1, 64), 1, 8, Stepped),
];

/// Whether `field` (`unison.voices`, `maxVoices`) is one of these rows' fields.
pub(crate) fn is_voicing_field(field: &str) -> bool {
    field.starts_with("glide.") || field.starts_with("unison.") || field == MAX_VOICES_FIELD
}

/// The types whose notes Glide slides: every pitched internal instrument, not the Drum kit,
/// which has its own Sweep.
pub(crate) fn glides(kind: InstrumentType) -> bool {
    matches!(
        kind,
        InstrumentType::Synth
            | InstrumentType::Fm
            | InstrumentType::Pluck
            | InstrumentType::Sampler
    )
}

/// The types Unison doubles: the oscillator voices; a Sampler thickens through Chorus instead.
pub(crate) fn doubles(kind: InstrumentType) -> bool {
    kind.is_pitched_voice()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativeGlideUnison {
    pub(crate) legato: bool,
    /// The values of `GLIDE_UNISON_ROWS`, in order.
    pub(crate) values: [i32; 4],
}

impl Default for NativeGlideUnison {
    fn default() -> Self {
        Self {
            legato: false,
            values: GLIDE_UNISON_ROWS.map(|row| row.default),
        }
    }
}

/// The row at `field` (`unison.detuneCents`) and its index in `GLIDE_UNISON_ROWS`.
pub(crate) fn glide_unison_row(field: &str) -> Option<(usize, &'static ShapingRow)> {
    let row = row_in(&GLIDE_UNISON_ROWS, field)?;
    Some((
        GLIDE_UNISON_ROWS
            .iter()
            .position(|known| known.path == row.path)?,
        row,
    ))
}

impl NativeGlideUnison {
    pub(crate) fn mode_name(&self) -> &'static str {
        GLIDE_MODES[usize::from(self.legato)]
    }

    pub(crate) fn glide_payload(&self) -> Value {
        json!({ "timeMs": self.values[GLIDE_TIME], "mode": self.mode_name() })
    }

    pub(crate) fn unison_payload(&self) -> Value {
        json!({ "voices": self.values[UNISON_VOICES], "detuneCents": self.values[UNISON_DETUNE] })
    }

    pub(crate) fn max_voices(&self) -> i32 {
        self.values[MAX_VOICES]
    }

    /// Takes a saved `maxVoices`; validation has range-checked it.
    pub(crate) fn apply_max_voices(&mut self, voices: u8) {
        self.values[MAX_VOICES] = i32::from(voices);
    }

    /// Takes the keys a saved `glide` object has; validation has checked them.
    pub(crate) fn apply_glide(&mut self, payload: &super::config_dto::GlideDto) {
        if let Some(mode) = &payload.mode {
            self.set_mode(mode);
        }
        if let Some(time) = payload.time_ms {
            self.values[GLIDE_TIME] = i32::from(time);
        }
    }

    /// Takes the keys a saved `unison` object has; validation has range-checked them.
    pub(crate) fn apply_unison(&mut self, payload: &super::config_dto::UnisonDto) {
        if let Some(voices) = payload.voices {
            self.values[UNISON_VOICES] = i32::from(voices);
        }
        if let Some(detune) = payload.detune_cents {
            self.values[UNISON_DETUNE] = i32::from(detune);
        }
    }

    /// Stores Mode by name; true when it changed.
    pub(crate) fn set_mode(&mut self, mode: &str) -> bool {
        let Some(legato) = GLIDE_MODES
            .iter()
            .position(|known| *known == mode)
            .map(|index| index == 1)
        else {
            return false;
        };
        std::mem::replace(&mut self.legato, legato) != legato
    }

    /// The stored value of a number row field.
    pub(crate) fn number(&self, field: &str) -> Option<f64> {
        glide_unison_row(field).map(|(index, _)| f64::from(self.values[index]))
    }

    /// Stores a number row's value; true when it changed.
    pub(crate) fn set_number(&mut self, field: &str, value: f64) -> bool {
        let Some((index, row)) = glide_unison_row(field) else {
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

/// The engine command setting `field` (`glide.timeMs`) of slot `index`; Mode takes `1` for
/// Legato and `0` for Always.
pub(crate) fn glide_unison_audio_command(
    index: usize,
    field: &str,
    value: f32,
) -> RuntimeAudioCommand {
    RuntimeAudioCommand::SetGlideUnisonParam {
        instrument_slot: index,
        generation: 0,
        path: field.into(),
        value,
    }
}

/// What the engine takes for a modulated row: a number between menu steps for Time and Detune,
/// the mode's `1` or `0` for Mode.
pub(crate) fn glide_unison_engine_value(field: &str, value: &Value) -> Option<f32> {
    if field == MODE_FIELD {
        let mode = value.as_str()?;
        return GLIDE_MODES
            .iter()
            .position(|known| *known == mode)
            .map(|index| index as f32);
    }
    let (_, row) = glide_unison_row(field)?;
    Some(
        value
            .as_f64()?
            .clamp(f64::from(row.range.0), f64::from(row.range.1)) as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_payloads_round_trip() {
        let mut settings = NativeGlideUnison::default();
        assert_eq!(
            settings.glide_payload(),
            json!({ "timeMs": 0, "mode": "always" })
        );
        assert_eq!(
            settings.unison_payload(),
            json!({ "voices": 1, "detuneCents": 12 })
        );
        fn dto<T: serde::de::DeserializeOwned>(value: Value) -> T {
            serde_json::from_value(value).unwrap()
        }
        settings.apply_glide(&dto(json!({ "timeMs": 900, "mode": "legato" })));
        settings.apply_unison(&dto(json!({ "voices": 3, "detuneCents": 33 })));
        settings.apply_max_voices(1);
        assert_eq!(settings.values, [900, 3, 33, 1]);
        assert!(settings.legato);
        let mut copy = NativeGlideUnison::default();
        copy.apply_glide(&dto(settings.glide_payload()));
        copy.apply_unison(&dto(settings.unison_payload()));
        copy.apply_max_voices(settings.max_voices() as u8);
        assert_eq!(copy, settings);
    }

    #[test]
    fn the_rows_match_the_engine_ranges_and_defaults() {
        use realtime_engine::synth::{
            VoicingConfig, GLIDE_TIME_MS_MAX, MAX_VOICES_PER_SLOT, SLOT_MAX_VOICES_DEFAULT,
            UNISON_DETUNE_CENTS_MAX, UNISON_VOICES_MAX,
        };
        let ranges = GLIDE_UNISON_ROWS.map(|row| (row.range.0 as f32, row.range.1 as f32));
        assert_eq!(
            ranges,
            [
                (0.0, GLIDE_TIME_MS_MAX),
                (1.0, f32::from(UNISON_VOICES_MAX)),
                (0.0, UNISON_DETUNE_CENTS_MAX),
                (1.0, MAX_VOICES_PER_SLOT as f32),
            ]
        );
        let settings = NativeGlideUnison::default();
        assert_eq!(settings.max_voices() as usize, SLOT_MAX_VOICES_DEFAULT);
        let engine: VoicingConfig = serde_json::from_value(json!({
            "glide": settings.glide_payload(),
            "unison": settings.unison_payload(),
            "maxVoices": settings.max_voices(),
        }))
        .unwrap();
        assert_eq!(engine, VoicingConfig::default());
    }
}
