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
    if matches!(
        field,
        "drum.followTranspose"
            | "drum.followPitch"
            | "drum.baseVelocity"
            | "drum.velocityLevelsEnabled"
    ) || field.starts_with("drum.velocityLevels.")
    {
        return apply_drum_tile_setting(runner, slot, key, field);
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
    let current = runner.drum_selected_voices.get_mut(slot)?;
    if *current != selected {
        *current = selected;
        runner.show_instrument_rows_keeping_cursor(slot);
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
        runner.queue_instrument_slot_config(slot);
        runner.show_instrument_rows_keeping_cursor(slot);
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

/// Settings the runtime applies when it turns a stamped tile into a hit; the audio engine never
/// sees them, so they only need saving.
fn apply_drum_tile_setting(
    runner: &mut NativeRunner,
    slot: usize,
    key: &str,
    field: &str,
) -> Option<bool> {
    let level = field.strip_prefix("drum.velocityLevels.");
    let next = if level.is_some() || field == "drum.baseVelocity" {
        json!(runner.menu.number_for_key(key)?.clamp(1, 127))
    } else {
        json!(runner.menu.value_for_key(key)? == "true")
    };
    let config = Arc::make_mut(&mut runner.instruments.get_mut(slot)?.drum_config);
    let target = match level {
        Some(level) => &mut config["velocityLevels"][level],
        None => &mut config[field.strip_prefix("drum.")?],
    };
    if *target != next {
        *target = next;
        if field == "drum.velocityLevelsEnabled" {
            runner.show_instrument_rows_keeping_cursor(slot);
        }
        runner.rebase_and_recompose_modulation_key(key);
        runner.mark_fast_autosave_dirty();
    }
    Some(true)
}
