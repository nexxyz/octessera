mod envelope;
mod filter;

use super::drum_state::DrumState;
use super::pluck_string::PluckState;
pub(super) use super::steal_declick::StealDeclick;
use super::voice_pool::PooledVoice;
#[cfg(test)]
pub(super) use envelope::EnvStage;
pub(super) use envelope::{ms_to_samples, EnvState};
pub(super) use filter::BiquadState;
#[cfg(test)]
pub(super) use filter::{prepare_count_for_test, reset_prepare_count_for_test};

#[derive(Clone, Copy, Debug)]
pub(super) struct Voice {
    pub(super) active: bool,
    pub(super) instrument_slot: u8,
    pub(super) midi_note: u8,
    pub(super) velocity: u8,
    pub(super) velocity_norm: f32,
    pub(super) note_off_sample: u64,
    pub(super) started_sample: u64,
    /// The slot gain and headroom the voice plays through, so a steal hears how loud it is.
    pub(super) output_gain: f32,
    pub(super) freq_hz: f32,
    /// The slot's pitch bend plus the voice's vibrato, in semitones, that the cached increments
    /// and filter key follow.
    pub(super) bend_st: f32,
    pub(super) vibrato: super::vibrato::VibratoVoice,
    pub(super) glide: super::note_glide::GlideVoice,
    /// The Unison note this voice is a copy of; 0 for a note sounding once.
    pub(super) unison_group: u32,
    /// How many copies the voice's note sounds, so Max Voices always fits a whole note.
    pub(super) unison_copies: u8,
    /// The level of one Unison copy, `1/sqrt(Voices)`, so the copies together play as loud as one
    /// note; 1 for a note sounding once.
    pub(super) unison_gain: f32,
    pub(super) osc1_inc: f32,
    pub(super) osc2_inc: f32,
    pub(super) render_revision: u32,
    pub(super) phase1: f32,
    pub(super) phase2: f32,
    pub(super) fm: bool,
    pub(super) pluck_voice: bool,
    pub(super) drum_voice: bool,
    /// The kit voice a drum voice plays and the pad that struck it, so a pad's release ends that hit only.
    pub(super) drum_kit_voice: u8,
    pub(super) drum_pad: u8,
    pub(super) drum: DrumState,
    pub(super) pluck: PluckState,
    pub(super) source_generation: u32,
    pub(super) fm_index_limit: f32,
    pub(super) fm_modulator_raw_inc: f32,
    pub(super) fm_index_fundamental: f32,
    pub(super) fm_index_second: f32,
    pub(super) fm_direct_mix: f32,
    pub(super) fm_normalization: f32,
    pub(super) fm_neutral: bool,
    pub(super) filter_key_scale: f32,
    /// Samples left before an enveloped filter recomputes its cutoff and coefficients.
    pub(super) filter_control_countdown: u8,
    /// The CC74 position the filter last used; NaN until a CC first reaches the voice.
    pub(super) filter_cc: f32,
    /// The CC71 position the filter last used; NaN until a CC first reaches the voice.
    pub(super) filter_resonance_cc: f32,
    pub(super) index_env: EnvState,
    pub(super) amp_env: EnvState,
    pub(super) filt_env: EnvState,
    pub(super) filt: BiquadState,
    /// The lane's latest rendered sample, which a voice stealing this lane ramps down from.
    pub(super) last_output: f32,
    pub(super) declick: StealDeclick,
}

impl Voice {
    pub(super) fn off() -> Self {
        Self {
            active: false,
            instrument_slot: 0,
            midi_note: 0,
            velocity: 0,
            velocity_norm: 0.0,
            note_off_sample: 0,
            started_sample: 0,
            output_gain: 1.0,
            freq_hz: 440.0,
            bend_st: 0.0,
            vibrato: Default::default(),
            glide: Default::default(),
            unison_group: 0,
            unison_copies: 1,
            unison_gain: 1.0,
            osc1_inc: 0.0,
            osc2_inc: 0.0,
            render_revision: 0,
            phase1: 0.0,
            phase2: 0.0,
            fm: false,
            pluck_voice: false,
            drum_voice: false,
            drum_kit_voice: 0,
            drum_pad: 0,
            drum: DrumState::off(),
            pluck: PluckState::off(),
            source_generation: 0,
            fm_index_limit: 0.0,
            fm_modulator_raw_inc: 0.0,
            fm_index_fundamental: 0.0,
            fm_index_second: 0.0,
            fm_direct_mix: 0.0,
            fm_normalization: 1.0,
            fm_neutral: true,
            filter_key_scale: 1.0,
            filter_control_countdown: 0,
            filter_cc: f32::NAN,
            filter_resonance_cc: f32::NAN,
            index_env: EnvState::note_on(super::types::FmConfig::default().index_env, 44_100),
            amp_env: EnvState::off(),
            filt_env: EnvState::off(),
            filt: BiquadState::new(),
            last_output: 0.0,
            declick: StealDeclick::default(),
        }
    }
}

impl PooledVoice for Voice {
    fn off() -> Self {
        Voice::off()
    }

    fn is_active(&self) -> bool {
        self.active
    }

    fn deactivate(&mut self) {
        self.active = false;
    }

    fn instrument_slot(&self) -> usize {
        self.instrument_slot as usize
    }

    fn declick(&self) -> &StealDeclick {
        &self.declick
    }

    fn declick_mut(&mut self) -> &mut StealDeclick {
        &mut self.declick
    }

    fn last_output(&self) -> f32 {
        self.last_output
    }

    /// Active, but its output or filter history went non-finite, so it would never recover.
    fn is_poisoned(&self) -> bool {
        self.active && !(self.last_output.is_finite() && self.filt.is_finite())
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct InstrumentMod {
    pub(super) cutoff_cc: Option<f32>,
    pub(super) resonance_cc: Option<f32>,
    /// The slot's pitch bend in semitones this block, gliding to `bend_target_st`.
    pub(super) bend_st: f32,
    pub(super) bend_target_st: f32,
    /// The most significant bits of a bend whose least significant bits are still to come.
    pub(super) bend_msb: u8,
    /// The slot's Vibrato, which each voice runs with its own LFO.
    pub(super) vibrato: super::vibrato::VibratoConfig,
}

impl InstrumentMod {
    pub(super) fn new() -> Self {
        Self {
            cutoff_cc: None,
            resonance_cc: None,
            bend_st: 0.0,
            bend_target_st: 0.0,
            bend_msb: 64,
            vibrato: super::vibrato::VibratoConfig::default(),
        }
    }

    /// The same slot with its CC74 and CC71 latches forgotten; the bend stays.
    pub(super) fn without_cc(self) -> Self {
        Self {
            cutoff_cc: None,
            resonance_cc: None,
            ..self
        }
    }
}

pub(super) fn midi_note_to_hz(note: u8) -> f32 {
    440.0 * 2.0_f32.powf((note as f32 - 69.0) / 12.0)
}
