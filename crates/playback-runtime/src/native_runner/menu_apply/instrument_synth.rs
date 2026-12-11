use super::super::{
    set_json_path_number, set_json_path_string, synth_numeric_fields, synth_string_at,
    NativeInstrumentSlot,
};
use super::fast_values::store_synth_number;
use crate::native_menu::NativeMenuModel;
use std::sync::Arc;

pub(super) fn apply_synth_menu_fields(
    menu: &NativeMenuModel,
    index: usize,
    instrument: &mut NativeInstrumentSlot,
) -> bool {
    let mut changed = false;
    if let Some(gain) = menu.number_for_key(&format!("instruments.{index}.synth.amp.gainPct")) {
        let gain = gain.clamp(0, 100) as u8;
        if instrument.synth_gain_pct != gain {
            instrument.synth_gain_pct = gain;
            set_json_path_number(
                Arc::make_mut(&mut instrument.synth_config),
                &["amp", "gainPct"],
                f64::from(gain),
            );
            changed = true;
        }
    }
    changed |= apply_synth_waveform_field(menu, index, instrument, "osc1", "saw");
    changed |= apply_synth_waveform_field(menu, index, instrument, "osc2", "square");
    changed |= apply_synth_filter_type_field(menu, index, instrument);
    changed |= apply_synth_numeric_fields(menu, index, instrument);
    changed
}

fn apply_synth_waveform_field(
    menu: &NativeMenuModel,
    index: usize,
    instrument: &mut NativeInstrumentSlot,
    osc: &str,
    fallback: &str,
) -> bool {
    let key = format!("instruments.{index}.synth.{osc}.waveform");
    let Some(waveform) = menu.value_for_key(&key) else {
        return false;
    };
    if synth_string_at(instrument, &[osc, "waveform"], fallback) == waveform {
        return false;
    }
    set_json_path_string(
        Arc::make_mut(&mut instrument.synth_config),
        &[osc, "waveform"],
        &waveform,
    );
    true
}

fn apply_synth_filter_type_field(
    menu: &NativeMenuModel,
    index: usize,
    instrument: &mut NativeInstrumentSlot,
) -> bool {
    let Some(filter_type) = menu.value_for_key(&format!("instruments.{index}.synth.filter.type"))
    else {
        return false;
    };
    if synth_string_at(instrument, &["filter", "type"], "lowpass") == filter_type {
        return false;
    }
    set_json_path_string(
        Arc::make_mut(&mut instrument.synth_config),
        &["filter", "type"],
        &filter_type,
    );
    true
}

fn apply_synth_numeric_fields(
    menu: &NativeMenuModel,
    index: usize,
    instrument: &mut NativeInstrumentSlot,
) -> bool {
    let mut changed = false;
    for row in synth_numeric_fields() {
        let key = format!("instruments.{index}.synth.{}", row.path.join("."));
        if let Some(value) = menu.number_for_key(&key) {
            changed |= store_synth_number(value, instrument, row).is_some();
        }
    }
    changed
}
