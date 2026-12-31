use super::super::super::modulation::process::fixed_rows_of_mode_key;
use super::super::super::vibrato::{
    vibrato_audio_command, ENABLED_FIELD, PHASE_LOCK_FIELD, RATE_MODE_FIELD,
};
use super::super::super::NativeRunner;
use serde_json::Value;

/// Stores a Vibrato row and sends the engine its value, unless a modulation recomposes it. A
/// Rate Mode switch shows the other rate rows.
pub(super) fn apply_vibrato_menu_key(
    runner: &mut NativeRunner,
    index: usize,
    key: &str,
    field: &str,
) -> bool {
    let switch = [ENABLED_FIELD, PHASE_LOCK_FIELD, RATE_MODE_FIELD]
        .contains(&field)
        .then(|| runner.menu.value_for_key(key));
    let number = runner.menu.number_for_key(key);
    let bpm = runner.note_timed_bpm();
    let mut kept_rate = None;
    let Some(vibrato) = runner
        .instruments
        .get_mut(index)
        .map(|slot| &mut slot.vibrato)
    else {
        return false;
    };
    let stored = match switch {
        Some(Some(value)) => {
            let value = match value.as_str() {
                "true" | "false" => Value::Bool(value == "true"),
                _ => Value::String(value),
            };
            kept_rate = vibrato.keep_note_rate(field, &value, bpm);
            let Some(stored) = vibrato.set_switch(field, &value) else {
                return false;
            };
            stored
        }
        Some(None) => return false,
        None => {
            let Some(value) = number.map(f64::from) else {
                return false;
            };
            vibrato
                .set_number(field, value)
                .then(|| vibrato.number(field).unwrap_or(value) as f32)
        }
    };
    let Some(stored) = stored else {
        return true;
    };
    if field == RATE_MODE_FIELD {
        runner.show_instruments_rows(&[index]);
    }
    if let Some(rate) = kept_rate {
        runner.queue_voice_param(index, "vibrato.rateHz", rate);
    }
    if !runner.rebase_and_recompose_modulation_key(key) {
        if let Some(command) = vibrato_audio_command(index, field, stored) {
            runner.queue_audio_command(command);
        }
    }
    if field == RATE_MODE_FIELD && stored == 0.0 {
        for fixed in fixed_rows_of_mode_key(key) {
            runner.land_held_values_under(&fixed);
        }
    }
    runner.mark_fast_autosave_dirty();
    true
}
