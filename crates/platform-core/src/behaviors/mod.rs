mod behavior_config;
mod behavior_world;
mod catalog;
mod cellular;
mod fields;
mod games;
mod geometry;
mod growth;
mod listening;
mod motion;
mod native_behavior;
mod native_impl;
mod pages;
mod particle_world;
mod pattern_music;
mod play;
mod step_events;

#[cfg(test)]
mod activate_cadence_table;
#[cfg(test)]
mod activate_cadence_tests;
#[cfg(test)]
mod clear_grid_tests;
#[cfg(test)]
mod liveness_probe_tests;
#[cfg(test)]
mod native_behavior_transport_tests;
#[cfg(test)]
mod note_pairing_tests;
#[cfg(test)]
mod option_sweep_tests;
#[cfg(test)]
mod palette_tests;
#[cfg(test)]
mod pattern_edit_tests;
#[cfg(test)]
mod pattern_groove_tests;
#[cfg(test)]
mod pattern_music_tests;
#[cfg(test)]
mod saved_state_bounds_tests;
#[cfg(test)]
mod saved_state_load_golden;
#[cfg(test)]
mod seeded_behavior_golden_frames;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tile_intensity_tests;
#[cfg(test)]
mod unreadable_fields_tests;

pub(crate) use behavior_config::LitTile;
pub use behavior_config::{KeptAtRestart, PlayStyle};
use behavior_world::{interval_due, BehaviorWorld};
pub use catalog::{behavior_catalog, behavior_categories, BehaviorCatalogEntry, BehaviorCategory};
pub use native_behavior::{
    get_native_behavior, list_native_behavior_ids, NativeBehavior, NativeBehaviorState,
};
pub use native_impl::{unreadable_fields, world_setting, KeysQuantize};
pub use pages::{Pages, PAGE_X, PAGE_Y, PREPARE};
pub use pattern_music::PatternBehaviorState;
pub(crate) use step_events::step_events;
