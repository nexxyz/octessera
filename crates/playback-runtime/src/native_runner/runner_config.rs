use crate::protocol::SyncSource;

use platform_core::{
    InterpretationEventProfile, InterpretationProfile, InterpretationStateProfile, TickStrategy,
};
use serde_json::Value;

use super::AudioOptimization;

#[derive(Clone, Debug)]
pub struct NativeRunnerConfig {
    pub behavior_id: String,
    pub behavior_config: Value,
    pub interpretation_profile: InterpretationProfile,
    pub sync_source: SyncSource,
    pub bpm: f64,
    pub swing_a: u8,
    pub swing_b: u8,
    pub audio_optimization: AudioOptimization,
    pub audio_optimization_capacity_available: bool,
    pub jack_audio_required: bool,
    /// The host saves the default patch, presets and backups itself, from the runner's persistence
    /// intent and manual save requests, so the runner never sends them as effects.
    pub host_saves_patches: bool,
    pub usb_data_role_available: bool,
    pub sample_builtin_favourite_dirs: Vec<String>,
}

impl Default for NativeRunnerConfig {
    fn default() -> Self {
        Self {
            behavior_id: "life".into(),
            behavior_config: Value::Null,
            interpretation_profile: InterpretationProfile {
                event: InterpretationEventProfile { enabled: true },
                state: InterpretationStateProfile {
                    enabled: true,
                    tick: TickStrategy::WholeGridTransitions,
                },
                x_step: 1,
                y_step: 0,
            },
            sync_source: SyncSource::Internal,
            bpm: 120.0,
            swing_a: 4,
            swing_b: 4,
            audio_optimization: AudioOptimization::Latency,
            audio_optimization_capacity_available: false,
            jack_audio_required: false,
            host_saves_patches: false,
            usb_data_role_available: false,
            sample_builtin_favourite_dirs: Vec::new(),
        }
    }
}
