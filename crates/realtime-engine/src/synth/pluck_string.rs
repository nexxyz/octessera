pub(super) const RING_LEN: usize = 8192;
pub(super) type PluckRing = [f32; RING_LEN];
/// One ring per synth lane; the rings travel with the lanes' voices.
pub(super) type PluckRings = [Option<Box<PluckRing>>; super::types::SYNTH_VOICE_LANE_CAPACITY];

pub(super) fn new_pluck_rings() -> PluckRings {
    std::array::from_fn(|_| Some(Box::new([0.0; RING_LEN])))
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PluckStringSettings {
    pub(super) decay_ms: f32,
    pub(super) brightness_pct: f32,
    pub(super) pick_position_pct: f32,
    pub(super) pick_depth_pct: f32,
    pub(super) dispersion_pct: f32,
    pub(super) body_amount_pct: f32,
    pub(super) body_frequency_hz: f32,
}

impl From<super::pluck_config::PluckConfig> for PluckStringSettings {
    fn from(config: super::pluck_config::PluckConfig) -> Self {
        Self {
            decay_ms: config.decay_ms,
            brightness_pct: config.brightness_pct,
            pick_position_pct: config.pick_position_pct,
            pick_depth_pct: config.pick_depth_pct as f32,
            dispersion_pct: config.dispersion_pct as f32,
            body_amount_pct: config.body_amount_pct as f32,
            body_frequency_hz: config.body_frequency_hz as f32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PluckState {
    pub(super) write: usize,
    pub(super) emitted: u32,
    pub(super) delay: usize,
    /// The frames of noise the pluck excites the string with: its longest delay before its first
    /// frame, so a bend that lengthens the delay later does not pluck it again.
    pub(super) excitation_len: usize,
    pub(super) fraction: f32,
    pub(super) pick_offset: usize,
    pub(super) loss: f32,
    pub(super) brightness: f32,
    pub(super) previous: f32,
    pub(super) seed: u32,
    pub(super) pick_depth: f32,
    pub(super) dispersion_coefficient: f32,
    /// The Stiffness this string was plucked with; a later edit only shapes the next pluck.
    dispersion_pct: f32,
    allpass_state: f32,
    pub(super) body_amount: f32,
    pub(super) body_frequency_hz: f32,
    pub(super) body: super::runtime_state::BiquadState,
}

impl PluckState {
    pub(super) fn off() -> Self {
        Self {
            write: 0,
            emitted: 0,
            delay: 3,
            excitation_len: 3,
            fraction: 0.0,
            pick_offset: 1,
            loss: 0.0,
            brightness: 0.0,
            previous: 0.0,
            seed: 1,
            pick_depth: 0.65,
            dispersion_coefficient: 0.0,
            dispersion_pct: 0.0,
            allpass_state: 0.0,
            body_amount: 0.0,
            body_frequency_hz: 500.0,
            body: super::runtime_state::BiquadState::new(),
        }
    }

    pub(super) fn note_on(
        freq_hz: f32,
        sample_rate: u32,
        note: u8,
        velocity: u8,
        settings: PluckStringSettings,
    ) -> Self {
        let mut state = Self {
            seed: (note as u32).wrapping_mul(0x9e37_79b9)
                ^ (velocity as u32).wrapping_mul(0x85eb_ca6b)
                ^ 0x6d2b_79f5,
            ..Self::off()
        };
        state.update_coefficients(freq_hz, settings.decay_ms, settings.brightness_pct);
        let pick_delay = state.tune(freq_hz, sample_rate, settings.dispersion_pct);
        state.pick_offset = ((pick_delay * settings.pick_position_pct.clamp(5.0, 50.0) / 100.0)
            .round() as usize)
            .clamp(1, state.delay.saturating_sub(1));
        state.excitation_len = state.delay;
        state.pick_depth = if settings.pick_depth_pct == 65.0 {
            0.65
        } else {
            settings.pick_depth_pct.clamp(0.0, 100.0) / 100.0
        };
        state.body_amount = settings.body_amount_pct.clamp(0.0, 100.0) / 100.0;
        state.body_frequency_hz = settings.body_frequency_hz.clamp(100.0, 2000.0);
        if state.body_amount > 0.0 {
            state.body.prepare(
                super::types::FilterType::Bandpass,
                state.body_frequency_hz,
                2.0,
                sample_rate,
            );
        }
        state
    }

    /// Picks the dispersion for `dispersion_pct` and sets the delay so the loop, with its current
    /// loss and brightness, closes at `freq_hz`; returns the tuned delay in samples.
    fn tune(&mut self, freq_hz: f32, sample_rate: u32, dispersion_pct: f32) -> f32 {
        self.dispersion_pct = dispersion_pct;
        self.dispersion_coefficient = self.coefficient(freq_hz, sample_rate);
        self.retune(freq_hz, sample_rate)
    }

    fn coefficient(&self, freq_hz: f32, sample_rate: u32) -> f32 {
        super::pluck_dispersion::coefficient(
            freq_hz as f64,
            sample_rate as f64,
            self.loss as f64,
            self.brightness as f64,
            self.dispersion_pct as f64,
        )
        .unwrap_or(0.0)
    }

    fn delay_for(
        &self,
        freq_hz: f32,
        sample_rate: u32,
        coefficient: f32,
    ) -> Option<super::pluck_dispersion::DispersionTuning> {
        super::pluck_dispersion::delay(
            freq_hz as f64,
            sample_rate as f64,
            self.loss as f64,
            self.brightness as f64,
            coefficient,
        )
    }

    /// Sets the delay for the voice's own dispersion, after its loss or brightness moved. When the
    /// held coefficient no longer lets the loop close, it is picked again for the string's own
    /// Stiffness before the plain string is the last resort. Before the first frame (a Glide
    /// starting from a lower note) the pluck excites at least the string it starts on.
    pub(super) fn retune(&mut self, freq_hz: f32, sample_rate: u32) -> f32 {
        let delay = self.retune_delay(freq_hz, sample_rate);
        if self.emitted == 0 {
            self.excitation_len = self.excitation_len.max(self.delay);
        }
        delay
    }

    fn retune_delay(&mut self, freq_hz: f32, sample_rate: u32) -> f32 {
        let held = self.dispersion_coefficient;
        let tuned = self
            .delay_for(freq_hz, sample_rate, held)
            .map(|tuning| (held, tuning))
            .or_else(|| {
                let coefficient = self.coefficient(freq_hz, sample_rate);
                self.delay_for(freq_hz, sample_rate, coefficient)
                    .map(|tuning| (coefficient, tuning))
            });
        if let Some((coefficient, tuning)) = tuned {
            self.dispersion_coefficient = coefficient;
            self.delay = tuning.delay;
            self.fraction = tuning.fraction;
            self.delay as f32 + self.fraction
        } else {
            let delay = (sample_rate as f32 / freq_hz - 0.5).clamp(3.0, (RING_LEN - 2) as f32);
            self.delay = delay.floor() as usize;
            self.fraction = delay - self.delay as f32;
            self.dispersion_coefficient = 0.0;
            delay
        }
    }

    /// Sets the per-pass loss so the string's lowest partials fall 60 dB over `decay_ms`: the
    /// loss makes up for what the brightness lowpass takes at DC, and no more, so nothing in the
    /// loop rings longer than Decay. Higher partials, and the fundamental of a high or dark note,
    /// fade sooner.
    pub(super) fn update_coefficients(&mut self, freq_hz: f32, decay_ms: f32, brightness_pct: f32) {
        self.brightness = (0.2 + brightness_pct.clamp(0.0, 100.0) * 0.0078).clamp(0.2, 0.98);
        let pass_gain = (-6.907_755 / (decay_ms.clamp(100.0, 5_000.0) * 0.001 * freq_hz)).exp();
        self.loss = (pass_gain / (self.brightness + pass_gain * (1.0 - self.brightness)))
            .clamp(0.0, 0.999_95);
    }

    pub(super) fn next(&mut self, ring: &mut PluckRing) -> f32 {
        let output = if (self.emitted as usize) <= self.excitation_len {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            let noise = (self.seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
            let previous_pick = if (self.emitted as usize) >= self.pick_offset {
                ring[(self.write + RING_LEN - self.pick_offset) % RING_LEN]
            } else {
                0.0
            };
            (noise - previous_pick * self.pick_depth) * 0.5
        } else {
            let newer = ring[(self.write + RING_LEN - self.delay) % RING_LEN];
            let older = ring[(self.write + RING_LEN - self.delay - 1) % RING_LEN];
            let delayed = newer * (1.0 - self.fraction) + older * self.fraction;
            let delayed = if self.dispersion_coefficient == 0.0 {
                delayed
            } else {
                let filtered = self.dispersion_coefficient * delayed + self.allpass_state;
                self.allpass_state = delayed - self.dispersion_coefficient * filtered;
                filtered
            };
            (delayed * self.brightness + self.previous * (1.0 - self.brightness)) * self.loss
        };
        ring[self.write] = output;
        self.write = (self.write + 1) % RING_LEN;
        self.emitted = self.emitted.saturating_add(1);
        self.previous = output;
        output
    }
}
