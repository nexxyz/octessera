use super::super::super::glide_unison::{glide_unison_audio_command, MODE_FIELD};
use super::super::super::NativeRunner;

/// Stores a Glide or Unison row and sends the engine its value, unless a modulation recomposes
/// it.
pub(super) fn apply_glide_unison_menu_key(
    runner: &mut NativeRunner,
    index: usize,
    key: &str,
    field: &str,
) -> bool {
    let mode = (field == MODE_FIELD).then(|| runner.menu.value_for_key(key));
    let number = runner.menu.number_for_key(key);
    let Some(settings) = runner
        .instruments
        .get_mut(index)
        .map(|slot| &mut slot.glide_unison)
    else {
        return false;
    };
    let stored = match mode {
        Some(Some(mode)) => settings
            .set_mode(&mode)
            .then_some(f32::from(u8::from(settings.legato))),
        Some(None) => return false,
        None => {
            let Some(value) = number.map(f64::from) else {
                return false;
            };
            settings
                .set_number(field, value)
                .then(|| settings.number(field).unwrap_or(value) as f32)
        }
    };
    let Some(stored) = stored else {
        return true;
    };
    if !runner.rebase_and_recompose_modulation_key(key) {
        runner.queue_audio_command(glide_unison_audio_command(index, field, stored));
    }
    runner.mark_fast_autosave_dirty();
    true
}
