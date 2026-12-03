mod behavior_config;
mod behavior_native_lifecycle;
mod catalog;
mod cellular;
mod fields;
mod games;
mod geometry;
mod growth;
mod motion;
mod native_behavior;
mod native_behavior_dispatch;
mod native_behavior_render;
mod native_behavior_serialize;
mod native_behavior_tick;
mod native_behavior_transport;
mod native_impl;
mod pattern_music;
mod play;

#[cfg(test)]
mod activate_cadence_table;
#[cfg(test)]
mod activate_cadence_tests;
#[cfg(test)]
mod liveness_probe_tests;
#[cfg(test)]
mod native_behavior_transport_tests;
#[cfg(test)]
mod option_sweep_tests;
#[cfg(test)]
mod palette_tests;
#[cfg(test)]
mod pattern_music_tests;
#[cfg(test)]
mod saved_state_bounds_tests;
#[cfg(test)]
mod seeded_behavior_golden_frames;
#[cfg(test)]
mod tests;

pub use behavior_config::PlayStyle;
pub use catalog::{behavior_catalog, behavior_categories, BehaviorCatalogEntry, BehaviorCategory};
pub use native_behavior::{
    get_native_behavior, list_native_behavior_ids, NativeBehavior, NativeBehaviorState,
};
pub use native_impl::KeysQuantize;
pub use pattern_music::PatternBehaviorState;
