use super::super::super::voice_shaping_rows::{shaping_row, NumericField, ShapingRow};
use super::super::super::{set_json_path_string, value_string_at, NativeRunner};
use super::json_voice::apply_json_voice_number;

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
            set_json_path_string(&mut instrument.pluck_config, &["filter", "type"], &value);
            runner.queue_instrument_slot_config(index);
            runner.mark_fast_autosave_dirty();
        }
        return Some(true);
    }
    apply_json_voice_number(runner, index, key, suffix)
}

pub(in crate::native_runner) fn numeric_field(field: &str) -> Option<NumericField> {
    let (path, range): (&'static [&'static str], _) = match field {
        "decayMs" => (&["decayMs"], (100, 5000)),
        "brightnessPct" => (&["brightnessPct"], (0, 100)),
        "pickPositionPct" => (&["pickPositionPct"], (5, 50)),
        "pickDepthPct" => (&["pickDepthPct"], (0, 100)),
        "dispersionPct" => (&["dispersionPct"], (0, 100)),
        "bodyAmountPct" => (&["bodyAmountPct"], (0, 100)),
        "bodyFrequencyHz" => (&["bodyFrequencyHz"], (100, 2000)),
        _ => return shaping_row(field, true).map(ShapingRow::numeric),
    };
    Some(NumericField { path, range })
}
