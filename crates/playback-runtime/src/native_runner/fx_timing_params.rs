//! How a bus or master FX slot's timing rows are stored from an edit and reach the engine: a Mode
//! row stores 0 or 1, Phase Lock true or false, and a note row its note index, which goes out as
//! the clock pulses it plays.

use serde_json::Value;
use std::collections::BTreeMap;

use super::fx_param_codec::display_to_storage;
use super::fx_param_specs::fx_param_spec;
use super::json_path::{set_json_leaf, value_object_to_map};
use super::timing_rows::{
    lock_value, mode_value, note_pulses, timing_group, timing_groups, TimingSection,
};
use crate::delay_timing::{pulses_hz, pulses_ms};

/// The saved params an edit of `param_path` moves and the audio param each goes out as: a note
/// row as its clock pulses, and a Mode row after the fixed rows, so a switch back to them lands
/// on the fixed values.
pub(super) fn live_fx_paths<'a>(
    fx_type: &str,
    param_path: &'a str,
) -> impl Iterator<Item = (&'a str, &'a str)> {
    let group = timing_group(TimingSection::Fx, fx_type, param_path);
    let mode = group.filter(|group| group.mode == param_path);
    let single = mode.is_none().then(|| {
        let audio = group.and_then(|group| group.pulses_key(param_path));
        (param_path, audio.unwrap_or(param_path))
    });
    mode.into_iter()
        .flat_map(|group| {
            group
                .fixed
                .iter()
                .chain([&group.mode])
                .map(|row| (*row, *row))
        })
        .chain(single)
}

/// Whether `field` is a fixed timing row the slot's Mode silences: a mapped or modulated value
/// there leaves the slot alone, as a menu edit of the hidden row does.
pub(super) fn fixed_row_silenced(fx_type: &str, params: &Value, field: &str) -> bool {
    timing_group(TimingSection::Fx, fx_type, field)
        .is_some_and(|group| group.fixed.contains(&field) && group.mode_of(params) == 1)
}

/// Sets `param_path` of an FX slot's `params` to `value` as the menu stores it. A Mode row takes
/// its unit or `note` (or 0 or 1) and stores 0 or 1; Phase Lock takes true or false (or a number,
/// on from 0.5) and stores true or false. A
/// switch from Note back to Hz or ms writes each fixed row the rate or time its note plays at
/// `bpm`, the clock's tempo, so what you hear stays where it is.
pub(super) fn apply_fx_param_value(
    fx_type: &str,
    params: &mut Value,
    param_path: &str,
    value: Value,
    bpm: f64,
) -> bool {
    let Some(group) =
        timing_group(TimingSection::Fx, fx_type, param_path).filter(|_| params.is_object())
    else {
        return set_json_leaf(params, param_path, value).is_some();
    };
    let value = if group.fixed.contains(&param_path) {
        value
            .as_f64()
            .and_then(|value| saved_fixed(fx_type, param_path, value))
    } else if group.mode == param_path {
        mode_value(&value).map(Value::from)
    } else if group.lock == Some(param_path) {
        lock_value(&value).map(Value::Bool)
    } else {
        value
            .as_f64()
            .map(|value| Value::from(in_range(fx_type, param_path, value.round() as i64)))
    };
    let Some(value) = value else {
        return false;
    };
    if group.mode == param_path && value == 0 && group.mode_of(params) == 1 {
        for (fixed, note) in group.fixed.iter().zip(group.note) {
            if let Some(saved) = fixed_from_note(fx_type, params, group.unit, note, bpm)
                .and_then(|played| saved_fixed(fx_type, fixed, played))
            {
                set_json_leaf(params, fixed, saved);
            }
        }
    }
    set_json_leaf(params, param_path, value);
    true
}

/// The Hz or ms the note row `note` of `params` plays at `bpm`.
fn fixed_from_note(fx_type: &str, params: &Value, unit: &str, note: &str, bpm: f64) -> Option<f64> {
    let saved = params.get(note).and_then(Value::as_i64);
    let index = saved.or_else(|| fx_param_spec(fx_type, note).map(|spec| spec.default as i64))?;
    let pulses = note_pulses(index);
    Some(if unit == "Hz" {
        pulses_hz(pulses, bpm)
    } else {
        f64::from(pulses_ms(pulses, bpm))
    })
}

/// A fixed row's `value` as the menu saves it: inside the row's range, to the row's whole menu
/// unit (1 ms, 0.01 Hz) as a CC value lands, not its encoder step, so the time or rate a note
/// played stays where it was.
fn saved_fixed(fx_type: &str, field: &str, value: f64) -> Option<Value> {
    let spec = fx_param_spec(fx_type, field)?;
    let menu = (value * spec.scale)
        .round()
        .clamp(f64::from(spec.min), f64::from(spec.max));
    Some(display_to_storage(field, menu))
}

fn in_range(fx_type: &str, field: &str, value: i64) -> i64 {
    fx_param_spec(fx_type, field).map_or(value, |spec| {
        value.clamp(i64::from(spec.min), i64::from(spec.max))
    })
}

/// An FX slot's params as the engine takes them: no Mode row's note row as saved, but the clock
/// pulses it plays, and Phase Lock as 1 or 0 like every other live param.
pub(super) fn audio_params_for_fx(fx_type: &str, params: &Value) -> BTreeMap<String, Value> {
    let mut audio = value_object_to_map(params);
    for group in timing_groups(TimingSection::Fx, fx_type) {
        for (note, pulses) in group.note.iter().zip(group.pulses) {
            if let Some(index) = audio.remove(*note).and_then(|index| index.as_i64()) {
                audio.insert((*pulses).into(), Value::from(note_pulses(index)));
            }
        }
        if let Some(lock) = group.lock {
            if let Some(on) = audio.get(lock).and_then(lock_value) {
                audio.insert(lock.into(), Value::from(u8::from(on)));
            }
        }
    }
    audio
}

#[cfg(test)]
mod tests {
    use super::{apply_fx_param_value, audio_params_for_fx, live_fx_paths};
    use serde_json::json;

    #[test]
    fn delay_time_rows_no_longer_switch_time_mode() {
        let mut params = json!({ "timeMode": 0, "timeMs": 250 });
        assert!(apply_fx_param_value(
            "delay",
            &mut params,
            "timeNote",
            json!(7),
            120.0
        ));
        assert_eq!(params["timeMode"], 0);
        assert_eq!(params["timeNote"], 7);
        assert_eq!(params["timeMs"], 250);

        let mut params = json!({ "timeMode": 1, "timeNote": 5, "timeMs": 250 });
        assert!(apply_fx_param_value(
            "delay",
            &mut params,
            "timeMs",
            json!(400),
            120.0
        ));
        assert_eq!(params["timeMode"], 1);
        assert_eq!(params["timeMs"], 400);
    }

    #[test]
    fn a_delay_back_in_ms_keeps_the_time_its_note_played() {
        let mut params = json!({ "timeMode": 1, "timeNote": 7, "timeMs": 100 });
        assert!(apply_fx_param_value(
            "delay",
            &mut params,
            "timeMode",
            json!("ms"),
            90.0
        ));
        assert_eq!(
            params,
            json!({ "timeMode": 0, "timeNote": 7, "timeMs": 667 })
        );
        assert!(apply_fx_param_value(
            "delay",
            &mut params,
            "timeMode",
            json!("note"),
            90.0
        ));
        assert_eq!(params["timeMs"], 667, "switching to note leaves Time alone");
    }

    #[test]
    fn a_mapped_note_index_past_the_list_stores_the_last_note() {
        let mut params = json!({ "timeMode": 1, "timeNote": 7, "timeMs": 100 });
        assert!(apply_fx_param_value(
            "delay",
            &mut params,
            "timeNote",
            json!(40),
            120.0
        ));
        assert_eq!(params["timeNote"], 11);
    }

    #[test]
    fn a_delay_sends_its_note_as_clock_pulses() {
        let audio = audio_params_for_fx("delay", &json!({ "timeMode": 1, "timeNote": 7 }));
        assert_eq!(audio.get("timeNote"), None);
        assert_eq!(audio["timePulses"], 24);
        assert_eq!(audio["timeMode"], 1);
    }

    #[test]
    fn a_mode_edit_resends_the_fixed_rows_before_the_mode() {
        let paths = |field| live_fx_paths("delay", field).collect::<Vec<_>>();
        assert_eq!(
            paths("timeMode"),
            [("timeMs", "timeMs"), ("timeMode", "timeMode")]
        );
        assert_eq!(paths("timeNote"), [("timeNote", "timePulses")]);
        assert_eq!(paths("feedback"), [("feedback", "feedback")]);
        assert_eq!(
            live_fx_paths("reverb", "timeMode").collect::<Vec<_>>(),
            [("timeMode", "timeMode")]
        );
    }
}
