use super::super::super::vibrato::{vibrato_audio_command, ENABLED_FIELD};
use super::super::super::NativeRunner;

/// Stores a Vibrato row and sends the engine its value, unless a modulation recomposes it.
pub(super) fn apply_vibrato_menu_key(
    runner: &mut NativeRunner,
    index: usize,
    key: &str,
    field: &str,
) -> bool {
    let enabled = (field == ENABLED_FIELD).then(|| runner.menu.value_for_key(key));
    let number = runner.menu.number_for_key(key);
    let Some(vibrato) = runner
        .instruments
        .get_mut(index)
        .map(|slot| &mut slot.vibrato)
    else {
        return false;
    };
    let stored = match enabled {
        Some(Some(value)) => {
            let enabled = value == "true";
            (std::mem::replace(&mut vibrato.enabled, enabled) != enabled)
                .then_some(f32::from(u8::from(enabled)))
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
    if !runner.rebase_and_recompose_modulation_key(key) {
        runner.queue_audio_command(vibrato_audio_command(index, field, stored));
    }
    runner.mark_fast_autosave_dirty();
    true
}
