use super::super::menu_catch_up::{InstrumentRows, StaleRows};
use super::super::{
    set_json_path_string, value_string_at, InstrumentType, NativeInstrumentSlot, NativeRunner,
};
use super::fast::value_changed;
use crate::native_menu::{
    NativeMenuModel, NativeSamplePlayback, SAMPLE_LOOP_FADE_MAX_MS, SAMPLE_LOOP_MODES,
    SAMPLE_START_MAX_PCT,
};
use platform_core::SAMPLE_SLOT_COUNT;
use std::sync::Arc;

impl NativeRunner {
    pub(super) fn apply_sampler_menu_key(&mut self, index: usize, key: &str) -> bool {
        let Some(field) = key.strip_prefix(&format!("instruments.{index}.sample.")) else {
            return false;
        };
        if field == "selectedSlot" {
            let Some(slot) = self
                .menu
                .value_for_key(key)
                .and_then(|value| value.parse::<usize>().ok())
                .and_then(|value| value.checked_sub(1))
            else {
                return false;
            };
            return self.select_sample_slot(index, slot);
        }
        let Some(instrument) = self.instruments.get_mut(index) else {
            return false;
        };
        if let Some((slot, name)) = field
            .strip_prefix("slots.")
            .and_then(|slot_field| slot_field.split_once('.'))
        {
            let Some(playback) = slot
                .parse::<usize>()
                .ok()
                .and_then(|slot| instrument.sample_playback.get_mut(slot))
            else {
                return false;
            };
            return apply_sample_playback_field(&mut self.menu, key, name, playback);
        }
        apply_sampler_menu_field(&self.menu, key, field, instrument)
    }

    /// Selects Sample Slot `sample_slot` of Sampler `index` as its row does, the rows following;
    /// whether it changed.
    pub(in crate::native_runner) fn select_sample_slot(
        &mut self,
        index: usize,
        sample_slot: usize,
    ) -> bool {
        let Some(instrument) = self
            .instruments
            .get_mut(index)
            .filter(|instrument| instrument.kind == InstrumentType::Sampler)
        else {
            return false;
        };
        let sample_slot = sample_slot.min(SAMPLE_SLOT_COUNT - 1);
        if !value_changed(&mut instrument.selected_sample_slot, sample_slot) {
            return false;
        }
        self.show_rows(StaleRows::Instrument(index, InstrumentRows::SampleSlot));
        true
    }
}

/// A slot's Start and Loop rows. Loop Start and Loop End stop one percent short of each other;
/// the row shows where it stopped.
fn apply_sample_playback_field(
    menu: &mut NativeMenuModel,
    key: &str,
    name: &str,
    playback: &mut NativeSamplePlayback,
) -> bool {
    if name == "loop" {
        return menu
            .value_for_key(key)
            .and_then(|value| SAMPLE_LOOP_MODES.into_iter().find(|mode| *mode == value))
            .is_some_and(|mode| value_changed(&mut playback.loop_mode, mode));
    }
    let Some(value) = menu.number_for_key(key) else {
        return false;
    };
    let (target, min, max) = match name {
        "startPct" => (&mut playback.start_pct, 0, i32::from(SAMPLE_START_MAX_PCT)),
        "loopStartPct" => (
            &mut playback.loop_start_pct,
            0,
            i32::from(playback.loop_end_pct) - 1,
        ),
        "loopEndPct" => (
            &mut playback.loop_end_pct,
            i32::from(playback.loop_start_pct) + 1,
            100,
        ),
        "loopFadeMs" => (
            &mut playback.loop_fade_ms,
            0,
            i32::from(SAMPLE_LOOP_FADE_MAX_MS),
        ),
        _ => return false,
    };
    let clamped = value.clamp(min, max);
    if clamped != value {
        menu.set_number_value_for_key(key, clamped);
    }
    value_changed(target, clamped as u8)
}

fn apply_sampler_menu_field(
    menu: &NativeMenuModel,
    key: &str,
    field: &str,
    instrument: &mut NativeInstrumentSlot,
) -> bool {
    let level = |value: i32| value.clamp(1, 127) as u8;
    match field {
        "baseVelocity" => menu
            .number_for_key(key)
            .is_some_and(|value| value_changed(&mut instrument.sample_base_velocity, level(value))),
        "velocityLevelsEnabled" => menu.value_for_key(key).is_some_and(|value| {
            value_changed(
                &mut instrument.sample_velocity_levels_enabled,
                value == "true",
            )
        }),
        "velocityLevels.high" => menu
            .number_for_key(key)
            .is_some_and(|value| value_changed(&mut instrument.sample_velocity_high, level(value))),
        "velocityLevels.medium" => menu.number_for_key(key).is_some_and(|value| {
            value_changed(&mut instrument.sample_velocity_medium, level(value))
        }),
        "velocityLevels.low" => menu
            .number_for_key(key)
            .is_some_and(|value| value_changed(&mut instrument.sample_velocity_low, level(value))),
        "filter.type" => menu.value_for_key(key).is_some_and(|filter_type| {
            if value_string_at(&instrument.sample_filter, &["type"], "lowpass") == filter_type {
                return false;
            }
            set_json_path_string(
                Arc::make_mut(&mut instrument.sample_filter),
                &["type"],
                &filter_type,
            );
            true
        }),
        _ => false,
    }
}
