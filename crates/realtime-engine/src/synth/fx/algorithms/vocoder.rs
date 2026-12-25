use super::*;

/// Kept a multiple of four, so every loop over the bands fills whole vector registers.
const BANDS: usize = 16;
/// The centers of the lowest and highest band; the rest sit between them at equal pitch steps.
const LOWEST_HZ: f32 = 90.0;
const HIGHEST_HZ: f32 = 9_000.0;
/// How many two-pole filters each band runs in a row: with two, the band after next hears
/// 19 dB less instead of 13, which keeps the vowels apart.
const STAGES: usize = 2;
/// Each stage's Q; the two in a row meet the neighboring bands about 3 dB down.
const STAGE_Q: f32 = 2.09;
/// The gain a band has at 1 kHz; it rises by 3 dB an octave, since voices and drums fade
/// towards the top. A drum loop or a voice near full scale leaves the carrier about as loud as it
/// came in.
const MAKEUP: f32 = 26.0;
/// From this band up, about 2.6 kHz, the carrier takes in Noise, in full from three bands higher.
const NOISE_FROM_BAND: usize = 11;
/// How fast the noise follows the carrier's own level, so a silent carrier stays silent.
const NOISE_LEVEL_MS: f32 = 10.0;
/// Fifteen steps over the log2(100) octaves from the lowest band to the highest.
const BANDS_PER_SEMITONE: f32 = (BANDS - 1) as f32 / (6.643_856 * 12.0);
/// Room beside the envelopes for Shift to read past either end, where there is nothing.
const SHIFT_ROOM: usize = 4;
/// Noise at -240 dB on both inputs, and the floor of the envelopes, so filters and envelopes
/// settle there after the sound instead of fading into denormals. It has to be noise: a band-pass
/// lets nothing steady through.
const DENORMAL_GUARD: f32 = 1.0e-12;

/// Below -160 dB a band of the source counts as faded out.
const FADED_OUT: f32 = 1.0e-8;

type Bands = [f32; BANDS];

pub(in crate::synth) struct VocoderParams {
    pub(in crate::synth) mix: f32,
    pub(in crate::synth) shift_semis: f32,
    pub(in crate::synth) noise: f32,
    pub(in crate::synth) attack_ms: f32,
    pub(in crate::synth) release_ms: f32,
}

/// What each band is made of, worked out once when the slot is prepared.
#[derive(Clone, Debug)]
struct BandDesign {
    b0: Bands,
    a1: Bands,
    a2: Bands,
    /// The band's gain, every other one flipped so neighbors add up where they overlap.
    gain: Bands,
    noise: Bands,
}

impl BandDesign {
    fn new(sample_rate: u32) -> Self {
        let mut design = Self {
            b0: [0.0; BANDS],
            a1: [0.0; BANDS],
            a2: [0.0; BANDS],
            gain: [0.0; BANDS],
            noise: [0.0; BANDS],
        };
        for band in 0..BANDS {
            let hz = LOWEST_HZ * (HIGHEST_HZ / LOWEST_HZ).powf(band as f32 / (BANDS - 1) as f32);
            let w0 = 2.0 * PI * hz / sample_rate as f32;
            let alpha = w0.sin() / (2.0 * STAGE_Q);
            design.b0[band] = alpha / (1.0 + alpha);
            design.a1[band] = -2.0 * w0.cos() / (1.0 + alpha);
            design.a2[band] = (1.0 - alpha) / (1.0 + alpha);
            let flip = if band % 2 == 0 { 1.0 } else { -1.0 };
            design.gain[band] = flip * MAKEUP * (hz / 1_000.0).sqrt();
            design.noise[band] = ((band + 1).saturating_sub(NOISE_FROM_BAND) as f32 / 4.0).min(1.0);
        }
        design
    }
}

/// One two-pole band-pass per band, transposed direct form II, a row of bands at a time.
#[derive(Clone, Copy, Debug)]
struct BandStage {
    s1: Bands,
    s2: Bands,
}

impl BandStage {
    const SILENT: Self = Self {
        s1: [0.0; BANDS],
        s2: [0.0; BANDS],
    };

    #[inline(always)]
    fn step(&mut self, design: &BandDesign, x: &mut Bands) {
        for (band, x) in x.iter_mut().enumerate() {
            let fed = design.b0[band] * *x;
            let y = fed + self.s1[band];
            self.s1[band] = self.s2[band] - design.a1[band] * y;
            self.s2[band] = -fed - design.a2[band] * y;
            *x = y;
        }
    }
}

/// A channel vocoder: how loud each band of the source is sets how loud the same band of the bus
/// plays.
#[derive(Clone, Debug)]
pub(in crate::synth) struct VocoderState {
    design: BandDesign,
    source: [BandStage; STAGES],
    carrier: [BandStage; STAGES],
    /// Each band's loudness in the source, with silence on either side for Shift.
    env: [f32; BANDS + 2 * SHIFT_ROOM],
    noise_level: f32,
    noise_coef: f32,
    rng: u32,
}

impl VocoderState {
    pub(in crate::synth) fn new(sample_rate: u32) -> Self {
        Self {
            design: BandDesign::new(sample_rate),
            source: [BandStage::SILENT; STAGES],
            carrier: [BandStage::SILENT; STAGES],
            env: [0.0; BANDS + 2 * SHIFT_ROOM],
            noise_level: 0.0,
            noise_coef: 1.0 / (NOISE_LEVEL_MS / 1000.0 * sample_rate as f32).max(1.0),
            rng: 0x1234_abcd,
        }
    }

    pub(in crate::synth) fn silence(&mut self) {
        self.source = [BandStage::SILENT; STAGES];
        self.carrier = [BandStage::SILENT; STAGES];
        self.env = [0.0; BANDS + 2 * SHIFT_ROOM];
        self.noise_level = 0.0;
    }

    #[cfg(test)]
    pub(in crate::synth) fn heard(&self) -> &[f32] {
        &self.env
    }

    #[inline(always)]
    fn white(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 * (2.0 / 16_777_216.0) - 1.0
    }

    /// Moves the envelopes one frame along on what the source does, whether the bus sounds or
    /// not, and returns the frame's noise.
    #[inline(always)]
    pub(in crate::synth) fn follow(
        &mut self,
        source: f32,
        attack_ms: f32,
        release_ms: f32,
        sample_rate: u32,
    ) -> f32 {
        let coef = |ms: f32| 1.0 / (ms / 1000.0 * sample_rate as f32).max(1.0);
        let white = self.white();
        let source = if source.is_finite() {
            source.clamp(-4.0, 4.0)
        } else {
            0.0
        };
        self.listen(
            source + white * DENORMAL_GUARD,
            coef(attack_ms),
            coef(release_ms),
        );
        white
    }

    /// Follows `source` while the bus is silent, and rests once the source and what its bands
    /// held have faded out. Returns whether it listened.
    pub(in crate::synth) fn follow_idle(
        &mut self,
        source: &[f32],
        attack_ms: f32,
        release_ms: f32,
        sample_rate: u32,
    ) -> bool {
        let faded_out = |level: &f32| level.abs() < FADED_OUT;
        if self.env.iter().all(faded_out) && source.iter().all(faded_out) {
            self.silence();
            return false;
        }
        for sample in source {
            self.follow(*sample, attack_ms, release_ms, sample_rate);
        }
        true
    }

    #[inline(always)]
    fn listen(&mut self, source: f32, attack: f32, release: f32) {
        let mut bands = [source; BANDS];
        for stage in &mut self.source {
            stage.step(&self.design, &mut bands);
        }
        for (env, band) in self.env[SHIFT_ROOM..SHIFT_ROOM + BANDS]
            .iter_mut()
            .zip(&bands)
        {
            // Without a branch: around silence its outcome would be a coin toss per band.
            let away = band.abs() + DENORMAL_GUARD - *env;
            *env += away.max(0.0) * attack + away.min(0.0) * release;
        }
    }

    #[inline(always)]
    fn speak(&mut self, carrier: f32, white: f32, params: &VocoderParams) -> f32 {
        self.noise_level += (carrier.abs() - self.noise_level) * self.noise_coef + DENORMAL_GUARD;
        let noise = white * self.noise_level * params.noise;
        let mut bands = [0.0; BANDS];
        for (band, share) in bands.iter_mut().zip(&self.design.noise) {
            *band = carrier + white * DENORMAL_GUARD + noise * share;
        }
        for stage in &mut self.carrier {
            stage.step(&self.design, &mut bands);
        }
        // Shift moves the envelopes, not the filters, so it needs no new coefficients.
        let from = SHIFT_ROOM as f32 - params.shift_semis * BANDS_PER_SEMITONE;
        let first = (from as usize).min(2 * SHIFT_ROOM - 1);
        let between = from - first as f32;
        let (low, high) = (
            &self.env[first..first + BANDS],
            &self.env[first + 1..first + 1 + BANDS],
        );
        let mut sums = [0.0_f32; 4];
        for row in 0..BANDS / 4 {
            for (lane, sum) in sums.iter_mut().enumerate() {
                let band = row * 4 + lane;
                let env = low[band] + (high[band] - low[band]) * between;
                *sum += bands[band] * env * self.design.gain[band];
            }
        }
        sums.iter().sum()
    }
}

pub(in crate::synth) fn process_vocoder(
    state: &mut VocoderState,
    input: f32,
    params: &VocoderParams,
    source: f32,
    sample_rate: u32,
) -> f32 {
    let white = state.follow(source, params.attack_ms, params.release_ms, sample_rate);
    let wet = state.speak(input, white, params);
    crossfade(input, wet.clamp(-1.5, 1.5), params.mix)
}

#[cfg(test)]
mod tests;
