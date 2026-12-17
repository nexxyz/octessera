use realtime_engine::synth::{MAX_TEMPO_BPM, MIN_TEMPO_BPM};
use serde_json::{json, Value};

use crate::native_runner::fx_param_specs::fx_param_spec;
use crate::native_runner::timing_rows::{is_switch_row, timing_group, TimingSection};
use crate::runtime::PPQN;

pub(crate) const DELAY_TIME_MIN_MS: i32 = 1;
pub(crate) const DELAY_TIME_MAX_MS: i32 = 6000;

pub(crate) fn clamp_visible_bpm(value: f64) -> f64 {
    value.clamp(f64::from(MIN_TEMPO_BPM), f64::from(MAX_TEMPO_BPM))
}

pub(crate) fn visible_bpm_u16(value: f64) -> u16 {
    clamp_visible_bpm(value).round() as u16
}

/// The rate of a cycle `pulses` clock pulses long at `bpm`, fractional tempos included.
pub(crate) fn pulses_hz(pulses: u32, bpm: f64) -> f64 {
    bpm * PPQN / (60.0 * f64::from(pulses))
}

/// How long `pulses` clock pulses last at `bpm`, fractional tempos included, to the nearest whole
/// ms; each caller clamps it to its own row's range.
pub(crate) fn pulses_ms(pulses: u32, bpm: f64) -> i64 {
    let ms_per_pulse = 60_000.0 / PPQN / bpm.max(1.0);
    (f64::from(pulses) * ms_per_pulse).round() as i64
}

/// A delay's params with Time inside its range, Time Mode 0 (ms) or 1 (note), and Time Note an
/// index of a note it offers; a missing one takes its default.
pub(crate) fn normalized_delay_params(params: &Value) -> Value {
    let mut object = params.as_object().cloned().unwrap_or_default();
    let time_ms = object
        .get("timeMs")
        .and_then(Value::as_i64)
        .map(|value| (value as i32).clamp(DELAY_TIME_MIN_MS, DELAY_TIME_MAX_MS))
        .unwrap_or(250);
    let mode = object
        .get("timeMode")
        .and_then(crate::native_runner::timing_rows::mode_value)
        .unwrap_or(0);
    let note = fx_param_spec("delay", "timeNote").map(|spec| {
        object
            .get("timeNote")
            .and_then(Value::as_i64)
            .map_or(spec.default as i64, |note| {
                note.clamp(i64::from(spec.min), i64::from(spec.max))
            })
    });
    object.insert("timeMode".into(), json!(mode));
    object.insert("timeNote".into(), json!(note));
    object.insert("timeMs".into(), json!(time_ms));
    Value::Object(object)
}

/// A bus or master FX type's params without another type's timing Mode, note, Phase Lock or Phase
/// rows.
pub(crate) fn strip_invalid_timing_metadata(slot_type: &str, params: &Value) -> Value {
    let mut params = params.clone();
    if let Some(object) = params.as_object_mut() {
        object.retain(|key, _| {
            !is_switch_row(TimingSection::Fx, key)
                || timing_group(TimingSection::Fx, slot_type, key).is_some()
        });
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timing_units::{note_unit_to_pulses, NOTE_UNIT_OPTIONS};

    /// A type without an LFO drops Phase and Phase Lock; a bus LFO keeps its Phase.
    #[test]
    fn stray_phase_rows_are_stripped_only_where_they_do_not_belong() {
        let stray = json!({ "phaseDeg": 90, "phaseLock": true, "mixPct": 30 });
        assert_eq!(
            strip_invalid_timing_metadata("reverb", &stray),
            json!({ "mixPct": 30 })
        );
        let phase = json!({ "phaseDeg": 90 });
        assert_eq!(strip_invalid_timing_metadata("tremolo", &phase), phase);
    }

    /// At a whole BPM a note's time is what whole-BPM integer rounding gave, to the ms.
    #[test]
    fn whole_bpm_note_times_are_unchanged() {
        for bpm in 1u32..=300 {
            for note in NOTE_UNIT_OPTIONS {
                let pulses = note_unit_to_pulses(note);
                let whole = i64::from((60_000 * pulses + (bpm * 24 / 2)) / (bpm * 24));
                assert_eq!(pulses_ms(pulses, f64::from(bpm)), whole, "{note} at {bpm}");
            }
        }
    }

    #[test]
    fn a_fractional_bpm_times_the_note_at_that_tempo() {
        assert_eq!(pulses_ms(12, 120.0), 250);
        assert_eq!(pulses_ms(12, 120.4), 249);
        assert_eq!(pulses_ms(24, 99.5), 603);
    }
}
