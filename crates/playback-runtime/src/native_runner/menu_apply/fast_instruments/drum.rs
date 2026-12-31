use super::super::super::{drum_config, NativeRunner};
use crate::protocol::RuntimeAudioCommand;
use serde_json::{json, Value};
use std::sync::Arc;

pub(super) fn apply_drum_menu_key(
    runner: &mut NativeRunner,
    slot: usize,
    key: &str,
    field: &str,
) -> Option<bool> {
    if field == "drum.voice" {
        return apply_selected_drum_voice(runner, slot, key);
    }
    if let Some(voice_path) = field.strip_prefix("drum.voices.") {
        let (voice, param) = voice_path.split_once('.')?;
        let voice = voice.parse::<usize>().ok()?;
        if param == "sound" {
            return apply_drum_voice_sound(runner, slot, key, voice);
        }
        return apply_drum_voice_numeric(runner, slot, key, field);
    }
    if field == "drum.filter.type" {
        return apply_drum_filter_type(runner, slot, key);
    }
    if let Some(applied) = apply_drum_pad_setting(runner, slot, key, field) {
        return Some(applied);
    }
    super::json_voice::apply_json_voice_number(runner, slot, key, field)
}

fn apply_selected_drum_voice(runner: &mut NativeRunner, slot: usize, key: &str) -> Option<bool> {
    let selected = runner
        .menu
        .value_for_key(key)?
        .strip_prefix('V')?
        .split_once(':')?
        .0
        .parse::<usize>()
        .ok()?
        .checked_sub(1)?;
    if selected >= 8 {
        return None;
    }
    if runner.select_drum_voice(slot, selected) {
        runner.rebase_and_recompose_modulation_key(key);
    }
    Some(true)
}

fn apply_drum_voice_sound(
    runner: &mut NativeRunner,
    slot: usize,
    key: &str,
    voice: usize,
) -> Option<bool> {
    let sound = runner.menu.value_for_key(key)?;
    let next = drum_config::drum_voice_default(&sound)?;
    let voices = Arc::make_mut(&mut runner.instruments.get_mut(slot)?.drum_config)
        .get_mut("voices")?
        .as_array_mut()?;
    let current = voices.get_mut(voice)?;
    if current["sound"] != sound {
        *current = next;
        let voice_rows = format!("instruments.{slot}.drum.voices.{voice}.");
        runner.let_go_of_rows(&voice_rows, |_| true);
        runner.queue_instrument_slot_config(slot);
        runner.show_instruments_rows(&[slot]);
        runner.mark_fast_autosave_dirty();
    }
    Some(true)
}

fn apply_drum_voice_numeric(
    runner: &mut NativeRunner,
    slot: usize,
    key: &str,
    field: &str,
) -> Option<bool> {
    let (voice, row) = drum_config::voice_numeric_field(field)?;
    let param = row.path[0];
    let value = runner
        .menu
        .number_for_key(key)?
        .clamp(row.range.0, row.range.1);
    let current = Arc::make_mut(&mut runner.instruments.get_mut(slot)?.drum_config)
        .get_mut("voices")?
        .as_array_mut()?
        .get_mut(voice)?;
    if current.get(param).and_then(Value::as_i64) != Some(i64::from(value)) {
        current.as_object_mut()?.insert(param.into(), json!(value));
        if !runner.rebase_and_recompose_modulation_key(key) {
            runner.queue_audio_command(RuntimeAudioCommand::SetDrumParam {
                instrument_slot: slot,
                voice: voice as u8,
                generation: 0,
                path: format!("drum.{param}"),
                value: value as f32,
            });
        }
        runner.mark_fast_autosave_dirty();
    }
    Some(true)
}

fn apply_drum_filter_type(runner: &mut NativeRunner, slot: usize, key: &str) -> Option<bool> {
    let value = runner.menu.value_for_key(key)?;
    let instrument = runner.instruments.get_mut(slot)?;
    if instrument.drum_config["filter"]["type"] != value {
        Arc::make_mut(&mut instrument.drum_config)["filter"]["type"] = json!(value);
        runner.queue_instrument_slot_config(slot);
        runner.rebase_and_recompose_modulation_key(key);
        runner.mark_fast_autosave_dirty();
    }
    Some(true)
}

/// Settings the runtime applies when a pad is hit; the audio engine never
/// sees them, so they only need saving. None for any other row.
fn apply_drum_pad_setting(
    runner: &mut NativeRunner,
    slot: usize,
    key: &str,
    field: &str,
) -> Option<bool> {
    let pads = Arc::make_mut(&mut runner.instruments.get_mut(slot)?.drum_pads);
    let changed = if let Some(velocity) = pads.velocity_mut(field) {
        let next = runner.menu.number_for_key(key)?.clamp(1, 127) as u8;
        std::mem::replace(velocity, next) != next
    } else {
        let switch = pads.switch_mut(field)?;
        let next = runner.menu.value_for_key(key)? == "true";
        std::mem::replace(switch, next) != next
    };
    if changed {
        if field == "drum.velocityLevelsEnabled" {
            runner.show_instruments_rows(&[slot]);
        }
        runner.rebase_and_recompose_modulation_key(key);
        runner.mark_fast_autosave_dirty();
    }
    Some(true)
}
