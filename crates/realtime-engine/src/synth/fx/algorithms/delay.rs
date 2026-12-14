use super::*;

#[derive(Clone, Copy)]
pub(in crate::synth) struct ModDelayParams {
    pub(in crate::synth) rate_hz: f32,
    pub(in crate::synth) depth_ms: f32,
    pub(in crate::synth) base_ms: f32,
    pub(in crate::synth) feedback: f32,
    pub(in crate::synth) mix: f32,
}

/// The longest Delay Time: a whole note at the slowest tempo. Every bus delay line holds this
/// much, so a Time change reads across the tail instead of rebuilding the line.
pub(in crate::synth) const DELAY_MAX_MS: f32 = 6000.0;
/// A new Delay Time is reached on a one-pole glide with this time constant, like tape.
const DELAY_TIME_GLIDE_MS: f32 = 50.0;
/// The oldest echoes a load keeps fade in over this long, so the line does not step out of the
/// silence beyond them.
const LANDED_EDGE_FADE_MS: u32 = 3;

#[derive(Clone, Copy, Debug)]
pub(in crate::synth) struct DelayCache {
    time_ms: f32,
    sample_rate: u32,
    delay_samples: f32,
    /// In f64 so the glide's last steps still move it on a six-second line.
    current_samples: f64,
    glide: f64,
    pub(in crate::synth) min_len: usize,
    /// Frames written since the line last went quiet or a load landed; the line reads silence
    /// further back, so a longer Time never replays audio from before.
    written: usize,
}

impl DelayCache {
    pub(in crate::synth) fn new(time_ms: f32, sample_rate: u32) -> Self {
        let delay_samples = (time_ms / 1000.0) * sample_rate as f32;
        let desired_len = delay_samples.ceil() as usize + 1;
        Self {
            time_ms,
            sample_rate,
            delay_samples,
            current_samples: f64::from(delay_samples),
            glide: 1.0 / f64::from(DELAY_TIME_GLIDE_MS * sample_rate as f32 / 1000.0),
            min_len: desired_len.max(2),
            written: 0,
        }
    }

    fn refresh(&mut self, time_ms: f32, sample_rate: u32) {
        if self.time_ms.to_bits() == time_ms.to_bits() && self.sample_rate == sample_rate {
            return;
        }
        let current = self.current_samples;
        let same_rate = self.sample_rate == sample_rate;
        let written = self.written;
        *self = Self::new(time_ms, sample_rate);
        self.written = written;
        if same_rate {
            self.current_samples = current;
        }
    }

    /// Takes `loaded` at once when it heads for another Time than this cache does; only the
    /// echoes within the old Time, or within a running glide's current Time, stay in the line.
    /// Returns whether that cut off older audio.
    fn land(&mut self, loaded: &Self) -> bool {
        if self.time_ms.to_bits() == loaded.time_ms.to_bits()
            && self.sample_rate == loaded.sample_rate
        {
            return false;
        }
        let kept = (self.min_len - 1).max(self.current_samples.ceil() as usize);
        let cut = self.written > kept;
        let written = self.written.min(kept);
        *self = *loaded;
        self.written = written;
        cut
    }

    pub(in crate::synth) fn forget_history(&mut self) {
        self.written = 0;
    }

    #[cfg(test)]
    pub(in crate::synth) fn written(&self) -> usize {
        self.written
    }

    #[cfg(test)]
    pub(in crate::synth) fn current_samples(&self) -> f32 {
        self.current_samples as f32
    }

    fn glide(&mut self, len: usize) -> f32 {
        let target = f64::from(self.delay_samples.min((len - 1) as f32));
        let diff = target - self.current_samples;
        let next = self.current_samples + diff * self.glide;
        self.current_samples = if diff.abs() < 0.05 || next == self.current_samples {
            target
        } else {
            next
        };
        self.current_samples as f32
    }
}

/// A delay line holding up to `longest_ms`, set to `time_ms`. Built off the audio thread: on the
/// prep worker for bus slots, on the runtime thread for a Dub Throw press.
pub(in crate::synth) fn delay_line_state(
    longest_ms: f32,
    time_ms: f32,
    sample_rate: u32,
) -> FxBusState {
    let longest = DelayCache::new(longest_ms.max(time_ms), sample_rate);
    FxBusState::Delay {
        buf: resident_zeros(longest.min_len),
        idx: 0,
        cache: DelayCache::new(time_ms, sample_rate),
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::synth) struct ModDelayCache {
    rate_hz: f32,
    base_ms: f32,
    depth_ms: f32,
    sample_rate: u32,
    pub(in crate::synth) min_len: usize,
    phase_inc: f32,
}

impl ModDelayCache {
    pub(in crate::synth) fn new(params: &ModDelayParams, sample_rate: u32) -> Self {
        let need = (((params.base_ms + params.depth_ms + 5.0) / 1000.0) * sample_rate as f32).ceil()
            as usize;
        Self {
            rate_hz: params.rate_hz,
            base_ms: params.base_ms,
            depth_ms: params.depth_ms,
            sample_rate,
            min_len: need.max(2),
            phase_inc: 2.0 * PI * params.rate_hz / sample_rate as f32,
        }
    }

    fn refresh(&mut self, params: &ModDelayParams, sample_rate: u32) {
        if self.rate_hz.to_bits() == params.rate_hz.to_bits()
            && self.base_ms.to_bits() == params.base_ms.to_bits()
            && self.depth_ms.to_bits() == params.depth_ms.to_bits()
            && self.sample_rate == sample_rate
        {
            return;
        }
        *self = Self::new(params, sample_rate);
    }
}

/// Lands a kept line on the loaded Time; when that cut off older audio, the oldest kept echoes
/// fade in.
pub(in crate::synth) fn land_delay_line(
    buf: &mut [f32],
    idx: usize,
    cache: &mut DelayCache,
    loaded: &DelayCache,
) {
    if !cache.land(loaded) {
        return;
    }
    let len = buf.len();
    let fade = (cache.sample_rate * LANDED_EDGE_FADE_MS / 1000) as usize;
    let fade = fade.min(cache.written);
    for step in 0..fade {
        let distance = cache.written - step;
        buf[(idx + len - distance % len) % len] *= step as f32 / fade as f32;
    }
}

pub(in crate::synth) fn process_delay(
    state: &mut FxBusState,
    input: f32,
    time_ms: f32,
    feedback: f32,
    mix: f32,
    sample_rate: u32,
) -> f32 {
    let FxBusState::Delay { buf, idx, cache } = state else {
        return input;
    };
    cache.refresh(time_ms, sample_rate);
    let delay_samples = cache.glide(buf.len());
    let delayed = read_delay(buf, *idx, delay_samples, cache.written);
    buf[*idx] = (input + delayed * feedback).clamp(-2.0, 2.0);
    *idx = (*idx + 1) % buf.len();
    cache.written = (cache.written + 1).min(buf.len());
    (input * (1.0 - mix) + delayed * mix).clamp(-1.5, 1.5)
}

pub(in crate::synth) fn process_mod_delay(
    state: &mut FxBusState,
    input: f32,
    params: ModDelayParams,
    sample_rate: u32,
) -> f32 {
    let FxBusState::ModDelay {
        buf,
        idx,
        phase,
        cache,
    } = state
    else {
        return input;
    };
    cache.refresh(&params, sample_rate);
    let delay_ms = (params.base_ms
        + params.depth_ms * (crate::sine::sin_radians(*phase) + 1.0) * 0.5)
        .clamp(0.1, crate::synth::fx_params::MOD_DELAY_MAX_MS);
    let delayed = read_delay(buf, *idx, delay_ms * sample_rate as f32 / 1000.0, buf.len());
    buf[*idx] = (input + delayed * params.feedback).clamp(-2.0, 2.0);
    *idx = (*idx + 1) % buf.len();
    *phase = wrap_phase(*phase + cache.phase_inc);
    (input * (1.0 - params.mix) + delayed * params.mix).clamp(-1.5, 1.5)
}

/// Splits the delay into whole samples and a fraction before wrapping, so the fraction keeps
/// its precision however long the line is; reads further back than `written` are silence.
fn read_delay(buf: &[f32], write_idx: usize, delay_samples: f32, written: usize) -> f32 {
    let len = buf.len();
    let whole = delay_samples.floor();
    let back = delay_samples - whole;
    let whole = whole as usize;
    let newer = (write_idx + len - whole % len) % len;
    let older = (newer + len - 1) % len;
    let newer_sample = if whole <= written { buf[newer] } else { 0.0 };
    let older_sample = if whole < written { buf[older] } else { 0.0 };
    newer_sample * (1.0 - back) + older_sample * back
}

#[cfg(test)]
mod delay_tests;
#[cfg(test)]
mod time_change_tests;
