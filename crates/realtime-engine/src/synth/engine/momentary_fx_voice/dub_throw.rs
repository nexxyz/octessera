use super::{param_f32, pct_param, GainRamp, SyncedLen, ENVELOPE_MS};
use crate::synth::fx::blend::send2;
use crate::synth::fx::{delay_line_state, land_delay_time, process_delay, FxBusState};
use crate::synth::tempo_clock::{pulse_frames, DEFAULT_BPM};
use crate::synth::types::MIN_TEMPO_BPM;
use serde_json::Value;
use std::collections::BTreeMap;

/// Echoes below this level (-80 dB) count as gone.
const SILENT_LEVEL: f32 = 1.0e-4;
/// A tail still ringing this long after release fades out over `TAIL_FADE_MS`, so a long, high
/// feedback throw does not hold one of the two Play FX slots for a minute.
const TAIL_LIMIT_SECONDS: u32 = 10;
const TAIL_FADE_MS: u32 = 1_000;
const DEFAULT_PULSES: f32 = 24.0;
/// The longest Time a throw can be retimed to: a 1/2 note, 3 s at the slowest tempo and so
/// longer than the longest fixed Time.
const LONGEST_PULSES: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DubThrowParams {
    pub delay: SyncedLen,
    pub feedback: f32,
    pub mix: f32,
}

impl DubThrowParams {
    pub(super) fn from_map(params: &BTreeMap<String, Value>, sample_rate: u32) -> Self {
        Self {
            delay: if params.contains_key("delayMs") {
                SyncedLen::Frames(
                    param_f32(params, "delayMs", 500.0).clamp(50.0, 2_000.0) * sample_rate as f32
                        / 1_000.0,
                )
            } else {
                SyncedLen::pulses(params, "timePulses", DEFAULT_PULSES)
            },
            feedback: pct_param(params, "feedbackPct", 55.0).min(0.9),
            mix: pct_param(params, "mixPct", 70.0),
        }
    }
}

/// Sends the target into a pair of bus delay lines while held. After release the send closes and
/// the echoes keep trailing off, at a Time set in a note value still following the tempo; the
/// voice ends once a full delay time has passed in silence, or after the tail limit and its fade.
#[derive(Clone, Debug)]
pub(in crate::synth::engine) struct DubThrowVoice {
    pub(super) params: DubThrowParams,
    /// The delay time in frames at `bpm`.
    pub(in crate::synth::engine) delay_len: f32,
    bpm: f32,
    /// Until its first frame the throw takes the tempo clock's Time at once, not by a glide.
    fresh: bool,
    delay_l: FxBusState,
    delay_r: FxBusState,
    max_len: f32,
    send: GainRamp,
    releasing: bool,
    quiet_frames: u32,
    tail_frames: u32,
    tail_limit: u32,
    tail: GainRamp,
    sample_rate: u32,
}

impl DubThrowVoice {
    pub(super) fn new(params: DubThrowParams, sample_rate: u32) -> Self {
        let pulses = match params.delay {
            SyncedLen::Pulses(pulses) => pulses,
            SyncedLen::Frames(_) => DEFAULT_PULSES,
        };
        let max_len = pulse_frames(pulses.max(LONGEST_PULSES), MIN_TEMPO_BPM, sample_rate);
        let longest_ms = max_len * 1_000.0 / sample_rate as f32;
        let delay_len = params.delay.frames_at(DEFAULT_BPM, sample_rate);
        let time_ms = delay_len.min(max_len) * 1_000.0 / sample_rate as f32;
        Self {
            params,
            delay_len,
            bpm: DEFAULT_BPM,
            fresh: true,
            delay_l: delay_line_state(longest_ms, time_ms, sample_rate),
            delay_r: delay_line_state(longest_ms, time_ms, sample_rate),
            max_len,
            send: GainRamp::new(0.0, ENVELOPE_MS, sample_rate),
            releasing: false,
            quiet_frames: 0,
            tail_frames: 0,
            tail_limit: TAIL_LIMIT_SECONDS * sample_rate,
            tail: GainRamp::new(1.0, TAIL_FADE_MS, sample_rate),
            sample_rate,
        }
    }

    pub(super) fn revive(&mut self, params: DubThrowParams) {
        self.retime(params);
        self.releasing = false;
        self.tail_frames = 0;
    }

    pub(super) fn retime(&mut self, params: DubThrowParams) {
        self.params = params;
        self.delay_len = params.delay.frames_at(self.bpm, self.sample_rate);
    }

    /// A Time set in a note value glides to the new tempo's, held or ringing after release.
    pub(super) fn follow_tempo(&mut self, bpm: f32) {
        if bpm == self.bpm {
            return;
        }
        self.bpm = bpm;
        if !self.params.delay.follows_tempo() {
            return;
        }
        self.delay_len = self.params.delay.frames_at(bpm, self.sample_rate);
        if self.fresh {
            let time_ms = self.time_ms();
            land_delay_time(&mut self.delay_l, time_ms, self.sample_rate);
            land_delay_time(&mut self.delay_r, time_ms, self.sample_rate);
        }
    }

    fn time_ms(&self) -> f32 {
        self.delay_len() * 1_000.0 / self.sample_rate as f32
    }

    pub(super) fn silence(&mut self) {
        self.delay_l.silence();
        self.delay_r.silence();
    }

    pub(super) fn release(&mut self) {
        self.releasing = true;
    }

    pub(super) fn finished(&self) -> bool {
        self.releasing
            && self.send.value() <= 0.0
            && (self.quiet_frames as f32 > self.delay_len() + 64.0 || self.tail.value() <= 0.0)
    }

    fn delay_len(&self) -> f32 {
        self.delay_len.min(self.max_len)
    }

    pub(super) fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        let send = self.send.toward(if self.releasing { 0.0 } else { 1.0 });
        if self.releasing {
            self.tail_frames = self.tail_frames.saturating_add(1);
        }
        let tail = self.tail.toward(if self.tail_frames > self.tail_limit {
            0.0
        } else {
            1.0
        });
        self.fresh = false;
        let time_ms = self.time_ms();
        let feedback = self.params.feedback;
        let rate = self.sample_rate;
        let wet_l = process_delay(&mut self.delay_l, left * send, time_ms, feedback, 1.0, rate);
        let wet_r = process_delay(
            &mut self.delay_r,
            right * send,
            time_ms,
            feedback,
            1.0,
            rate,
        );
        if self.releasing && send <= 0.0 && wet_l.abs().max(wet_r.abs()) < SILENT_LEVEL {
            self.quiet_frames = self.quiet_frames.saturating_add(1);
        } else {
            self.quiet_frames = 0;
        }
        let mix = self.params.mix * tail;
        send2((left, right), (wet_l, wet_r), mix)
    }
}
