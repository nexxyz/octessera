use super::super::voice_pool::{PooledVoice, VoicePool};
use super::auto_voice_budget::{AutoBudgetReading, AutoVoiceBudget};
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

/// The most voices the device ever sounds: the lane pool, the last limit after each instrument's
/// Max Voices and the Polyphony budget.
pub(super) const VOICE_POOL: usize = SYNTH_VOICE_LANE_CAPACITY;

#[derive(Clone, Copy)]
enum StealLane {
    Synth(usize),
    Sample(usize),
}

impl SynthEngine {
    /// Voices count against the budgets until a steal starts fading them out; the fading voice
    /// keeps its lane, and the worker cost, until it is silent. Sampler voices count as any other.
    fn sounding_voice_count(&self, slot: usize) -> usize {
        self.synth_voice_pool.sounding_count_for_slot(slot)
            + self.sample_voice_pool.sounding_count_for_slot(slot)
    }

    fn sounding_voice_total(&self) -> usize {
        (0..INSTRUMENT_SLOT_COUNT)
            .map(|slot| self.sounding_voice_count(slot))
            .sum()
    }

    /// The voices Polyphony counts, also while the routing tree holds them.
    pub(super) fn sounding_voices(&self) -> usize {
        if self.voice_pools_home() {
            return self.sounding_voice_total();
        }
        let profile = self.profile_snapshot();
        profile.active_synth_voices + profile.active_sample_voices
    }

    /// The load Auto Polyphony follows: the render's share of a block, which the routing-tree
    /// workers measure for themselves while the callback only finishes their blocks.
    fn voice_budget_load(&self) -> f32 {
        self.worker_utilization_ppm
            .map_or(self.smoothed_load_ratio, |ppm| {
                self.smoothed_load_ratio.max(ppm as f32 / 1_000_000.0)
            })
    }

    /// The most voices `slot` sounds at once in each pool: its Max Voices.
    pub(super) fn slot_voice_limit(&self, slot: usize) -> usize {
        usize::from(self.voicing[slot].max_voices)
    }

    /// The voices Polyphony lets the device sound at once: the pool with None, 12 or 16, or the
    /// budget Auto keeps under its start load.
    pub(super) fn global_voice_budget(&self) -> usize {
        match self.voice_stealing_mode {
            VoiceStealingMode::None => VOICE_POOL,
            VoiceStealingMode::Fixed12 => 12,
            VoiceStealingMode::Fixed16 => 16,
            VoiceStealingMode::AutoSoft
            | VoiceStealingMode::AutoBalanced
            | VoiceStealingMode::AutoHard => self.auto_voice_budget.budget(),
        }
    }

    /// The load at which the current Auto mode starts shedding voices; None outside Auto.
    fn auto_start_load(&self) -> Option<f32> {
        let limits = self.voice_limits;
        match self.voice_stealing_mode {
            VoiceStealingMode::AutoSoft => Some(limits.soft_start),
            VoiceStealingMode::AutoBalanced => Some(limits.balanced_start),
            VoiceStealingMode::AutoHard => Some(limits.hard_start),
            VoiceStealingMode::None | VoiceStealingMode::Fixed12 | VoiceStealingMode::Fixed16 => {
                None
            }
        }
    }

    /// Once a block: Auto follows the block's load, and the voices past the device budget fade
    /// out at once while the voices are home, else at the next note.
    pub(super) fn follow_block_load(&mut self) {
        let Some(start) = self.auto_start_load() else {
            return;
        };
        self.auto_voice_budget.update(AutoBudgetReading {
            load: self.voice_budget_load(),
            start,
            sounding: self.sounding_voices(),
            clock: self.sample_clock,
            sample_rate: self.sample_rate,
        });
        self.enforce_global_voice_budget();
    }

    /// A Polyphony change starts Auto from the whole pool.
    pub(super) fn reset_auto_voice_budget(&mut self) {
        self.auto_voice_budget = AutoVoiceBudget::new(VOICE_POOL);
    }

    /// Each instrument's Max Voices holds in every Polyphony mode; None only skips the device
    /// budget.
    pub(super) fn enforce_voice_budgets(&mut self) {
        for slot in 0..INSTRUMENT_SLOT_COUNT {
            self.enforce_slot_voice_budget(slot);
        }
        if self.voice_stealing_mode != VoiceStealingMode::None {
            self.enforce_global_voice_budget();
        }
    }

    /// A note's Unison copies always fit: the slot's synth voices may reach the copies of its
    /// largest sounding note, so Max Voices 1 with 4 copies plays one note of 4 voices.
    pub(super) fn enforce_slot_voice_budget(&mut self, slot: usize) {
        let slot_limit = self.slot_voice_limit(slot);
        let synth_limit = slot_limit.max(self.largest_sounding_note(slot));
        while self.synth_voice_pool.sounding_count_for_slot(slot) > synth_limit {
            let Some(lane) = self.synth_slot_steal_lane(slot, 0) else {
                break;
            };
            if !self.fade_out(StealLane::Synth(lane)) {
                break;
            }
        }
        while self.sample_voice_pool.sounding_count_for_slot(slot) > slot_limit {
            let Some(lane) = self.sample_slot_steal_lane(slot) else {
                break;
            };
            if !self.fade_out(StealLane::Sample(lane)) {
                break;
            }
        }
    }

    fn largest_sounding_note(&self, slot: usize) -> usize {
        self.synth_voice_pool.slot_lanes(slot).map_or(0, |lanes| {
            lanes
                .iter()
                .filter_map(|lane| self.synth_voice_pool.lane(*lane))
                .filter(|voice| voice.active && !voice.declick.is_fading())
                .map(|voice| usize::from(voice.unison_copies))
                .max()
                .unwrap_or(0)
        })
    }

    fn enforce_global_voice_budget(&mut self) {
        let budget = self.global_voice_budget();
        while self.sounding_voice_total() > budget {
            let active_slot_count = (0..INSTRUMENT_SLOT_COUNT)
                .filter(|slot| self.sounding_voice_count(*slot) > 0)
                .count();
            let fair_share =
                (budget + active_slot_count.saturating_sub(1)) / active_slot_count.max(1);
            let preserve_final_voice = budget >= active_slot_count;
            let candidate = self
                .over_share_steal_candidate(fair_share, preserve_final_voice)
                .or_else(|| self.global_steal_candidate(preserve_final_voice));
            let Some(lane) = candidate else {
                break;
            };
            if !self.fade_out(lane) {
                break;
            }
        }
    }

    /// Fades out the voice at `lane`, and with a synth voice every other copy of its Unison note.
    fn fade_out(&mut self, lane: StealLane) -> bool {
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
    fn slot_steal_candidate(&self, slot: usize) -> Option<(StealCandidate, StealLane)> {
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

    fn global_steal_candidate(&self, preserve_final_voice: bool) -> Option<StealLane> {
        (0..INSTRUMENT_SLOT_COUNT)
            .filter(|slot| !preserve_final_voice || self.sounding_voice_count(*slot) > 1)
            .filter_map(|slot| self.slot_steal_candidate(slot))
            .reduce(|best, next| if next.0.beats(&best.0) { next } else { best })
            .map(|(_, lane)| lane)
    }

    fn over_share_steal_candidate(
        &self,
        fair_share: usize,
        preserve_final_voice: bool,
    ) -> Option<StealLane> {
        let mut best_slot: Option<(usize, usize)> = None;
        for slot_idx in 0..INSTRUMENT_SLOT_COUNT {
            let active_count = self.sounding_voice_count(slot_idx);
            if active_count <= fair_share || (preserve_final_voice && active_count <= 1) {
                continue;
            }
            let excess = active_count - fair_share;
            match best_slot {
                Some((_, best_excess)) if excess <= best_excess => {}
                _ => best_slot = Some((slot_idx, excess)),
            }
        }
        best_slot
            .and_then(|(slot_idx, _)| self.slot_steal_candidate(slot_idx))
            .map(|(_, lane)| lane)
    }
}

/// With a free lane, a steal fades its victim out in place and the new note takes the free lane;
/// only a full pool hands the victim's lane straight to the new note.
pub(super) fn split_steal(
    victim_lane: Option<usize>,
    free_lane: Option<usize>,
) -> (Option<usize>, Option<usize>) {
    match (victim_lane, free_lane) {
        (Some(victim), Some(_)) => (None, Some(victim)),
        _ => (victim_lane, None),
    }
}
