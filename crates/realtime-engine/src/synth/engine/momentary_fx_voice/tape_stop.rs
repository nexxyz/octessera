use super::capture_ring::CaptureRing;
use super::{GainRamp, MsRange, SyncedLen, HANDOFF_MS};
use crate::synth::fx::blend::crossfade2;
use crate::synth::tempo_clock::DEFAULT_BPM;
use serde_json::Value;
use std::collections::BTreeMap;

/// Below this speed the stopping tape fades to silence, so a full stop has no DC step.
const SILENT_SPEED: f32 = 0.15;
/// Lag grows by at most half of Stop plus half of Start, so two seconds plus slack covers both.
const RING_SECONDS: u32 = 2;
const STOP_MS: MsRange = (50.0, 2_000.0);
const START_MS: MsRange = (10.0, 2_000.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TapeStopParams {
    pub stop: SyncedLen,
    pub start: SyncedLen,
}

impl TapeStopParams {
    pub(super) fn from_map(params: &BTreeMap<String, Value>, sample_rate: u32) -> Self {
        let len = |pulses_key, ms_key, fallback, range| {
            SyncedLen::note_or_ms(params, pulses_key, ms_key, fallback, range, sample_rate)
        };
        Self {
            stop: len("stopPulses", "stopMs", 700.0, STOP_MS),
            start: len("startPulses", "startMs", 300.0, START_MS),
        }
    }
}

/// Plays the target from a capture ring whose read speed ramps to zero while held and back to
/// one after release; the read point falls behind by the integral of `1 - speed`. A Stop or
/// Start set in a note value follows the tempo clock from the speed the tape is at.
#[derive(Clone, Debug)]
pub(in crate::synth::engine) struct TapeStopVoice {
    pub(super) params: TapeStopParams,
    bpm: f32,
    sample_rate: u32,
    /// The speed change per frame at `bpm`, stopping and starting.
    pub(in crate::synth::engine) steps: (f32, f32),
    ring: CaptureRing,
    speed: f32,
    lag: f32,
    releasing: bool,
    handoff: GainRamp,
}

impl TapeStopVoice {
    pub(super) fn new(params: TapeStopParams, sample_rate: u32) -> Self {
        let mut voice = Self {
            params,
            bpm: DEFAULT_BPM,
            sample_rate,
            steps: (0.0, 0.0),
            ring: CaptureRing::new((sample_rate * RING_SECONDS) as usize + 64),
            speed: 1.0,
            lag: 0.0,
            releasing: false,
            handoff: GainRamp::new(1.0, HANDOFF_MS, sample_rate),
        };
        voice.time_steps();
        voice
    }

    pub(super) fn revive(&mut self, params: TapeStopParams) {
        self.retime(params);
        self.releasing = false;
    }

    pub(super) fn retime(&mut self, params: TapeStopParams) {
        self.params = params;
        self.time_steps();
    }

    pub(super) fn follow_tempo(&mut self, bpm: f32) {
        if bpm == self.bpm {
            return;
        }
        self.bpm = bpm;
        if self.params.stop.follows_tempo() || self.params.start.follows_tempo() {
            self.time_steps();
        }
    }

    fn time_steps(&mut self) {
        let frames = |len: SyncedLen, range| len.frames_within(self.bpm, self.sample_rate, range);
        self.steps = (
            1.0 / frames(self.params.stop, STOP_MS),
            1.0 / frames(self.params.start, START_MS),
        );
    }

    pub(super) fn silence(&mut self) {
        self.ring.silence();
    }

    pub(super) fn release(&mut self) {
        self.releasing = true;
        if self.speed <= 0.0 {
            self.lag = 0.0;
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.releasing && self.speed >= 1.0 && self.handoff.value() <= 0.0
    }

    pub(super) fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        self.ring.push(left, right);
        if self.releasing {
            self.speed = (self.speed + self.steps.1).min(1.0);
        } else {
            self.speed = (self.speed - self.steps.0).max(0.0);
        }
        if self.speed > 0.0 {
            let max_lag = (self.ring.len() - 3) as f32;
            self.lag = (self.lag + 1.0 - self.speed).min(max_lag);
        }
        let (tape_l, tape_r) = self.ring.read_back(self.lag);
        let level = (self.speed / SILENT_SPEED).min(1.0);
        let wet = if self.releasing && self.speed >= 1.0 {
            self.handoff.toward(0.0)
        } else {
            self.handoff.toward(1.0)
        };
        crossfade2((left, right), (tape_l * level, tape_r * level), wet)
    }
}
