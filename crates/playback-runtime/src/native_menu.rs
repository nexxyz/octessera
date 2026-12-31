#[cfg(test)]
use crate::protocol::SyncSource;
use binding_picker::{parameter_picker_group, parameter_picker_group_numeric};
use bindings::{launch_at_item, transpose_settings_items, xy_pad_items};
#[cfg(test)]
pub(crate) use options::{FX_BUS_SLOT_OPTIONS, GLOBAL_FX_SLOT_OPTIONS};
#[cfg(test)]
use platform_core::{BUS_COUNT as FX_BUS_COUNT, GLOBAL_FX_SLOT_COUNT};

mod binding_behavior;
mod binding_link;
mod binding_picker;
mod binding_picker_rows;
mod binding_picker_voice;
mod binding_tree;
mod bindings;
mod click_picker;
mod click_picker_actions;
mod format;
pub(crate) mod format_values;
mod fx;
mod fx_params;
mod help;
mod instrument_menu_config;
mod item_builders;
mod link;
mod link_arp;
mod link_axis;
mod link_delay_stamps;
mod link_midi_cc;
mod link_sections;
mod model;
mod model_binding_specs;
mod model_current;
mod model_edit;
mod model_edit_rows;
mod model_input;
mod model_key_paths;
mod model_navigation_memory;
mod model_pickers;
mod model_root;
mod model_search;
mod model_shown_rows;
mod model_snapshot;
mod model_system_rows;
#[cfg(test)]
mod model_test_navigation;
mod model_values;
mod note_mapping;
mod numeric_edit;
mod options;
mod platform_action;
mod play;
mod play_faders;
mod sample_browser_menu;
pub(crate) mod section_labels;
mod system;
mod system_aux;
mod system_bluetooth;
mod system_connections;
mod system_io;
mod system_maintenance;
mod system_saves;
pub(crate) mod typed_slot;
mod types;
mod types_config;
mod voice;

pub(crate) use bindings::XY_GLIDE_MAX_MS;
pub(crate) use format::{is_link_instrument_key, item_gauge};
#[cfg(test)]
pub(crate) use numeric_edit::numeric_edit_value;
pub(crate) use numeric_edit::{curve_fraction, curve_value, curved_edit_value};
pub(crate) use system::HOME_VISUALS;
pub(crate) use system_io::MIDI_TO_COMPUTER;
pub(crate) use voice::{
    drum_voice_labels, gate_ms_offered, sample_slot_playback_item, vibrato_item, ENV_ATTACK_MS,
    ENV_DECAY_MS, ENV_RELEASE_MS, ENV_SUSTAIN_PCT, FILTER_ENV_AMOUNT_PCT, FILTER_KEY_TRACKING_PCT,
    FILTER_RESONANCE,
};
mod voice_config_read;
mod voice_shaping_groups;

pub(crate) use binding_picker::is_own_setting;
pub(crate) use click_picker::{behavior_action_label, behavior_action_shown};
pub(crate) use fx::{
    fx_bus_slot_children_for_key, global_fx_slot_children_for_key, slot_group_label,
    FX_BUSES_LABEL, GLOBAL_FX_LABEL,
};
pub(crate) use fx_params::{fx_param_curve, fx_param_offered, fx_param_row, phase_lock_item};
pub(in crate::native_menu) use item_builders::*;
pub(crate) use item_builders::{mark_active, number_curve_for_key};
pub(crate) use link_delay_stamps::delay_stamp_group_label;
pub use model_input::NativeMenuPressResult;
pub(crate) use options::{is_valid_fx_bus_slot_type, is_valid_global_fx_slot_type};
pub(crate) use play::play_fx_param_row;
pub(crate) use play_faders::{FADERS_PAGE_KEY, FADER_TILE_TARGET, FADER_TILE_TYPES};
pub(crate) use section_labels::RESTART_LAYER_LABEL;
pub use types::*;

use model_root::build_root;

pub(crate) fn sample_display_name(path: &str, availability: NativeSampleAvailability) -> String {
    let filename = path
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(path);
    if availability == NativeSampleAvailability::Unavailable {
        format!("N/A-{filename}")
    } else {
        filename.to_string()
    }
}

#[cfg(test)]
mod tests;
