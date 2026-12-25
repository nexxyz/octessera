mod audio_config;
mod drum_config;
mod drum_state;
mod dsp_config;
mod engine;
mod engine_event;
mod fx;
mod fx_kind;
mod fx_param;
mod fx_param_glide;
mod fx_param_ranges;
mod fx_params;
mod grid_lock;
mod note_glide;
mod param_path_validation;
mod pluck_config;
mod pluck_dispersion;
mod pluck_string;
mod runtime_state;
mod scalar_param;
mod signal_tap;
mod slot_bend;
mod steal_declick;
mod synth_voice_pool;
mod tempo_clock;
#[cfg(test)]
mod tests;
mod types;
mod unison;
mod vibrato;
mod voice_pool;
mod voicing_config;

pub use audio_config::{
    normalize_audio_config, normalize_fx_slot, normalize_instrument_slot_config,
    NormalizedAudioConfig, NormalizedInstrumentSlot, NormalizedSampleConfig,
};
pub use dsp_config::{BusIdleThreshold, DspRuntimeConfig, WorkerWarningThreshold};
#[cfg(all(feature = "routing-tree-executor", any(test, feature = "test-support")))]
pub use engine::RoutingTreePipelineProbe;
#[cfg(all(any(test, feature = "test-support"), feature = "routing-tree-executor"))]
pub use engine::SourceWorkerHoldControl;
pub use engine::ROUTING_TREE_WORKER_THREAD_NAMES;
#[cfg(all(any(test, feature = "test-support"), feature = "routing-tree-executor"))]
pub use engine::{
    install_source_worker_shutdown_probe_for_test, SourceWorkerOwnerIdentity,
    SourceWorkerShutdownProbeGuard,
};
pub use engine::{
    prepare_audio_config, prepare_fx_bus_slot, prepare_global_fx_slot,
    prepare_instrument_slot_config, prepare_instruments_config,
    prepare_momentary_fx_start_with_epoch, prepare_momentary_fx_update, CrushParams,
    DubThrowParams, FreezeParams, MomentaryFxParams, OctaveSweepParams, PitchShiftParams,
    PreparedAudioConfig, PreparedFxBusSlot, PreparedGlobalFxSlot, PreparedInstrumentSlot,
    PreparedInstrumentsConfig, PreparedMomentaryFxStart, PreparedMomentaryFxUpdate,
    RetiredAudioState, ReverseParams, SourceWorkerHealth, SourceWorkerHealthSnapshot,
    SourceWorkerMode, SourceWorkerRenderDisposition, SourceWorkerRetirement,
    SourceWorkerRetirementError, SourceWorkerShutdown, SourceWorkerStartHook, StutterParams,
    SyncedLen, SynthEngine, TapeStopParams, TranceGateParams, WashParams, WorkStamp,
    BLOCK_SLOT_SCRATCH_FRAMES, BUS_CHAIN_SLOT_COST_UNITS, SOURCE_WORKER_MAX_COST_UNITS,
    SOURCE_WORKER_SAMPLE_COST_UNITS, SOURCE_WORKER_SYNTH_COST_UNITS,
};
#[cfg(feature = "routing-tree-executor")]
pub use engine::{SourceWorkerLifecycle, SourceWorkerRuntime, SourceWorkerSetupError};
pub use engine_event::EngineEvent;
pub use fx::REVERB_COMB_LENGTHS;
pub use fx_kind::fx_listens_to_source;
pub use fx_param::{FxParamId, FxParamMutation};
pub use fx_params::{fx_param_saved_range, MOD_DELAY_MAX_MS};
pub use note_glide::{GlideConfig, GlideMode, GLIDE_TIME_MS_MAX};
pub use param_path_validation::{
    validate_fm_param_path, validate_fx_type, validate_momentary_fx_type,
    validate_pluck_param_path, validate_sample_bank_param_path, validate_synth_param_path,
};
pub use scalar_param::{
    DrumParamId, FmParamId, GlideUnisonParamId, PluckParamId, SampleBankParamId, SampleSlotField,
    ScalarMutation, SynthParamId, VibratoParamId,
};
pub use signal_tap::{master_signal_tap, SignalSource, SignalTap};
pub use slot_bend::{
    bend_position, bend_semitones, BEND_LSB, BEND_MSB, BEND_SPAN_ST, FILTER_CUTOFF_CC,
    FILTER_RESONANCE_CC, FORGET_FILTER_CC, MIRROR_BEND_LSB, MIRROR_BEND_MSB, OUT_CHANNEL_PRESSURE,
    OUT_POLY_KEY, OUT_POLY_PRESSURE,
};
pub use tempo_clock::TempoAnchor;
pub use types::{
    default_synth_config, AudioLoadStatus, AutoStartLoads, BlockPeak, DrumConfig, DrumSound,
    DrumVoiceConfig, EnvConfig, FilterConfig, FilterType, FmConfig, FmRatio, FxBusConfig,
    FxBusSlotConfig, InstrumentMixerConfig, InstrumentSlotConfig, InstrumentsConfig,
    MasterFxConfig, MixerConfig, MixerRoute, MomentaryFxTarget, OscConfig, PluckConfig,
    SampleBankConfig, SampleBuffer, SampleLoopMode, SamplePlaybackConfig, SampleShapeConfig,
    SampleSlotConfig, SynthConfig, SynthProfileSnapshot, VoiceStealingMode, BUS_COUNT,
    BUS_SLOTS_PER_BUS, DEFAULT_AUDIO_RENDER_QUANTUM_FRAMES, DEFAULT_AUDIO_SAMPLE_RATE,
    DEFAULT_PAN_POSITIONS, GLOBAL_FX_SLOT_COUNT, INSTRUMENT_SLOT_COUNT,
    MAX_CONTROL_EVENTS_PER_CALLBACK, MAX_TEMPO_BPM, MAX_VOICES_PER_SLOT, MIN_TEMPO_BPM,
    PAD_PITCH_CENTS_LIMIT, SAMPLER_FIRST_NOTE, SAMPLE_GAIN_MAX_PCT, SAMPLE_LOOP_FADE_MAX_MS,
    SAMPLE_SLOTS_PER_INSTRUMENT, SAMPLE_VOICE_LANE_CAPACITY, SAMPLE_VOICE_RETIREMENT_CAPACITY,
    SLOT_MAX_VOICES_DEFAULT, SYNTH_VOICE_LANE_CAPACITY,
};
pub use unison::{UnisonConfig, UNISON_DETUNE_CENTS_MAX, UNISON_VOICES_MAX};
pub use vibrato::{
    VibratoConfig, VIBRATO_DELAY_MS_MAX, VIBRATO_DEPTH_CENTS_MAX, VIBRATO_PHASE_DEG_MAX,
    VIBRATO_RATE_CENTI_HZ, VIBRATO_RATE_PULSES,
};
pub use voicing_config::VoicingConfig;

#[cfg(test)]
mod test_allocator {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    thread_local! {
        static ENABLED: Cell<bool> = const { Cell::new(false) };
        static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
        static DEALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    }

    struct CountingAllocator;

    // SAFETY: every method forwards unchanged to `System` with the caller's layout and pointer, so `System`'s allocator contract holds; counting only touches thread-local Cells.
    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let pointer = System.alloc(layout);
            count_allocation();
            pointer
        }

        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            ENABLED.with(|enabled| {
                if enabled.get() {
                    DEALLOCATIONS.with(|deallocations| deallocations.set(deallocations.get() + 1));
                }
            });
            System.dealloc(pointer, layout);
        }

        unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            let pointer = System.realloc(pointer, layout, new_size);
            count_allocation();
            count_deallocation();
            pointer
        }
    }

    #[global_allocator]
    static ALLOCATOR: CountingAllocator = CountingAllocator;

    fn count_allocation() {
        ENABLED.with(|enabled| {
            if enabled.get() {
                ALLOCATIONS.with(|allocations| allocations.set(allocations.get() + 1));
            }
        });
    }

    fn count_deallocation() {
        ENABLED.with(|enabled| {
            if enabled.get() {
                DEALLOCATIONS.with(|deallocations| deallocations.set(deallocations.get() + 1));
            }
        });
    }

    pub(crate) fn count_allocations_and_deallocations<F, R>(operation: F) -> (R, usize, usize)
    where
        F: FnOnce() -> R,
    {
        ALLOCATIONS.with(|allocations| allocations.set(0));
        DEALLOCATIONS.with(|deallocations| deallocations.set(0));
        ENABLED.with(|enabled| enabled.set(true));
        let result = operation();
        ENABLED.with(|enabled| enabled.set(false));
        let allocations = ALLOCATIONS.with(Cell::get);
        let deallocations = DEALLOCATIONS.with(Cell::get);
        (result, allocations, deallocations)
    }
}

#[cfg(test)]
mod capability_tests {
    use super::{
        MAX_CONTROL_EVENTS_PER_CALLBACK, SAMPLE_VOICE_LANE_CAPACITY,
        SAMPLE_VOICE_RETIREMENT_CAPACITY, SYNTH_VOICE_LANE_CAPACITY,
    };

    const _: () = assert!(
        SAMPLE_VOICE_RETIREMENT_CAPACITY
            == SAMPLE_VOICE_LANE_CAPACITY + (2 * MAX_CONTROL_EVENTS_PER_CALLBACK)
    );

    #[test]
    fn physical_voice_lane_capacities_match_the_capability_contract() {
        assert_eq!(SYNTH_VOICE_LANE_CAPACITY, 256);
        assert_eq!(SAMPLE_VOICE_LANE_CAPACITY, 256);
        assert_eq!(
            SAMPLE_VOICE_RETIREMENT_CAPACITY,
            SAMPLE_VOICE_LANE_CAPACITY + (2 * MAX_CONTROL_EVENTS_PER_CALLBACK)
        );
    }
}
