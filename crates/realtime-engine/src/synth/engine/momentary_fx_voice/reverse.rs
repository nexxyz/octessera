use super::capture_ring::CaptureRing;
use super::{pct_param, GainRamp, MsRange, SyncedLen, HANDOFF_MS};
use crate::synth::fx::blend::lerp2;
use crate::synth::tempo_clock::DEFAULT_BPM;
use serde_json::Value;
use std::collections::BTreeMap;

const LENGTH_MS: MsRange = (50.0, 1_000.0);
const LOOP_FADE_MS: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReverseParams {
    pub length: SyncedLen,
    pub mix: f32,
}

impl ReverseParams {
    pub(super) fn from_map(params: &BTreeMap<String, Value>, sample_rate: u32) -> Self {
        Self {
            length: SyncedLen::note_or_ms(
                params,
                "lengthPulses",
                "lengthMs",
                250.0,
                LENGTH_MS,
                sample_rate,
            ),
            mix: pct_param(params, "mixPct", 100.0),
        }
    }
}

/// One backwards read through the ring: it starts at the newest frame of `start` and walks back.
#[derive(Clone, Copy, Debug)]
struct ReverseHead {
    start: usize,
    pos: usize,
}

/// Captures one Length after the press, then plays each latest Length backwards. Consecutive
/// windows overlap by a short crossfade; the wet mix ramps in and out around them. A new Length,
/// turned or a note value following the tempo clock, plays from the next window on: the window
/// playing plays out at the Length it began with.
#[derive(Clone, Debug)]
pub(in crate::synth::engine) struct ReverseVoice {
    pub(super) params: ReverseParams,
    /// The Length in frames at `bpm`, which the next window plays.
    window_len: u32,
    /// The length of the window playing, once the first Length is captured.
    playing: Option<u32>,
    bpm: f32,
    sample_rate: u32,
    ring: CaptureRing,
    captured: u32,
    head: ReverseHead,
    fading: ReverseHead,
    fade_pos: u32,
    fade_len: u32,
    wet: GainRamp,
    releasing: bool,
}

impl ReverseVoice {
    pub(super) fn new(params: ReverseParams, sample_rate: u32) -> Self {
        let max_window = (LENGTH_MS.1 as u32 * sample_rate / 1_000) as usize;
        let fade_len = (sample_rate * LOOP_FADE_MS / 1_000).max(1);
        let idle = ReverseHead { start: 0, pos: 0 };
        let mut voice = Self {
            params,
            window_len: 0,
            playing: None,
            bpm: DEFAULT_BPM,
            sample_rate,
            ring: CaptureRing::new(2 * max_window + fade_len as usize + 8),
            captured: 0,
            head: idle,
            fading: idle,
            fade_pos: fade_len,
            fade_len,
            wet: GainRamp::new(0.0, HANDOFF_MS, sample_rate),
            releasing: false,
        };
        voice.time_window();
        voice
    }

    pub(super) fn revive(&mut self, params: ReverseParams) {
        self.retime(params);
        self.releasing = false;
    }

    pub(super) fn retime(&mut self, params: ReverseParams) {
        self.params = params;
        self.time_window();
    }

    pub(super) fn follow_tempo(&mut self, bpm: f32) {
        if bpm == self.bpm {
            return;
        }
        self.bpm = bpm;
        if self.params.length.follows_tempo() {
            self.time_window();
        }
    }

    fn time_window(&mut self) {
        let frames = self
            .params
            .length
            .frames_within(self.bpm, self.sample_rate, LENGTH_MS);
        self.window_len = frames as u32;
    }

    pub(super) fn silence(&mut self) {
        self.ring.silence();
    }

    pub(super) fn release(&mut self) {
        self.releasing = true;
    }

    pub(super) fn finished(&self) -> bool {
        self.releasing && self.wet.value() <= 0.0
    }

    pub(super) fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        self.ring.push(left, right);
        let window = match self.playing {
            Some(window) => window,
            None => {
                self.captured += 1;
                if self.captured < self.next_window() || self.releasing {
                    return (left, right);
                }
                self.start_window()
            }
        };
        let (mut wet_l, mut wet_r) = self.read(self.head);
        if self.fade_pos < self.fade_len {
            let (old_l, old_r) = self.read(self.fading);
            let t = self.fade_pos as f32 / self.fade_len as f32;
            wet_l = old_l + (wet_l - old_l) * t;
            wet_r = old_r + (wet_r - old_r) * t;
            self.fading.pos += 1;
            self.fade_pos += 1;
        }
        self.head.pos += 1;
        if self.head.pos >= (window - self.fade_len) as usize {
            self.fading = self.head;
            self.start_window();
            self.fade_pos = 0;
        }
        let gain = self.params.mix * self.wet.toward(if self.releasing { 0.0 } else { 1.0 });
        lerp2((left, right), (wet_l, wet_r), gain)
    }

    fn next_window(&self) -> u32 {
        self.window_len.max(3 * self.fade_len)
    }

    /// Starts a window at the newest frame, at the Length set now.
    fn start_window(&mut self) -> u32 {
        let window = self.next_window();
        self.head = ReverseHead {
            start: self.ring.index_back(0),
            pos: 0,
        };
        self.playing = Some(window);
        window
    }

    fn read(&self, head: ReverseHead) -> (f32, f32) {
        let len = self.ring.len();
        self.ring
            .frame_at((head.start + len - head.pos % len) % len)
    }
}
