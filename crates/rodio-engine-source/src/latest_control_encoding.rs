use realtime_engine::synth::{
    BusIdleThreshold, CrushParams, DrumParamId, DspRuntimeConfig, DubThrowParams, FmParamId,
    FreezeParams, FxParamId, GlideUnisonParamId, MomentaryFxParams, OctaveSweepParams,
    PitchShiftParams, PluckParamId, PreparedMomentaryFxUpdate, ReverseParams, SampleBankParamId,
    StutterParams, SyncedLen, SynthParamId, TapeStopParams, TranceGateParams, VibratoParamId,
    VoiceStealingMode, WashParams, WorkerWarningThreshold, BUS_COUNT, BUS_SLOTS_PER_BUS,
    GLOBAL_FX_SLOT_COUNT, INSTRUMENT_SLOT_COUNT,
};

pub(super) const MASTER_CELL: usize = 0;
pub(super) const DSP_CELL: usize = 1;
pub(super) const VOICE_MODE_CELL: usize = 2;
const INSTRUMENT_VOLUME_CELLS: usize = INSTRUMENT_SLOT_COUNT;
pub(super) const INSTRUMENT_VOLUME_CELLS_START: usize = MASTER_CELL + 3;
pub(super) const INSTRUMENT_PAN_START: usize =
    INSTRUMENT_VOLUME_CELLS_START + INSTRUMENT_VOLUME_CELLS;
pub(super) const FX_BUS_VOLUME_START: usize = INSTRUMENT_PAN_START + INSTRUMENT_SLOT_COUNT;
pub(super) const FX_BUS_PAN_START: usize = FX_BUS_VOLUME_START + BUS_COUNT;
pub(super) const SYNTH_START: usize = FX_BUS_PAN_START + BUS_COUNT;
pub(super) const FM_START: usize = SYNTH_START + (INSTRUMENT_SLOT_COUNT * SynthParamId::ALL.len());
pub(super) const PLUCK_START: usize = FM_START + (INSTRUMENT_SLOT_COUNT * FmParamId::ALL.len());
pub(super) const DRUM_START: usize =
    PLUCK_START + (INSTRUMENT_SLOT_COUNT * PluckParamId::ALL.len());
pub(super) const SAMPLE_START: usize =
    DRUM_START + (INSTRUMENT_SLOT_COUNT * 8 * DrumParamId::ALL.len());
pub(super) const VIBRATO_START: usize =
    SAMPLE_START + (INSTRUMENT_SLOT_COUNT * SampleBankParamId::ALL.len());
pub(super) const GLIDE_UNISON_START: usize =
    VIBRATO_START + (INSTRUMENT_SLOT_COUNT * VibratoParamId::ALL.len());
const BUS_FX_START: usize =
    GLIDE_UNISON_START + (INSTRUMENT_SLOT_COUNT * GlideUnisonParamId::ALL.len());
pub(super) const GLOBAL_FX_START: usize =
    BUS_FX_START + (BUS_COUNT * BUS_SLOTS_PER_BUS * FxParamId::ALL.len());
pub(super) const NORMAL_CELL_COUNT: usize =
    GLOBAL_FX_START + (GLOBAL_FX_SLOT_COUNT * FxParamId::ALL.len());
pub(super) const MOMENTARY_SLOT_COUNT: usize = 2;
pub(super) const TOTAL_CELL_COUNT: usize = NORMAL_CELL_COUNT + MOMENTARY_SLOT_COUNT;
pub(super) const EMPTY_EPOCH: u64 = u64::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LatestKey {
    MasterVolume,
    DspConfig,
    VoiceStealingMode,
    InstrumentVolume(usize),
    InstrumentPan(usize),
    FxBusVolume(usize),
    FxBusPan(usize),
    SynthParam(usize, SynthParamId),
    FmParam(usize, FmParamId),
    PluckParam(usize, PluckParamId),
    DrumParam(usize, usize, DrumParamId),
    SampleBankParam(usize, SampleBankParamId),
    VibratoParam(usize, VibratoParamId),
    GlideUnisonParam(usize, GlideUnisonParamId),
    FxBusParam(usize, usize, FxParamId),
    GlobalFxParam(usize, FxParamId),
    MomentaryUpdate(usize),
}

#[derive(Clone, Copy)]
pub(super) struct LatestCandidate {
    pub(super) key: LatestKey,
    pub(super) revision: u64,
    pub(super) generation: u64,
    pub(super) value: u64,
    pub(super) momentary: Option<PreparedMomentaryFxUpdate>,
}

pub(super) fn key_for_cell(index: usize) -> LatestKey {
    if index == MASTER_CELL {
        return LatestKey::MasterVolume;
    }
    if index == DSP_CELL {
        return LatestKey::DspConfig;
    }
    if index == VOICE_MODE_CELL {
        return LatestKey::VoiceStealingMode;
    }
    if index < INSTRUMENT_PAN_START {
        return LatestKey::InstrumentVolume(index - INSTRUMENT_VOLUME_CELLS_START);
    }
    if index < FX_BUS_VOLUME_START {
        return LatestKey::InstrumentPan(index - INSTRUMENT_PAN_START);
    }
    if index < FX_BUS_PAN_START {
        return LatestKey::FxBusVolume(index - FX_BUS_VOLUME_START);
    }
    if index < SYNTH_START {
        return LatestKey::FxBusPan(index - FX_BUS_PAN_START);
    }
    if index < FM_START {
        let offset = index - SYNTH_START;
        return LatestKey::SynthParam(
            offset / SynthParamId::ALL.len(),
            SynthParamId::ALL[offset % SynthParamId::ALL.len()],
        );
    }
    if index < PLUCK_START {
        let offset = index - FM_START;
        return LatestKey::FmParam(
            offset / FmParamId::ALL.len(),
            FmParamId::ALL[offset % FmParamId::ALL.len()],
        );
    }
    if index < DRUM_START {
        let offset = index - PLUCK_START;
        return LatestKey::PluckParam(
            offset / PluckParamId::ALL.len(),
            PluckParamId::ALL[offset % PluckParamId::ALL.len()],
        );
    }
    if index < SAMPLE_START {
        let offset = index - DRUM_START;
        let per_slot = 8 * DrumParamId::ALL.len();
        return LatestKey::DrumParam(
            offset / per_slot,
            (offset % per_slot) / DrumParamId::ALL.len(),
            DrumParamId::ALL[offset % DrumParamId::ALL.len()],
        );
    }
    if index < VIBRATO_START {
        let offset = index - SAMPLE_START;
        return LatestKey::SampleBankParam(
            offset / SampleBankParamId::ALL.len(),
            SampleBankParamId::ALL[offset % SampleBankParamId::ALL.len()],
        );
    }
    if index < GLIDE_UNISON_START {
        let offset = index - VIBRATO_START;
        return LatestKey::VibratoParam(
            offset / VibratoParamId::ALL.len(),
            VibratoParamId::ALL[offset % VibratoParamId::ALL.len()],
        );
    }
    if index < BUS_FX_START {
        let offset = index - GLIDE_UNISON_START;
        return LatestKey::GlideUnisonParam(
            offset / GlideUnisonParamId::ALL.len(),
            GlideUnisonParamId::ALL[offset % GlideUnisonParamId::ALL.len()],
        );
    }
    if index < GLOBAL_FX_START {
        let offset = index - BUS_FX_START;
        let per_bus = BUS_SLOTS_PER_BUS * FxParamId::ALL.len();
        let bus_offset = offset % per_bus;
        return LatestKey::FxBusParam(
            offset / per_bus,
            bus_offset / FxParamId::ALL.len(),
            FxParamId::ALL[bus_offset % FxParamId::ALL.len()],
        );
    }
    let offset = index - GLOBAL_FX_START;
    LatestKey::GlobalFxParam(
        offset / FxParamId::ALL.len(),
        FxParamId::ALL[offset % FxParamId::ALL.len()],
    )
}

pub(super) fn cell_for_key(key: LatestKey) -> usize {
    match key {
        LatestKey::MasterVolume => MASTER_CELL,
        LatestKey::DspConfig => DSP_CELL,
        LatestKey::VoiceStealingMode => VOICE_MODE_CELL,
        LatestKey::InstrumentVolume(slot) => INSTRUMENT_VOLUME_CELLS_START + slot,
        LatestKey::InstrumentPan(slot) => INSTRUMENT_PAN_START + slot,
        LatestKey::FxBusVolume(bus) => FX_BUS_VOLUME_START + bus,
        LatestKey::FxBusPan(bus) => FX_BUS_PAN_START + bus,
        LatestKey::SynthParam(slot, param) => synth_cell(slot, param),
        LatestKey::FmParam(slot, param) => fm_cell(slot, param),
        LatestKey::PluckParam(slot, param) => pluck_cell(slot, param),
        LatestKey::DrumParam(slot, voice, param) => drum_cell(slot, voice, param),
        LatestKey::SampleBankParam(slot, param) => sample_cell(slot, param),
        LatestKey::VibratoParam(slot, param) => vibrato_cell(slot, param),
        LatestKey::GlideUnisonParam(slot, param) => glide_unison_cell(slot, param),
        LatestKey::FxBusParam(bus, slot, param) => bus_fx_cell(bus, slot, param),
        LatestKey::GlobalFxParam(slot, param) => global_fx_cell(slot, param),
        LatestKey::MomentaryUpdate(_) => unreachable!(),
    }
}

pub(super) fn synth_cell(slot: usize, param: SynthParamId) -> usize {
    SYNTH_START + slot.min(INSTRUMENT_SLOT_COUNT - 1) * SynthParamId::ALL.len() + param as usize
}

pub(super) fn fm_cell(slot: usize, param: FmParamId) -> usize {
    FM_START + slot.min(INSTRUMENT_SLOT_COUNT - 1) * FmParamId::ALL.len() + param as usize
}

pub(super) fn pluck_cell(slot: usize, param: PluckParamId) -> usize {
    PLUCK_START + slot.min(INSTRUMENT_SLOT_COUNT - 1) * PluckParamId::ALL.len() + param as usize
}

pub(super) fn drum_cell(slot: usize, voice: usize, param: DrumParamId) -> usize {
    DRUM_START
        + slot.min(INSTRUMENT_SLOT_COUNT - 1) * 8 * DrumParamId::ALL.len()
        + voice.min(7) * DrumParamId::ALL.len()
        + param as usize
}

pub(super) fn sample_cell(slot: usize, param: SampleBankParamId) -> usize {
    SAMPLE_START
        + slot.min(INSTRUMENT_SLOT_COUNT - 1) * SampleBankParamId::ALL.len()
        + param as usize
}

pub(super) fn vibrato_cell(slot: usize, param: VibratoParamId) -> usize {
    VIBRATO_START + slot.min(INSTRUMENT_SLOT_COUNT - 1) * VibratoParamId::ALL.len() + param as usize
}

pub(super) fn glide_unison_cell(slot: usize, param: GlideUnisonParamId) -> usize {
    GLIDE_UNISON_START
        + slot.min(INSTRUMENT_SLOT_COUNT - 1) * GlideUnisonParamId::ALL.len()
        + param as usize
}

pub(super) fn bus_fx_cell(bus: usize, slot: usize, param: FxParamId) -> usize {
    BUS_FX_START
        + bus.min(BUS_COUNT - 1) * BUS_SLOTS_PER_BUS * FxParamId::ALL.len()
        + slot.min(BUS_SLOTS_PER_BUS - 1) * FxParamId::ALL.len()
        + param as usize
}

pub(super) fn global_fx_cell(slot: usize, param: FxParamId) -> usize {
    GLOBAL_FX_START + slot.min(GLOBAL_FX_SLOT_COUNT - 1) * FxParamId::ALL.len() + param as usize
}

pub(super) fn encode_dsp_config(config: DspRuntimeConfig) -> u64 {
    let warning = match config.worker_warning_threshold {
        WorkerWarningThreshold::Percent70 => 0,
        WorkerWarningThreshold::Percent75 => 1,
        WorkerWarningThreshold::Percent80 => 2,
        WorkerWarningThreshold::Percent85 => 3,
        WorkerWarningThreshold::Percent90 => 4,
        WorkerWarningThreshold::Percent95 => 5,
    };
    let idle = match config.bus_idle_threshold {
        BusIdleThreshold::Exact => 0,
        BusIdleThreshold::Db140 => 1,
        BusIdleThreshold::Db120 => 2,
        BusIdleThreshold::Db100 => 3,
        BusIdleThreshold::Db80 => 4,
    };
    warning | (idle << 8)
}

pub(super) fn decode_dsp_config(value: u64) -> DspRuntimeConfig {
    let warning = match value as u8 {
        0 => WorkerWarningThreshold::Percent70,
        1 => WorkerWarningThreshold::Percent75,
        2 => WorkerWarningThreshold::Percent80,
        4 => WorkerWarningThreshold::Percent90,
        5 => WorkerWarningThreshold::Percent95,
        _ => WorkerWarningThreshold::Percent85,
    };
    let idle = match (value >> 8) as u8 {
        0 => BusIdleThreshold::Exact,
        1 => BusIdleThreshold::Db140,
        3 => BusIdleThreshold::Db100,
        4 => BusIdleThreshold::Db80,
        _ => BusIdleThreshold::Db120,
    };
    DspRuntimeConfig {
        worker_warning_threshold: warning,
        bus_idle_threshold: idle,
    }
}

pub(super) fn encode_voice_mode(mode: VoiceStealingMode) -> u64 {
    match mode {
        VoiceStealingMode::None => 0,
        VoiceStealingMode::Fixed12 => 1,
        VoiceStealingMode::Fixed16 => 2,
        VoiceStealingMode::AutoSoft => 3,
        VoiceStealingMode::AutoBalanced => 4,
        VoiceStealingMode::AutoHard => 5,
    }
}

pub(super) fn decode_voice_mode(value: u64) -> VoiceStealingMode {
    match value {
        0 => VoiceStealingMode::None,
        1 => VoiceStealingMode::Fixed12,
        2 => VoiceStealingMode::Fixed16,
        3 => VoiceStealingMode::AutoSoft,
        5 => VoiceStealingMode::AutoHard,
        _ => VoiceStealingMode::AutoBalanced,
    }
}

/// The words a Play FX update cell holds.
pub(super) const MOMENTARY_WORDS: usize = 5;

pub(super) fn encode_momentary(update: PreparedMomentaryFxUpdate) -> (u8, [u32; MOMENTARY_WORDS]) {
    match update.params {
        MomentaryFxParams::Stutter(p) => {
            let (segment, synced) = encode_synced_len(p.segment);
            (0, [p.depth.to_bits(), segment, synced, 0, 0])
        }
        MomentaryFxParams::Freeze(p) => (1, [p.mix.to_bits(), p.release_len, 0, 0, 0]),
        MomentaryFxParams::FilterSweep(p) => (2, encode_sweep(p)),
        MomentaryFxParams::PitchShift(p) => (
            3,
            [
                p.target_octaves.to_bits(),
                p.mix.to_bits(),
                p.slide_in_len,
                p.slide_out_len,
                0,
            ],
        ),
        MomentaryFxParams::TapeStop(p) => (4, encode_two_lengths(p.stop, p.start, [0, 0])),
        MomentaryFxParams::Reverse(p) => {
            let (length, synced) = encode_synced_len(p.length);
            (5, [length, p.mix.to_bits(), synced, 0, 0])
        }
        MomentaryFxParams::TranceGate(p) => {
            let (period, synced) = encode_synced_len(p.period);
            (
                6,
                [period, p.depth.to_bits(), p.smooth.to_bits(), synced, 0],
            )
        }
        MomentaryFxParams::DubThrow(p) => {
            let (delay, synced) = encode_synced_len(p.delay);
            (7, [delay, p.feedback.to_bits(), p.mix.to_bits(), synced, 0])
        }
        MomentaryFxParams::Wash(p) => (
            8,
            [
                p.feedback().to_bits(),
                p.mix().to_bits(),
                p.release_len(),
                0,
                0,
            ],
        ),
        MomentaryFxParams::HpRiser(p) => (9, encode_sweep(p)),
        MomentaryFxParams::Crush(p) => (10, [p.bits, p.rate_div, p.mix.to_bits(), 0, 0]),
    }
}

/// Two lengths in words 2 and 3 after the type's `head` words, the last word flagging which of
/// them are pulses (bit 0 the first, bit 1 the second).
fn encode_two_lengths(
    first: SyncedLen,
    second: SyncedLen,
    head: [u32; 2],
) -> [u32; MOMENTARY_WORDS] {
    let (first, first_synced) = encode_synced_len(first);
    let (second, second_synced) = encode_synced_len(second);
    [
        head[0],
        head[1],
        first,
        second,
        first_synced | second_synced << 1,
    ]
}

fn decode_two_lengths(values: [u32; MOMENTARY_WORDS]) -> (SyncedLen, SyncedLen) {
    (
        decode_synced_len(values[2], values[4] & 1),
        decode_synced_len(values[3], values[4] >> 1 & 1),
    )
}

/// A sweep's target and Q, then its Sweep In and Out.
fn encode_sweep(p: OctaveSweepParams) -> [u32; MOMENTARY_WORDS] {
    let head = [p.target_octaves.to_bits(), p.q.to_bits()];
    encode_two_lengths(p.sweep_in, p.sweep_out, head)
}

fn decode_sweep(values: [u32; MOMENTARY_WORDS]) -> OctaveSweepParams {
    let (sweep_in, sweep_out) = decode_two_lengths(values);
    OctaveSweepParams {
        target_octaves: f32::from_bits(values[0]),
        q: f32::from_bits(values[1]),
        sweep_in,
        sweep_out,
    }
}

pub(super) fn decode_momentary(
    epoch: u64,
    kind: u8,
    values: [u32; MOMENTARY_WORDS],
) -> Option<PreparedMomentaryFxUpdate> {
    let float = |index: usize| f32::from_bits(values[index]);
    let params = match kind {
        0 => MomentaryFxParams::Stutter(StutterParams {
            depth: float(0),
            segment: decode_synced_len(values[1], values[2]),
        }),
        1 => MomentaryFxParams::Freeze(FreezeParams {
            mix: float(0),
            release_len: values[1],
        }),
        2 => MomentaryFxParams::FilterSweep(decode_sweep(values)),
        3 => MomentaryFxParams::PitchShift(PitchShiftParams {
            target_octaves: float(0),
            mix: float(1),
            slide_in_len: values[2].max(1),
            slide_out_len: values[3].max(1),
        }),
        4 => {
            let (stop, start) = decode_two_lengths(values);
            MomentaryFxParams::TapeStop(TapeStopParams { stop, start })
        }
        5 => MomentaryFxParams::Reverse(ReverseParams {
            length: decode_synced_len(values[0], values[2]),
            mix: float(1),
        }),
        6 => MomentaryFxParams::TranceGate(TranceGateParams {
            period: decode_synced_len(values[0], values[3]),
            depth: float(1),
            smooth: float(2),
        }),
        7 => MomentaryFxParams::DubThrow(DubThrowParams {
            delay: decode_synced_len(values[0], values[3]),
            feedback: float(1),
            mix: float(2),
        }),
        8 => MomentaryFxParams::Wash(WashParams::new(float(0), float(1), values[2].max(1))),
        9 => MomentaryFxParams::HpRiser(decode_sweep(values)),
        10 => MomentaryFxParams::Crush(CrushParams {
            bits: values[0],
            rate_div: values[1],
            mix: float(2),
        }),
        _ => return None,
    };
    Some(PreparedMomentaryFxUpdate { epoch, params })
}

/// A Play FX length's value bits, and 1 for pulses or 0 for frames.
fn encode_synced_len(len: SyncedLen) -> (u32, u32) {
    match len {
        SyncedLen::Frames(frames) => (frames.to_bits(), 0),
        SyncedLen::Pulses(pulses) => (pulses.to_bits(), 1),
    }
}

fn decode_synced_len(value: u32, synced: u32) -> SyncedLen {
    let value = f32::from_bits(value);
    if synced == 1 {
        SyncedLen::Pulses(value)
    } else {
        SyncedLen::Frames(value)
    }
}

#[cfg(test)]
mod tests;
