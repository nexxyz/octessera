//! Native runner and runtime protocol: menu model, transport and runtime status, snapshots, platform effects, and the host-facing runner contract.
#![recursion_limit = "256"]

pub mod audio_prep;
mod deferred_default_save;
mod delay_timing;
mod instrument_presets;
mod midi_port_identity;
mod midi_port_status;
mod native_help;
mod native_menu;
mod native_runner;
pub mod oled_frame;
mod preset_name_policy;
mod protocol;
mod pulse_stage_profile;
mod runtime;
mod runtime_audio_command;
pub mod sample_sandbox;
#[cfg(any(test, feature = "test-support"))]
pub mod scenario;
mod shipped_default_config;
mod timed_midi_sender;
mod timing_units;
pub mod user_data_bundle;

pub use deferred_default_save::{DeferredDefaultSave, DeferredDefaultSaveEntry};
pub use midi_port_identity::{
    midi_port_ids, midi_port_names, midi_ports, resolve_midi_port_id, MidiPortFinder, MidiPortMatch,
};
pub use midi_port_status::{midi_panic_status, midi_port_status, release_closed_midi_input_keys};
pub use native_runner::{
    compose_system_patch_documents, is_valid_fx_string_param, saved_patch_header,
    set_signal_analysis_worker_start, split_system_patch_documents, AudioOptimization,
    AudioOutputSet, DeviceIoConfig, InstrumentType, NativeConfigSnapshot,
    NativeControlButtonPresentation, NativeGridPresentation, NativeHardwarePresentation,
    NativeHdmiMode, NativeHdmiPresentation, NativeLedPresentation, NativeManualSaveRequest,
    NativePersistenceIntent, NativeRunner, NativeRunnerConfig, PresentationScene,
    SystemPatchDocuments, UsbDataRole,
};
pub use platform_core::MusicalEvent;
pub use preset_name_policy::{clean_preset_name, fresh_preset_name};
pub use protocol::{
    finished_recording_status, invalid_audio_command, musical_engine_event, recording_failure,
    recording_left_unfinished, recording_start_status, recording_still_saving_status,
    validate_audio_command, ClockArrival, DefaultSaveMode, HostMessage, MidiPort,
    MidiPortDirection, PadEvent, PadHit, PresetSaveMode, RunnerMessage, RuntimeAdapterError,
    RuntimeAudioCommand, RuntimeBluetoothDevice, RuntimeBluetoothDeviceAction,
    RuntimeBluetoothDeviceKind, RuntimeBluetoothPairing, RuntimeBluetoothStatus, RuntimeErrorCode,
    RuntimeErrorDomain, RuntimeErrorFacts, RuntimeErrorMetadata, RuntimeMomentaryFxTarget,
    RuntimeOperation, RuntimePlatformEffect, RuntimePlatformRequest, RuntimeRecovery,
    RuntimeSetupPortalDisposition, RuntimeSetupPortalErrorCode, RuntimeSetupPortalPhase,
    RuntimeSetupPortalStatus, RuntimeStatus, RuntimeStatusState, RuntimeStoreResult,
    RuntimeSystemInfo, RuntimeSystemInfoError, RuntimeTransportState, RuntimeUserDataRestorePhase,
    RuntimeUserDataRestoreStatus, RuntimeUserDataTransferPhase, RuntimeUserDataTransferStatus,
    SampleEntry, SampleLoadError, SyncSource, TempoAnchor, RECORDING_LEFT_POPUP,
    SETUP_PORTAL_SUFFIX_MAX_CHARS, USER_DATA_TRANSFER_CODE_ALPHABET,
    USER_DATA_TRANSFER_CODE_LENGTH,
};
pub use realtime_engine::synth::{BusIdleThreshold, DspRuntimeConfig, WorkerWarningThreshold};
pub use runtime::{
    CoreRunner, HostAdapter, MidiControlChange, MidiControlChangeBatch, MidiNote,
    NativeStoreRequest, PlaybackRuntime, RuntimeConfig, RuntimeDispatchInput, RuntimeIngest,
    RuntimePresentationMetrics,
};
pub use runtime_audio_command::{
    apply_runtime_audio_command, MomentaryFxTypes, RuntimeAudioCommandHost,
};
pub use shipped_default_config::{desktop_default_config, pi_default_config};
pub use store_files::is_valid_preset_name;
pub use timed_midi_sender::{MidiSink, TimedMidiSender};
pub use user_data_bundle::apply_user_data_patch_and_preferences;
pub use user_data_bundle::{
    apply_user_preference_delta, decode_user_data_bundle, encode_user_data_bundle,
    is_safe_user_data_media_id, is_safe_user_data_name, manifest_for_user_data_bundle,
    media_reference_from_bytes, new_user_data_bundle, preference_delta_from_config,
    validate_user_data_bundle, UserDataBundle, UserDataBundleMetadata, UserDataManifestEntry,
    UserDataManifestEntryKind, UserDataMediaKind, UserDataMediaReference, UserDataMusicalState,
    UserDataPreset, UserPreferenceDelta, USER_DATA_BUNDLE_KIND, USER_DATA_BUNDLE_SCHEMA_VERSION,
    USER_DATA_MAX_BUNDLE_BYTES, USER_DATA_MAX_ITEM_BYTES, USER_DATA_MAX_MANIFEST_ENTRIES,
    USER_DATA_MAX_MEDIA_BYTES, USER_DATA_MAX_MEDIA_REFERENCES, USER_DATA_MAX_METADATA_CHARS,
    USER_DATA_MAX_PRESETS, USER_DATA_MAX_PRESET_NAME_CHARS, USER_DATA_MAX_TOTAL_MEDIA_BYTES,
};

#[cfg(test)]
mod test_hang_guard;
#[cfg(test)]
mod tests;
