use super::super::voice_shaping_rows::ShapingRow;
use super::super::{set_json_path_number, Value, PAN_POSITION_COUNT};
use std::sync::Arc;

pub(in crate::native_runner) fn parse_indexed_key(value: &str) -> Option<(usize, &str)> {
    let (index, suffix) = value.split_once('.')?;
    Some((index.parse().ok()?, suffix))
}

pub(super) fn fast_instrument_volume(
    value: i32,
    instrument: &mut super::super::NativeInstrumentSlot,
) -> bool {
    let value = value.clamp(0, 100) as u8;
    if instrument.volume == value {
        false
    } else {
        instrument.volume = value;
        true
    }
}

pub(super) fn fast_instrument_pan(
    value: i32,
    instrument: &mut super::super::NativeInstrumentSlot,
) -> bool {
    let value = value.clamp(0, i32::from(PAN_POSITION_COUNT - 1)) as u8;
    if instrument.pan_pos == value {
        false
    } else {
        instrument.pan_pos = value;
        true
    }
}

pub(super) fn fast_instrument_synth_gain(
    value: i32,
    instrument: &mut super::super::NativeInstrumentSlot,
) -> Option<f32> {
    let value = value.clamp(0, 100) as u8;
    if instrument.synth_gain_pct == value {
        None
    } else {
        instrument.synth_gain_pct = value;
        set_json_path_number(
            Arc::make_mut(&mut instrument.synth_config),
            &["amp", "gainPct"],
            f64::from(value),
        );
        Some(f32::from(value))
    }
}

/// Stores the menu value of Synth row `row` in its config, and returns the stored value the
/// engine takes, or `None` when the config already holds it.
pub(super) fn store_synth_number(
    value: i32,
    instrument: &mut super::super::NativeInstrumentSlot,
    row: &'static ShapingRow,
) -> Option<f32> {
    let numeric = row.numeric();
    let value = numeric.clamp(value);
    let current = row
        .path
        .iter()
        .try_fold(instrument.synth_config.as_ref(), |node, key| node.get(*key))
        .and_then(Value::as_i64);
    if current.is_some_and(|stored| numeric.menu_value(stored as i32) == value) {
        return None;
    }
    let stored = numeric.stored(value);
    set_json_path_number(
        Arc::make_mut(&mut instrument.synth_config),
        row.path,
        f64::from(stored),
    );
    Some(stored as f32)
}
