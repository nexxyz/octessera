use super::super::super::voice_shaping_rows::{
    row_in, shaping_row, NumericField, ShapingRow, INDEX_ENV_ROWS,
};
use super::super::super::{set_json_path_string, value_string_at, NativeRunner};
use super::json_voice::apply_json_voice_number;

pub(super) fn apply_fm_menu_key(
    runner: &mut NativeRunner,
    index: usize,
    key: &str,
    suffix: &str,
) -> Option<bool> {
    if matches!(suffix, "fm.ratio" | "fm.filter.type") {
        let value = runner.menu.value_for_key(key)?;
        let instrument = runner.instruments.get_mut(index)?;
        let path = if suffix == "fm.ratio" {
            &["ratio"][..]
        } else {
            &["filter", "type"][..]
        };
        if value_string_at(&instrument.fm_config, path, "") != value {
            set_json_path_string(&mut instrument.fm_config, path, &value);
            runner.queue_instrument_slot_config(index);
            runner.mark_fast_autosave_dirty();
        }
        return Some(true);
    }
    apply_json_voice_number(runner, index, key, suffix)
}

pub(in crate::native_runner) fn numeric_field(field: &str) -> Option<NumericField> {
    let (path, range): (&'static [&'static str], _) = match field {
        "index" => (&["index"], (0, 100)),
        "velocityToIndexPct" => (&["velocityToIndexPct"], (0, 100)),
        "modShapePct" => (&["modShapePct"], (0, 100)),
        "modMixPct" => (&["modMixPct"], (0, 100)),
        "ratioFineCents" => (&["ratioFineCents"], (-100, 100)),
        _ => {
            return row_in(&INDEX_ENV_ROWS, field)
                .or_else(|| shaping_row(field, true))
                .map(ShapingRow::numeric)
        }
    };
    Some(NumericField { path, range })
}
