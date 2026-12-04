use super::super::super::voice_shaping_rows::JsonVoice;
use super::super::super::{set_json_path_number, value_i32_at, NativeRunner};

/// Applies the menu value of an FM, Plucked or Drum kit number row (`suffix` is `fm.index`):
/// stores it and sends the engine the stored value unless a modulation recomposes it.
pub(super) fn apply_json_voice_number(
    runner: &mut NativeRunner,
    index: usize,
    key: &str,
    suffix: &str,
) -> Option<bool> {
    let (voice, field) = JsonVoice::numeric_field(suffix)?;
    let value = field.clamp(runner.menu.number_for_key(key)?);
    let config = voice.config_mut(runner.instruments.get_mut(index)?);
    if field.menu_value(value_i32_at(config, field.path, i32::MIN)) != value {
        let stored = field.stored(value);
        set_json_path_number(config, field.path, f64::from(stored));
        if !runner.rebase_and_recompose_modulation_key(key) {
            runner.queue_audio_command(voice.command(index, suffix, stored as f32));
        }
        runner.mark_fast_autosave_dirty();
    }
    Some(true)
}
