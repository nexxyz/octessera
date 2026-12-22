//! Which voice a steal takes: one rule for every instrument and both voice pools, and the
//! fade that follows.
use super::super::voice_pool::{PooledVoice, VoicePool};
use super::sample_voice::SampleVoice;
use super::*;

/// What a steal weighs for one voice: how loud it plays (its amp envelope level through its slot's
/// gain), whether it is releasing, its velocity and when it started.
pub(in crate::synth) trait StealRank {
    fn steal_rank(&self) -> (f32, bool, u8, u64);

    /// The Unison note the voice is a copy of; 0 when it sounds once.
    fn unison_group(&self) -> u32 {
        0
    }
}

impl StealRank for Voice {
    fn steal_rank(&self) -> (f32, bool, u8, u64) {
        (
            self.amp_env.level * self.output_gain,
            self.amp_env.is_releasing(),
            self.velocity,
            self.started_sample,
        )
    }

    fn unison_group(&self) -> u32 {
        self.unison_group
    }
}

impl StealRank for SampleVoice {
    fn steal_rank(&self) -> (f32, bool, u8, u64) {
        (
            self.shape.amp_env.level * self.gain,
            self.shape.amp_env.is_releasing(),
            self.velocity,
            self.started_sample,
        )
    }
}

/// One instrument rule for every voice: the quietest voices make way first, a releasing voice
/// before a held one, a note younger than 30 ms is protected, and ties go to the oldest note.
#[derive(Clone, Copy)]
pub(super) struct StealCandidate {
    score: f32,
    started: u64,
    pub(super) lane: usize,
}

impl StealCandidate {
    fn new(voice: &impl StealRank, lane: usize, now: u64, sample_rate: u32) -> Self {
        let (level, releasing, velocity, started) = voice.steal_rank();
        let age_ms = (now.saturating_sub(started) as f32) * 1000.0 / (sample_rate as f32);
        let mut score = level;
        if releasing {
            score -= 0.5;
        }
        score += (f32::from(velocity) / 127.0) * 0.2;
        if age_ms < 30.0 {
            score += 1.0;
        }
        Self {
            score,
            started,
            lane,
        }
    }

    fn beats(&self, other: &Self) -> bool {
        self.score
            .total_cmp(&other.score)
            .then(self.started.cmp(&other.started))
            .then(self.lane.cmp(&other.lane))
            .is_lt()
    }

    fn better(self, other: Self) -> Self {
        if other.beats(&self) {
            other
        } else {
            self
        }
    }
}

impl<V: PooledVoice + StealRank, const LANES: usize> VoicePool<V, LANES> {
    /// The sounding voice of `slot` a steal takes first; a voice already fading is not counted,
    /// nor a copy of the Unison note `admitting` (0 for none) that is taking its lanes.
    pub(super) fn slot_steal_candidate(
        &self,
        slot: usize,
        now: u64,
        sample_rate: u32,
        admitting: u32,
    ) -> Option<StealCandidate> {
        self.slot_lanes(slot)?
            .iter()
            .filter_map(|&lane| {
                let voice = self.lane(lane)?;
                (voice.is_active()
                    && !voice.declick().is_fading()
                    && (admitting == 0 || voice.unison_group() != admitting))
                    .then(|| StealCandidate::new(voice, lane, now, sample_rate))
            })
            .reduce(StealCandidate::better)
    }

    fn global_steal_candidate(
        &self,
        now: u64,
        sample_rate: u32,
        admitting: u32,
    ) -> Option<StealCandidate> {
        (0..INSTRUMENT_SLOT_COUNT)
            .filter_map(|slot| self.slot_steal_candidate(slot, now, sample_rate, admitting))
            .reduce(StealCandidate::better)
    }
}

#[derive(Clone, Copy)]
pub(super) enum StealLane {
    Synth(usize),
    Sample(usize),
}

impl SynthEngine {
    /// Fades out the voice at `lane`, and with a synth voice every other copy of its Unison note.
    pub(super) fn fade_out(&mut self, lane: StealLane) -> bool {
        let faded = match lane {
            StealLane::Synth(lane) => {
                let note = self
                    .synth_voice_pool
                    .lane(lane)
                    .map(|voice| (usize::from(voice.instrument_slot), voice.unison_group));
                let faded = self.synth_voice_pool.fade_out_lane(lane);
                if let Some((slot, group)) = note.filter(|_| faded) {
                    self.fade_unison_group(slot, group);
                }
                faded
            }
            StealLane::Sample(lane) => self.sample_voice_pool.fade_out_lane(lane),
        };
        if faded {
            self.record_voice_steal();
        }
        faded
    }

    /// The steal age clock is the one new voices start on, also on the routing-tree executor.
    /// The steal never takes a copy of the Unison note `admitting` (0 for none) a note-on is
    /// still placing.
    pub(super) fn synth_slot_steal_lane(&self, slot: usize, admitting: u32) -> Option<usize> {
        self.synth_voice_pool
            .slot_steal_candidate(
                slot,
                self.event_block_sample_clock(),
                self.sample_rate,
                admitting,
            )
            .map(|candidate| candidate.lane)
    }

    pub(super) fn synth_global_steal_lane(&self, admitting: u32) -> Option<usize> {
        self.synth_voice_pool
            .global_steal_candidate(self.event_block_sample_clock(), self.sample_rate, admitting)
            .map(|candidate| candidate.lane)
    }

    pub(super) fn sample_slot_steal_lane(&self, slot: usize) -> Option<usize> {
        self.sample_voice_pool
            .slot_steal_candidate(slot, self.event_block_sample_clock(), self.sample_rate, 0)
            .map(|candidate| candidate.lane)
    }

    pub(super) fn sample_global_steal_lane(&self) -> Option<usize> {
        self.sample_voice_pool
            .global_steal_candidate(self.event_block_sample_clock(), self.sample_rate, 0)
            .map(|candidate| candidate.lane)
    }

    /// The instrument's voice a steal takes first, from whichever pool holds its voices.
    pub(super) fn slot_steal_candidate(&self, slot: usize) -> Option<(StealCandidate, StealLane)> {
        let now = self.event_block_sample_clock();
        let synth = self
            .synth_voice_pool
            .slot_steal_candidate(slot, now, self.sample_rate, 0)
            .map(|candidate| (candidate, StealLane::Synth(candidate.lane)));
        let sample = self
            .sample_voice_pool
            .slot_steal_candidate(slot, now, self.sample_rate, 0)
            .map(|candidate| (candidate, StealLane::Sample(candidate.lane)));
        match (synth, sample) {
            (Some(synth), Some(sample)) if sample.0.beats(&synth.0) => Some(sample),
            (Some(synth), _) => Some(synth),
            (None, sample) => sample,
        }
    }

    /// The quietest voice of any instrument, with `counts` its sounding voices.
    pub(super) fn global_steal_candidate(
        &self,
        counts: &[usize; INSTRUMENT_SLOT_COUNT],
        preserve_final_voice: bool,
    ) -> Option<(usize, StealLane)> {
        (0..INSTRUMENT_SLOT_COUNT)
            .filter(|slot| !preserve_final_voice || counts[*slot] > 1)
            .filter_map(|slot| {
                self.slot_steal_candidate(slot)
                    .map(|(candidate, lane)| (candidate, slot, lane))
            })
            .reduce(|best, next| if next.0.beats(&best.0) { next } else { best })
            .map(|(_, slot, lane)| (slot, lane))
    }
}
