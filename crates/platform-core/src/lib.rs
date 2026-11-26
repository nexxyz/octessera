mod behavior;
mod behavior_random;
mod behaviors;
mod engine;
mod events;
mod grid;
mod interpretation;
mod interpretation_scan;
pub use interpretation_scan::{scan_bar_position, DegreeLayout};
mod mapping;
mod note_sets;
pub mod palette;
mod platform_capabilities;
mod transforms;

pub use behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorConfigItemType, BehaviorContext,
    BehaviorRenderModel, BehaviorRenderPalette, DeviceInput, GridInteraction, StepPhase,
    TileTriggerType,
};
pub use behavior_random::{
    entropy_seed, stream_seed, RandomSeed, RANDOM_DOMAIN_BUILD, RANDOM_DOMAIN_LINK,
};
pub use behaviors::{
    behavior_catalog, behavior_categories, get_native_behavior, list_native_behavior_ids,
    BehaviorCatalogEntry, BehaviorCategory, KeysQuantize, NativeBehavior, NativeBehaviorState,
    PlayStyle,
};
pub use engine::{NativeInputResult, NativeLayerEngine, NativeLayerEngineConfig, NativeTickResult};
pub use events::MusicalEvent;
pub use grid::{
    display_to_logical_index, display_to_logical_tile, grid_index, logical_grid_index,
    logical_to_display_index, logical_to_display_tile, GridDimensions, GRID_HEIGHT, GRID_WIDTH,
};
pub use interpretation::{
    extract_transitions, interpret_grid, AxisStrategy, GridSnapshot, InterpretationEventProfile,
    InterpretationProfile, InterpretationStateProfile, TickStrategy, TileTransition,
    TileTransitionKind, TileTriggerIntent, TileTriggerKind,
};
pub use mapping::{
    default_mapping_config, map_intents_to_musical_events, MappingConfig, MappingResult, RangeMode,
    TriggerAction, TriggerTarget,
};
pub use note_sets::{
    expand_note_set, note_set_by_id, note_set_categories, note_set_ids, note_set_registry,
    NoteSetCategory, NoteSetDefinition, NOTE_SET_CATEGORIES, NOTE_SET_REGISTRY, NOTE_SET_ROOTS,
};
pub use platform_capabilities::{
    PlatformCapabilities, AUDIO_RENDER_QUANTUM_FRAMES, AUX_ENCODER_COUNT, BUS_COUNT,
    GLOBAL_FX_SLOT_COUNT, INSTRUMENT_COUNT, LAYER_COUNT, OLED_HEIGHT, OLED_WIDTH,
    PAN_POSITION_COUNT, PLATFORM_CAPABILITIES, PLAY_FX_MAX_CONCURRENT, SAMPLE_SLOT_COUNT,
    SAMPLE_VOICE_LANE_CAPACITY, SCAN_SECTION_COUNTS, SYNTH_VOICE_LANE_CAPACITY,
};
pub use transforms::{apply_global_sound, GlobalSoundConfig, NoteBehavior, VelocityCurve};
