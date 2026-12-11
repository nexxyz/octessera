use super::super::super::{set_json_path_string, value_string_at, NativeRunner};
use super::json_voice::apply_json_voice_number;
use std::sync::Arc;

pub(super) fn apply_pluck_menu_key(
    runner: &mut NativeRunner,
    index: usize,
    key: &str,
    suffix: &str,
) -> Option<bool> {
    if suffix == "pluck.filter.type" {
        let value = runner.menu.value_for_key(key)?;
        let instrument = runner.instruments.get_mut(index)?;
        if value_string_at(&instrument.pluck_config, &["filter", "type"], "") != value {
            set_json_path_string(
                Arc::make_mut(&mut instrument.pluck_config),
                &["filter", "type"],
                &value,
            );
            runner.queue_instrument_slot_config(index);
            runner.rebase_and_recompose_modulation_key(key);
            runner.mark_fast_autosave_dirty();
        }
        return Some(true);
    }
    apply_json_voice_number(runner, index, key, suffix)
}
