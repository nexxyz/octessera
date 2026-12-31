use crate::native_menu::{
    NativeAuxBindingConfig, NativeLinkLfoConfig, NativeMenuAction, NativeMenuModel,
    NativeParamBindingSpec, NativeParamModsConfig, NativeSampleAvailability, NativeSamplePlayback,
};
#[cfg(test)]
use crate::protocol::{HostMessage, RunnerMessage, RuntimeAudioCommand, RuntimeStoreResult};
use crate::protocol::{
    MidiPort, RuntimeErrorCode, RuntimeMomentaryFxTarget, RuntimePlatformEffect,
    RuntimeSetupPortalPhase, RuntimeSetupPortalStatus, RuntimeSystemInfo, RuntimeSystemInfoError,
    RuntimeTransportState, RuntimeUserDataRestorePhase, RuntimeUserDataRestoreStatus,
    RuntimeUserDataTransferPhase, RuntimeUserDataTransferStatus, SampleEntry, SyncSource,
};
use crate::runtime::CoreRunner;
#[cfg(test)]
use crate::runtime::RuntimeConfig;
use crate::timing_units::{note_unit_from_pulses, note_unit_to_pulses};
use defaults::{
    default_fx_buses, default_global_fx_params, default_global_fx_slots, default_instruments,
    derive_bus_name, derive_instrument_name, fx_default_params, fx_slot_payload,
};
use grid_assign::GridAssign;
use modulation::keys::{parse_behavior_setting_key, parse_instrument_binding_key};
#[cfg(test)]
use pad_hits::sampler_pad_velocity;
use platform_core::{
    AxisStrategy, BehaviorActionInput, BehaviorConfigItem, BehaviorConfigItemType, DeviceInput,
    GridInteraction, InterpretationProfile, NativeBehavior, NativeBehaviorState, NativeLayerEngine,
    NativeLayerEngineConfig, NoteBehavior, RangeMode, TickStrategy, TriggerAction, TriggerTarget,
    BUS_COUNT, GLOBAL_FX_SLOT_COUNT, GRID_HEIGHT, GRID_WIDTH, INSTRUMENT_COUNT, LAYER_COUNT,
    PAN_POSITION_COUNT, PLAY_FX_MAX_CONCURRENT, SAMPLE_SLOT_COUNT,
};
#[cfg(test)]
use platform_core::{MusicalEvent, TileTriggerIntent};
use play_pages::{ActivePlayMode, PlayMode};
use realtime_engine::synth::{DspRuntimeConfig, MixerRoute, VoiceStealingMode};
use serde_json::{json, Value};
#[cfg(any(test, feature = "test-support"))]
use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

mod action_bindings;
mod action_control;
mod action_platform_effects;
mod added_config_keys;
mod algorithm;
mod apply_payload;
mod apply_system_document;
mod arp_pattern_assign;
mod audio_config_revisions;
mod audio_io_settings;
mod audio_optimization;
mod audio_out;
mod audio_outputs;
mod audio_overload;
mod aux_auto_map;
mod aux_binding_payload_apply;
mod aux_generated_behavior_turn;
mod aux_hints;
mod aux_priority;
mod aux_turn_input;
mod behavior_config_recomposition;
mod behavior_menu;
mod behavior_target_menu;
mod binding_payload;
mod binding_specs;
mod bluetooth;
mod bound_behavior_click;
mod canonical_presentation;
mod clear_patch_state;
mod config;
mod config_document_presence;
mod config_documents;
mod config_dto;
mod config_schema;
mod config_schema_validation;
mod config_snapshot;
mod configuration_transaction;
mod confirmation_dialog_policy;
mod construction;
mod defaults;
mod deferred_flush;
mod delay_fx_timing;
mod delay_stamps;
mod delay_time_upgrade;
mod device_config_apply;
mod device_input;
mod display_animations;
mod display_deadlines;
mod display_transients;
pub(crate) mod drum_config;
mod patch_completeness;
mod playback_hold;
pub(crate) use drum_config::{drum_voice_default, DRUM_SOUNDS};
mod drum_control;
pub(crate) mod drum_pads;
mod factory_payload;
mod fx_param_codec;
pub(crate) mod fx_param_specs;
mod fx_targets;
mod fx_timing_params;
pub(crate) mod glide_unison;
mod grid_assign;
mod grid_coords;
mod held_inputs;
mod held_keys;
mod help_text;
mod instrument_audio_payload;
mod instrument_runtime;
mod instrument_type;
mod json_path;
pub(crate) mod json_voice_fields;
pub(crate) mod launch;
mod layer_behavior_config;
mod layer_replacement;
mod layer_state;
mod led_color;
mod lenient_load;
mod lfo_sub_pulse;
mod link_arp;
mod link_arp_clock;
mod link_arp_mode;
mod link_arp_order;
mod link_arp_pattern;
mod link_arp_pool;
mod link_arp_repitch;
mod link_delay_queue;
mod link_retarget;
mod link_routing;
mod link_scan;
mod link_step_span;
mod link_timing_upgrade;
mod live_keys;
mod local_patch_document;
mod menu_apply;
mod menu_catch_up;
mod menu_key_upgrade;
mod message_dispatch;
mod midi_cc_in;
mod midi_drum;
mod midi_note_in;
mod midi_note_pads;
mod mix_mutes;
mod modal_popups;
mod modulation;
#[cfg(test)]
mod music_first;
mod native_layer;
#[cfg(test)]
mod native_persistence_completion_tests;
mod note_gate;
mod note_stamps;
#[cfg(test)]
mod numeric_encoder_tests;
#[cfg(test)]
mod patch_load_admission_tests;
mod patch_load_after_save;
mod patch_sample_path;
#[cfg(test)]
mod persistence_intent_tests;
mod retired_config_keys;
mod saved_copies;
#[cfg(test)]
mod system_document_tests;
#[cfg(test)]
mod system_store_result_tests;
mod target_curve;
mod tick_keys;
mod tile_holders;
pub(crate) mod vibrato;
pub(crate) mod voice_param_rows;
pub(crate) mod voice_shaping_rows;
pub(crate) use modulation::audio::is_live_link_lfo_target as is_live_link_lfo_target_for_picker;
mod aux_view;
mod behavior_settings;
mod error_presentation_results;
mod hardware_test;
mod key_drains;
mod key_sound;
mod lane_sources;
mod link_events;
mod link_fields;
mod link_payload;
mod midi_results;
mod midi_settings;
mod missing_samples;
mod note_set_selection;
mod offered_choices;
mod oled_sleep;
mod outbox;
mod overlays;
mod overlays_fn;
mod pad;
mod pad_assignment;
mod pad_hits;
mod pad_stamp;
mod page_rows;
mod pan_mapping;
mod pan_position;
mod patch_device_payload;
mod patch_persistence_error;
mod patch_store;
mod performance_view;
mod persistence_intent;
mod pitch_mapping_change;
mod play_control;
pub(crate) mod play_fx;
pub(crate) mod play_pages;
mod play_transpose;
pub(crate) mod played_bends;
mod player;
mod portable_patch_validation;
mod preset_native_completion;
mod random_streams;
mod restart_settings;
mod runner_config;
mod runtime_config;
mod runtime_io;
mod sample_browser;
mod sample_paths;
mod sample_slot_bindings;
mod scan_lanes;
mod setup_portal_state;
mod setup_system_results;
mod signal_view;
pub(crate) mod slot_bend;
mod slot_control;
mod snapshot;
mod sound_analysis;
mod sound_listening;
mod state_instrument_types;
mod state_link;
mod state_play_types;
mod state_types;
mod store;
mod synth_config;
mod system_info;
mod system_persistence;
pub(crate) mod system_scalars;
#[cfg(any(test, feature = "test-support"))]
mod test_support;
pub(crate) mod timing_rows;
mod toast;
mod trigger_probability;
mod type_memory;
mod type_switch;
mod typed_slot_documents;
mod typed_slot_key_upgrade;
mod usb_data_role;
mod user_data;
pub(crate) mod velocity_shape;
mod wheels;
mod xy_smoothing;

use crate::{clean_preset_name, fresh_preset_name};
pub(crate) use added_config_keys::{raise_old_fixed_voice_caps, with_added_keys};
pub use audio_optimization::AudioOptimization;
pub use audio_outputs::AudioOutputSet;
pub(crate) use audio_outputs::JACK_AUDIO_REQUIRED_MESSAGE;
pub(crate) use aux_priority::AuxPriority;
pub use config_documents::{
    compose_system_patch_documents, saved_patch_header, split_system_patch_documents,
    SystemPatchDocuments,
};
pub use config_schema_validation::is_valid_fx_string_param;
pub use config_snapshot::NativeConfigSnapshot;
pub(crate) use delay_stamps::{DelayStamp, MAX_RETRIGGER_COUNT};
pub use instrument_type::InstrumentType;
pub(crate) use launch::LaunchAt;
pub(crate) use link_arp_mode::{ArpMode, ArpSpeed, ArpTiming};
pub(crate) use link_arp_pattern::{
    ArpDegrees, ArpDirection, ArpPattern, StepVariant, PATTERN_STEPS,
};
pub(crate) use link_scan::{
    scan_line_strategy, ScanAxis, ScanDirection, ScanLanes, ScanMapping, ScanMode,
};
pub(crate) use midi_settings::MidiSendInstruments;
pub(crate) use modulation::source::ModulationAxis;
pub(crate) use note_stamps::NoteMode;
pub use persistence_intent::NativePersistenceIntent;
pub(crate) use retired_config_keys::{is_retired_system_setting, without_retired_keys};
pub use runner_config::NativeRunnerConfig;
pub use snapshot::scene::{
    NativeControlButtonPresentation, NativeGridPresentation, NativeHardwarePresentation,
    NativeHdmiMode, NativeHdmiPresentation, NativeLedPresentation, PresentationScene,
};
pub use sound_analysis::set_signal_analysis_worker_start;
pub(crate) use state_instrument_types::{NativeInstrumentSlot, NativeSampleBrowser};
pub(crate) use state_link::{
    LaneCurve, NativeLinkArp, NativeLinkAxis, NativeLinkEvent, NativeLinkIntensity,
    NativeLinkLayer, NativeValueLane, NativeWheelLanes, MAX_INTENSITY_AMOUNT_PCT,
};
pub(crate) use state_types::NativeFxBus;
pub(crate) use synth_config::cutoff_hz_to_display;
pub use usb_data_role::{DeviceIoConfig, UsbDataRole};
pub(crate) use user_data::patch_document::{
    apply_user_data_patch_payload, normalize_user_data_patch_payload,
    validate_user_data_config_payload,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeManualSaveRequest {
    Default,
    Preset {
        name: String,
        mode: Option<crate::PresetSaveMode>,
        rename_from: Option<String>,
    },
}

use binding_payload::*;
use binding_specs::*;
use config_dto::*;
use config_schema::*;
use config_schema_validation::*;
use configuration_transaction::ConfigurationRuntimePlan;
use display_transients::{DisplayTransientPresentation, TransportFlash};
use factory_payload::*;
use fx_targets::*;
use grid_coords::*;
use hardware_test::NativeHardwareTest;
use help_text::*;
use instrument_audio_payload::*;
use instrument_runtime::*;
use json_path::*;
use link_payload::*;
use local_patch_document::*;
use modulation::instrument_numeric::*;
use modulation::process::ModulationProcessState;
use modulation::tile_routing::RoutedMusicalEvents;
use native_layer::NativeLayer;
use outbox::NativeRunnerOutbox;
use pan_position::*;
use patch_device_payload::*;
use patch_sample_path::*;
use portable_patch_validation::*;
use restart_settings::RestartSettingsState;
use sample_paths::*;
use state_instrument_types::*;
use state_link::*;
use state_play_types::*;
use state_types::*;
use synth_config::*;
use system_info::*;
use trigger_probability::payload::*;
pub(crate) use trigger_probability::TriggerProbabilityMode;
use trigger_probability::{TileProbability, TileProbabilityMap};
use user_data::restore_state::*;
use xy_smoothing::*;

const DEFAULT_ALGORITHM_STEP_RED: u32 = 12;
const DEFAULT_XY_SMOOTHING_MS: u16 = 80;
const OLED_BODY_ROWS: usize = 8;
#[cfg(not(test))]
const OLED_STARTUP_SPLASH_MS: u64 = 1_500;
#[cfg(test)]
const OLED_STARTUP_SPLASH_MS: u64 = 0;
const OLED_SLEEP_SPLASH_MS: u64 = 3_000;
const OLED_STARTUP_SPLASH_KEY: &str = "startup";
const OLED_SLEEP_SPLASH_KEY: &str = "sleep";
const OLED_SHUTDOWN_SPLASH_KEY: &str = "shutdown";
const OLED_SHUTDOWN_SPLASH_FAILSAFE_MS: u64 = 30_000;
const AUTO_SAVE_FLASH_MS: u64 = 650;
const FACTORY_LOAD_DELAY_MS: u64 = 24;

pub struct NativeRunner {
    base_interpretation_profile: InterpretationProfile,
    dsp_config: DspRuntimeConfig,
    audio_io: audio_io_settings::NativeAudioIoSettings,
    transport: NativeTransportState,
    delayed_link_events: Vec<Vec<DelayedRoutedEvents>>,
    /// Counts the routings, so a tile's Off drops only what its tile queued before it.
    link_routings: u64,
    link_arp: link_arp_pool::LinkArpState,
    display: NativeDisplayState,
    sound_listening: sound_listening::SoundListening,
    midi: midi_settings::NativeMidiSettings,
    patch_store: patch_store::NativePatchStore,
    outbox: NativeRunnerOutbox,
    midi_outputs: Vec<MidiPort>,
    midi_inputs: Vec<MidiPort>,
    midi_status: Option<String>,
    /// The desktop's audio outputs as `Audio Out` lists them; empty on the boards.
    audio_out: Vec<(String, String, bool)>,
    midi_port_reports: midi_results::MidiPortReports,
    bluetooth: bluetooth::NativeBluetoothState,
    /// Board Wi-Fi radio switch; it lasts across reboots and Live Show Mode never changes it.
    wifi_enabled: bool,
    voice_stealing_mode: VoiceStealingMode,
    play_mode: PlayMode,
    active_play_mode: ActivePlayMode,
    drum_selected_voices: Vec<usize>,
    play_fx_selected: play_fx::config::PlayFxConfig,
    grid_assign: Option<GridAssign>,
    play_fx_assignments: Vec<NativePlayFxAssignment>,
    active_play_fx: Vec<NativeActivePlayFx>,
    /// Play FX tiles still held under a newer press of their type, oldest first.
    displaced_play_fx: Vec<(String, String)>,
    xy: NativeXyState,
    aux_auto_map_enabled: bool,
    aux_priority: AuxPriority,
    play_live: play_pages::PlayLiveState,
    /// When what the Launch page does comes, saved with the patch.
    launch_at: LaunchAt,
    transpose: play_transpose::PlayTranspose,
    held_keys: held_keys::HeldKeys,
    /// The note-offs drains, key-ups and releases outside a step leave to send with the next
    /// messages.
    pending_note_offs: RoutedMusicalEvents,
    layers: Vec<NativeLayer>,
    /// Whose sound each layer listens to, Off for a behavior that does not listen. Kept together
    /// and beside the layers, so a clock pulse asks them all at once.
    listen_to: [sound_listening::ListenTo; LAYER_COUNT],
    random_seed: u16,
    seeded_link_streams: random_streams::LinkStreams,
    unseeded_link_streams: random_streams::LinkStreams,
    unseeded_build_seeds: [u64; LAYER_COUNT],
    link_lfos: [NativeLinkLfo; GLOBAL_LFO_COUNT],
    midi_cc_mappings: [midi_cc_in::NativeMidiCcMapping; midi_cc_in::MIDI_CC_SLOT_COUNT],
    midi_cc_learn: Option<midi_cc_in::MidiCcLearn>,
    slot_bends: slot_bend::SlotBends,
    slot_filters: slot_control::SlotFilters,
    played_bends: played_bends::PlayedBends,
    live_keys: Vec<live_keys::LiveKey>,
    tile_holders: tile_holders::TileHolders,
    faders: play_pages::faders::NativeFaders,
    modulation_process: ModulationProcessState,
    aux_bindings: Vec<Option<NativeAuxBinding>>,
    shift_aux_bindings: Vec<Option<NativeAuxBinding>>,
    active_layer_index: usize,
    instruments: Vec<NativeInstrumentSlot>,
    fx_buses: Vec<NativeFxBus>,
    global_fx_slots: Vec<String>,
    global_fx_params: Vec<Value>,
    global_fx_memory: Vec<type_memory::TypeMemory>,
    play_fx_memory: type_memory::TypeMemory,
    sample_browser: Option<NativeSampleBrowser>,
    sample_availability: Vec<Vec<NativeSampleAvailability>>,
    sample_builtin_favourite_dirs: Vec<String>,
    sample_favourite_dirs: Vec<String>,
    menu: NativeMenuModel,
    auto_save_default: bool,
    rolling_backups: bool,
    config_dirty: bool,
    config_revision: u64,
    dirty_revision: Option<u64>,
    audio_revisions: audio_config_revisions::NativeAudioConfigRevisions,
    pending: NativePendingState,
    /// The patch the check before a load prepared, for that load to take instead of preparing
    /// it again.
    prepared_patch_load: Option<PreparedPatchLoad>,
    playback_hold: std::sync::Arc<std::sync::atomic::AtomicBool>,
    restart_settings: RestartSettingsState,
    #[cfg(test)]
    behavior_state_serialization_calls: Cell<usize>,
    #[cfg(test)]
    layer_behavior_rebuilds: usize,
    #[cfg(test)]
    fast_autosave_marks: usize,
    #[cfg(test)]
    modulation_process_calls: usize,
    /// Every layer drain since tests last took them, with the slots it released.
    #[cfg(test)]
    test_layer_drains: Vec<(usize, u16)>,
    /// Every release a Delay queue took in since tests last took them, as (layer, slot, pitch,
    /// tile).
    #[cfg(test)]
    test_queued_releases: Vec<(usize, u8, u8, Option<u8>)>,
    #[cfg(test)]
    layer_link_refreshes: usize,
    #[cfg(any(test, feature = "test-support"))]
    test_snapshot_failure: Cell<bool>,
}

#[cfg(test)]
mod tests;
