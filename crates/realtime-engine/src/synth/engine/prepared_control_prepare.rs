use super::super::fx::{fx_bus_state_from_params, master_fx_state_from_params};
use super::super::fx_params::{compile_fx_bus_params, FxBusParams, FxKind};
use super::super::types::{
    FxBusConfig, FxBusSlotConfig, InstrumentSlotConfig, InstrumentsConfig, MixerConfig,
    SampleBankConfig, VoiceStealingMode, BUS_SLOTS_PER_BUS, GLOBAL_FX_SLOT_COUNT,
    INSTRUMENT_SLOT_COUNT,
};
use super::bus_chain_owner::{fx_kind_cost, BusChainOwner};
use super::render_plan::{parse_instrument_kind, InstrumentKind};
use super::render_plan::{
    prepared_instrument_topology, render_plan_fx_slot, PreparedInstrumentTopology, RenderPlan,
};
use super::render_routing::FxBusOutputSpreadState;
use super::*;

#[derive(Clone)]
pub struct PreparedAudioConfig {
    pub(super) instruments: PreparedInstrumentsConfig,
    pub(super) sample_banks: Option<Vec<SampleBankConfig>>,
    pub(super) voice_stealing_mode: Option<VoiceStealingMode>,
    pub(super) patch_load: u64,
    pub(super) miss_epoch: u64,
}

impl PreparedAudioConfig {
    pub fn for_patch_load(mut self, patch_load: u64) -> Self {
        self.patch_load = patch_load;
        self
    }

    pub fn for_miss_epoch(mut self, miss_epoch: u64) -> Self {
        self.miss_epoch = miss_epoch;
        self
    }

    pub fn with_sample_banks(&self, sample_banks: Option<Vec<SampleBankConfig>>) -> Self {
        let mut prepared = self.clone();
        prepared.sample_banks = sample_banks;
        prepared
    }

    pub fn sample_banks(&self) -> Option<&[SampleBankConfig]> {
        self.sample_banks.as_deref()
    }
}

#[derive(Clone)]
pub struct PreparedInstrumentsConfig {
    pub(super) slots: Vec<PreparedInstrumentSlot>,
    pub(super) render_plan: RenderPlan,
    pub(super) pan_positions: usize,
    pub(super) master_volume: f32,
    pub(super) bus_mix: BusMixState,
    pub(super) master_slot_params: Vec<FxBusParams>,
    pub(super) master_slot_state: Vec<MasterFxState>,
    pub(super) master_active_slot_indices: Vec<usize>,
    pub(super) master_activity_frames: u32,
    pub(super) displaced_master_fx_states: Vec<MasterFxState>,
}

#[derive(Clone)]
pub struct PreparedInstrumentSlot {
    pub(super) render_plan: PreparedInstrumentTopology,
    pub(super) kind: InstrumentKind,
    pub(super) synth: SynthConfig,
    pub(super) drum_voices: [DrumVoiceConfig; 8],
    pub(super) render_config: SynthVoiceRenderConfig,
    pub(super) route: Option<usize>,
    pub(super) pan_pos: usize,
    pub(super) volume: f32,
    pub(super) vibrato: crate::synth::vibrato::VibratoConfig,
    pub(super) voicing: crate::synth::VoicingConfig,
}

#[derive(Clone)]
pub struct PreparedFxBusSlot {
    pub(super) render_plan: super::render_plan::RenderPlanFxSlot,
    pub(super) params: FxBusParams,
    pub(super) state: FxBusState,
    pub(super) displaced_chains: Vec<BusChainOwner>,
}

#[derive(Clone)]
pub struct PreparedGlobalFxSlot {
    pub(super) render_plan: super::render_plan::RenderPlanFxSlot,
    pub(super) params: FxBusParams,
    pub(super) state: MasterFxState,
    pub(super) displaced_states: Vec<MasterFxState>,
}

pub fn prepare_audio_config(
    instruments: InstrumentsConfig,
    sample_banks: Option<Vec<SampleBankConfig>>,
    voice_stealing_mode: Option<VoiceStealingMode>,
    sample_rate: u32,
) -> PreparedAudioConfig {
    let mut sample_banks = sample_banks;
    if let Some(banks) = sample_banks.as_mut() {
        banks.resize(INSTRUMENT_SLOT_COUNT, SampleBankConfig::default());
    }
    PreparedAudioConfig {
        instruments: prepare_instruments_config(instruments, sample_rate),
        sample_banks,
        voice_stealing_mode,
        patch_load: 0,
        miss_epoch: 0,
    }
}

pub fn prepare_instruments_config(
    config: InstrumentsConfig,
    sample_rate: u32,
) -> PreparedInstrumentsConfig {
    let render_plan = RenderPlan::from_config(&config);
    let pan_positions = config.pan_positions.max(1);
    let slots = config
        .instruments
        .into_iter()
        .take(INSTRUMENT_SLOT_COUNT)
        .map(prepare_instrument_slot)
        .collect();
    let bus_mix = prepare_bus_mixer_state(config.mixer.as_ref(), pan_positions, sample_rate);
    let (master_slot_params, master_slot_state, master_active_slot_indices) =
        prepare_master_mixer_state(config.mixer.as_ref());
    PreparedInstrumentsConfig {
        slots,
        render_plan,
        pan_positions,
        master_volume: (config.master_volume / 100.0).clamp(0.0, 1.0),
        bus_mix,
        master_slot_params,
        master_slot_state,
        master_active_slot_indices,
        master_activity_frames: 0,
        displaced_master_fx_states: Vec::with_capacity(GLOBAL_FX_SLOT_COUNT),
    }
}

pub fn prepare_instrument_slot_config(slot: InstrumentSlotConfig) -> PreparedInstrumentSlot {
    prepare_instrument_slot(slot)
}

fn prepare_instrument_slot(slot: InstrumentSlotConfig) -> PreparedInstrumentSlot {
    let render_plan = prepared_instrument_topology(&slot);
    let kind = parse_instrument_kind(&slot.kind);
    let (route, pan_pos, volume) = slot
        .mixer
        .as_ref()
        .map(|mixer| {
            (
                Some(slot_route(mixer.route)),
                mixer.pan_pos,
                (mixer.volume / 100.0).clamp(0.0, 1.0),
            )
        })
        .unwrap_or((None, 0, 1.0));
    let (synth, render_config) = if kind == InstrumentKind::Fm {
        let fm = slot.fm.unwrap_or_default();
        (
            fm.common_voice_config(),
            SynthVoiceRenderConfig::from_fm(fm),
        )
    } else if kind == InstrumentKind::Pluck {
        let pluck = slot.pluck.unwrap_or_default();
        (
            pluck.common_voice_config(),
            SynthVoiceRenderConfig::from_pluck(pluck),
        )
    } else if kind == InstrumentKind::Drum {
        let drum = slot.drum.as_ref().cloned().unwrap_or_default();
        (
            drum.common_voice_config(),
            SynthVoiceRenderConfig::from_drum(&drum),
        )
    } else {
        (slot.synth, SynthVoiceRenderConfig::from_config(slot.synth))
    };
    PreparedInstrumentSlot {
        render_plan,
        kind,
        synth,
        drum_voices: slot
            .drum
            .as_ref()
            .map_or_else(|| DrumConfig::default().voices, |drum| drum.voices),
        render_config,
        route,
        pan_pos,
        volume,
        vibrato: slot.vibrato,
        voicing: slot.voicing.clamped(),
    }
}

pub fn prepare_fx_bus_slot(
    fx_type: String,
    params: BTreeMap<String, Value>,
    sample_rate: u32,
) -> PreparedFxBusSlot {
    let config = FxBusSlotConfig::Config {
        kind: fx_type,
        params,
    };
    let render_plan = render_plan_fx_slot(&config);
    let params = compile_fx_bus_params(&config);
    PreparedFxBusSlot {
        render_plan,
        state: fx_bus_state_from_params(&params, sample_rate),
        params,
        displaced_chains: Vec::with_capacity(2),
    }
}

pub fn prepare_global_fx_slot(
    fx_type: String,
    params: BTreeMap<String, Value>,
) -> PreparedGlobalFxSlot {
    let config = FxBusSlotConfig::Config {
        kind: fx_type,
        params,
    };
    let render_plan = render_plan_fx_slot(&config);
    let params = compile_fx_bus_params(&config);
    PreparedGlobalFxSlot {
        render_plan,
        state: master_fx_state_from_params(&params),
        params,
        displaced_states: Vec::with_capacity(2),
    }
}

fn prepare_bus_mixer_state(
    mixer: Option<&MixerConfig>,
    pan_positions: usize,
    sample_rate: u32,
) -> BusMixState {
    let Some(mixer) = mixer else {
        return BusMixState::default();
    };
    let bus_count = mixer.buses.len();
    let mut output = BusMixState {
        chains: Vec::with_capacity(bus_count),
        pan_pos: Vec::with_capacity(bus_count),
        pan_gains: Vec::with_capacity(bus_count),
        volume: Vec::with_capacity(bus_count),
        output_spread_state: (0..bus_count)
            .map(|_| FxBusOutputSpreadState::new(sample_rate))
            .collect(),
    };
    for (bus_idx, bus) in mixer.buses.iter().enumerate() {
        let pan_pos = bus.pan_pos.min(pan_positions - 1);
        output.pan_pos.push(pan_pos);
        output
            .pan_gains
            .push(super::pan_law::pan_gains(pan_pos, pan_positions));
        output.volume.push((bus.volume_pct / 100.0).clamp(0.0, 1.0));
        let cfgs = bus_slot_configs(bus);
        let params: [FxBusParams; BUS_SLOTS_PER_BUS] =
            std::array::from_fn(|index| compile_fx_bus_params(&cfgs[index]));
        let states =
            std::array::from_fn(|index| fx_bus_state_from_params(&params[index], sample_rate));
        let costs = std::array::from_fn(|index| {
            fx_kind_cost(FxKind::parse(cfgs[index].kind_str()).unwrap_or(FxKind::None))
        });
        output
            .chains
            .push(BusChainOwner::new(bus_idx, params, states, costs));
    }
    output
}

fn prepare_master_mixer_state(
    mixer: Option<&MixerConfig>,
) -> (Vec<FxBusParams>, Vec<MasterFxState>, Vec<usize>) {
    let Some(master) = mixer.and_then(|mixer| mixer.master.as_ref()) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let slot_count = master.slots.len().min(GLOBAL_FX_SLOT_COUNT);
    let mut params_output = Vec::with_capacity(slot_count);
    let mut state_output = Vec::with_capacity(slot_count);
    let mut active_indices = Vec::with_capacity(slot_count);
    for (index, slot) in master.slots.iter().take(GLOBAL_FX_SLOT_COUNT).enumerate() {
        let params = compile_fx_bus_params(slot);
        if !matches!(params, FxBusParams::None) {
            active_indices.push(index);
        }
        state_output.push(master_fx_state_from_params(&params));
        params_output.push(params);
    }
    (params_output, state_output, active_indices)
}

fn bus_slot_configs(bus: &FxBusConfig) -> [FxBusSlotConfig; BUS_SLOTS_PER_BUS] {
    let mut configs = std::array::from_fn(|_| FxBusSlotConfig::Kind("none".to_string()));
    for (index, slot) in bus.slots.iter().enumerate().take(BUS_SLOTS_PER_BUS) {
        configs[index] = slot.clone();
    }
    configs
}
