use super::binding_tree::binding_tree_from_menu_item;
use super::voice::{instrument_group, InstrumentMenuConfig};
use super::{NativeMenuConfig, NativeMenuItem};
use crate::native_runner::InstrumentType;
use platform_core::NoteBehavior;

pub(super) fn instrument_binding_groups(
    config: &NativeMenuConfig,
    target: &str,
) -> Vec<NativeMenuItem> {
    config
        .instrument_labels
        .iter()
        .enumerate()
        .filter_map(|(index, label)| {
            binding_tree_from_menu_item(&instrument_binding_source(config, index, label), target)
        })
        .collect()
}

pub(super) fn instrument_binding_source(
    config: &NativeMenuConfig,
    index: usize,
    label: &str,
) -> NativeMenuItem {
    instrument_group(InstrumentMenuConfig {
        index,
        label: label.to_string(),
        name: config
            .instrument_names
            .get(index)
            .map(String::as_str)
            .unwrap_or(label),
        kind: config
            .instrument_types
            .get(index)
            .copied()
            .unwrap_or(InstrumentType::None),
        auto_name: config
            .instrument_auto_names
            .get(index)
            .copied()
            .unwrap_or(true),
        note_behavior: config
            .instrument_note_behaviors
            .get(index)
            .copied()
            .unwrap_or(NoteBehavior::Oneshot),
        route: config
            .instrument_routes
            .get(index)
            .copied()
            .unwrap_or_default(),
        volume: config.instrument_volumes.get(index).copied().unwrap_or(100),
        pan_pos: config
            .instrument_pan_positions
            .get(index)
            .copied()
            .unwrap_or(16),
        sample_slot: config
            .instrument_sample_slots
            .get(index)
            .copied()
            .unwrap_or(0),
        sample_paths: config
            .instrument_sample_paths
            .get(index)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
        sample_availability: config
            .instrument_sample_availability
            .get(index)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
        synth_config: config.instrument_synth_configs.get(index),
        fm_config: config.instrument_fm_configs.get(index),
        pluck_config: config.instrument_pluck_configs.get(index),
        drum_config: config.instrument_drum_configs.get(index),
        drum_voice: config
            .instrument_drum_selected_voices
            .get(index)
            .copied()
            .unwrap_or(0),
        synth_osc1_waveform: config
            .instrument_synth_osc1_waveforms
            .get(index)
            .map(String::as_str)
            .unwrap_or("saw"),
        synth_osc2_waveform: config
            .instrument_synth_osc2_waveforms
            .get(index)
            .map(String::as_str)
            .unwrap_or("square"),
        synth_filter_type: config
            .instrument_synth_filter_types
            .get(index)
            .map(String::as_str)
            .unwrap_or("lowpass"),
        synth_filter_cutoff: config
            .instrument_synth_filter_cutoffs
            .get(index)
            .copied()
            .unwrap_or(8000),
        synth_gain_pct: config
            .instrument_synth_gain_pct
            .get(index)
            .copied()
            .unwrap_or(70),
        synth_filter_resonance: config
            .instrument_synth_filter_resonance
            .get(index)
            .copied()
            .unwrap_or(20),
        sample_tune_semis: config
            .instrument_sample_tune_semis
            .get(index)
            .copied()
            .unwrap_or(0),
        sample_gain_pct: config
            .instrument_sample_gain_pct
            .get(index)
            .copied()
            .unwrap_or(100),
        sample_base_velocity: config
            .instrument_sample_base_velocity
            .get(index)
            .copied()
            .unwrap_or(100),
        sample_amp_velocity_sensitivity_pct: config
            .instrument_sample_amp_velocity_sensitivity_pct
            .get(index)
            .copied()
            .unwrap_or(100),
        sample_velocity_levels_enabled: config
            .instrument_sample_velocity_levels_enabled
            .get(index)
            .copied()
            .unwrap_or(false),
        sample_follow_transpose: config
            .instrument_sample_follow_transpose
            .get(index)
            .copied()
            .unwrap_or(false),
        note_off_cuts: config
            .instrument_note_off_cuts
            .get(index)
            .copied()
            .unwrap_or(false),
        sample_follow_pitch: config
            .instrument_sample_follow_pitch
            .get(index)
            .copied()
            .unwrap_or(false),
        tile_stamp: config
            .instrument_tile_stamps
            .get(index)
            .copied()
            .unwrap_or_default(),
        sample_playback: config
            .instrument_sample_playback
            .get(index)
            .copied()
            .unwrap_or_default(),
        midi_drum: config
            .instrument_midi_drums
            .get(index)
            .copied()
            .unwrap_or_default(),
        gate: config
            .instrument_note_gates
            .get(index)
            .copied()
            .unwrap_or_default(),
        sample_velocity_high: config
            .instrument_sample_velocity_high
            .get(index)
            .copied()
            .unwrap_or(127),
        sample_velocity_medium: config
            .instrument_sample_velocity_medium
            .get(index)
            .copied()
            .unwrap_or(96),
        sample_velocity_low: config
            .instrument_sample_velocity_low
            .get(index)
            .copied()
            .unwrap_or(64),
        sample_amp_env: config.instrument_sample_amp_envs.get(index),
        sample_filter: config.instrument_sample_filters.get(index),
        sample_filter_env: config.instrument_sample_filter_envs.get(index),
        sample_favourite_dirs: &config.sample_favourite_dirs,
        sample_builtin_favourite_dirs: &config.sample_builtin_favourite_dirs,
        midi_enabled: config
            .instrument_midi_enabled
            .get(index)
            .copied()
            .unwrap_or(false),
        midi_channel: config
            .instrument_midi_channels
            .get(index)
            .copied()
            .unwrap_or(1),
        midi_velocity: config
            .instrument_midi_velocity
            .get(index)
            .copied()
            .unwrap_or(100),
        sample_browser: config
            .sample_browser
            .as_ref()
            .filter(|browser| browser.instrument_slot == index),
    })
}
