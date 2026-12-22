use super::super::voice_pool::{PooledVoice, VoicePool};
use super::auto_voice_budget::AutoBudgetReading;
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
/// Max Voices and the CPU Guard budget.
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

    /// The voices CPU Guard counts, also while the routing tree holds them; a voice a steal is
    /// fading out no longer counts there either, so a cut does not reopen controls windows for
    /// the length of its fades.
    pub(super) fn sounding_voices(&self) -> usize {
        if self.voice_pools_home() {
            return self.sounding_voice_total();
        }
        #[cfg(feature = "routing-tree-executor")]
        if self.routing_tree_assignment.is_some() {
            return self.routing_tree_sounding_voices;
        }
        0
    }

    /// The settled load CPU Guard Auto grows back by: the render's smoothed share of a block,
    /// which the routing-tree workers measure for themselves while the callback only finishes
    /// their blocks.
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

    /// The synth voices `slot` sounds at once with a note of `copies` Unison copies among them:
    /// the copies always fit, so Max Voices 1 with 4 copies plays one note of 4 voices.
    pub(super) fn synth_voice_limit(&self, slot: usize, copies: usize) -> usize {
        self.slot_voice_limit(slot).max(copies)
    }

    /// The voices CPU Guard lets the device sound at once: the pool with Off, 32 or 64, or the
    /// budget Auto keeps under its start load.
    pub(super) fn global_voice_budget(&self) -> usize {
        match self.voice_stealing_mode {
            VoiceStealingMode::None => VOICE_POOL,
            VoiceStealingMode::Fixed32 => 32,
            VoiceStealingMode::Fixed64 => 64,
            VoiceStealingMode::AutoSoft
            | VoiceStealingMode::AutoBalanced
            | VoiceStealingMode::AutoHard => self.auto_voice_budget.budget(),
        }
    }

    /// The load at which the current Auto mode starts shedding voices; None outside Auto.
    fn auto_start_load(&self) -> Option<f32> {
        let limits = self.auto_start_loads;
        match self.voice_stealing_mode {
            VoiceStealingMode::AutoSoft => Some(limits.soft_start),
            VoiceStealingMode::AutoBalanced => Some(limits.balanced_start),
            VoiceStealingMode::AutoHard => Some(limits.hard_start),
            VoiceStealingMode::None | VoiceStealingMode::Fixed32 | VoiceStealingMode::Fixed64 => {
                None
            }
        }
    }

    /// Once a block: Auto follows the load, `block_load` being the block just rendered, and the
    /// voices past the device budget fade out at once while the voices are home, else in the
    /// routing tree's next controls window.
    pub(super) fn follow_block_load(&mut self, block_load: f32) {
        let Some(start) = self.auto_start_load() else {
            return;
        };
        let settled_load = self.voice_budget_load();
        self.auto_voice_budget.update(AutoBudgetReading {
            load: settled_load.max(block_load),
            settled_load,
            start,
            sounding: self.sounding_voices(),
            clock: self.sample_clock + self.idle_frames,
            sample_rate: self.sample_rate,
        });
        self.enforce_global_voice_budget();
    }

    /// An underrun or a missed quantum, on the audio thread: counted in every mode, so the
    /// runtime can tell the player; Auto cuts at once and starts shedding under the load it came
    /// at from then on, while the fixed modes and None ignore it.
    pub fn note_audio_miss(&mut self) {
        self.audio_misses = self.audio_misses.wrapping_add(1);
        let Some(start) = self.auto_start_load() else {
            return;
        };
        let settled_load = self.voice_budget_load();
        self.auto_voice_budget.note_miss(AutoBudgetReading {
            load: settled_load.max(self.previous_block_load),
            settled_load,
            start,
            sounding: self.sounding_voices(),
            clock: self.sample_clock + self.idle_frames,
            sample_rate: self.sample_rate,
        });
        self.enforce_global_voice_budget();
    }

    /// The inline output skipped a block because the engine is idle: Auto's holds still count
    /// it, so a cut budget grows back through silence as it does while notes sound.
    pub fn skip_idle_block(&mut self, frames: usize) {
        self.idle_frames = self.idle_frames.saturating_add(frames as u64);
    }

    /// The miss epoch of the config the engine plays.
    pub fn audio_miss_epoch(&self) -> u64 {
        self.audio_miss_epoch
    }

    /// A miss of what played in `epoch`: dropped once a config from a newer epoch took over, as
    /// the runtime counts the new epoch's misses only.
    pub fn note_audio_miss_of_epoch(&mut self, epoch: u64) {
        if epoch == self.audio_miss_epoch {
            self.note_audio_miss();
        }
    }

    /// A config from a new miss epoch, which the runtime starts with each patch load that
    /// changes the sound and each CPU Guard change, counts its misses from 0, so the runtime tells
    /// them from the misses of what played before.
    pub(super) fn follow_audio_miss_epoch(&mut self, epoch: u64) {
        if self.audio_miss_epoch != epoch {
            self.audio_miss_epoch = epoch;
            self.audio_misses = 0;
        }
    }

    /// A CPU Guard change starts Auto from the whole pool and the mode's own start load.
    pub(super) fn reset_auto_voice_budget(&mut self) {
        self.auto_voice_budget.restart();
    }

    /// Each instrument's Max Voices holds in every CPU Guard mode; Off only skips the device
    /// budget.
    pub(super) fn enforce_voice_budgets(&mut self) {
        for slot in 0..INSTRUMENT_SLOT_COUNT {
            self.enforce_slot_voice_budget(slot);
        }
        self.enforce_global_voice_budget();
    }

    /// The routing tree's controls window, where the worker-held voices are home for a moment,
    /// fades the excess a budget cut left while they were away.
    #[cfg(feature = "routing-tree-executor")]
    pub(super) fn enforce_pending_device_budget(&mut self) {
        if self.device_budget_overrun {
            self.enforce_global_voice_budget();
        }
    }

    /// The slot's synth voices may reach the copies of its largest sounding note, counted again
    /// after each steal, which may fade that note.
    pub(super) fn enforce_slot_voice_budget(&mut self, slot: usize) {
        let slot_limit = self.slot_voice_limit(slot);
        while self.synth_voice_pool.sounding_count_for_slot(slot)
            > self.synth_voice_limit(slot, self.largest_sounding_note(slot))
        {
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

    /// Fades the quietest voices past the device budget, an instrument over its fair share of it
    /// first. The voices are counted once and each steal recounts only its own instrument, so a
    /// deep cut costs one pass over the steal's instrument per steal.
    pub(super) fn enforce_global_voice_budget(&mut self) {
        let budget = self.global_voice_budget();
        if self.voice_stealing_mode == VoiceStealingMode::None {
            self.device_budget_overrun = false;
            return;
        }
        if !self.voice_pools_home() {
            self.device_budget_overrun = self.sounding_voices() > budget;
            return;
        }
        self.device_budget_overrun = false;
        let mut counts: [usize; INSTRUMENT_SLOT_COUNT] =
            std::array::from_fn(|slot| self.sounding_voice_count(slot));
        let mut total: usize = counts.iter().sum();
        while total > budget {
            let active_slot_count = counts.iter().filter(|count| **count > 0).count();
            let fair_share =
                (budget + active_slot_count.saturating_sub(1)) / active_slot_count.max(1);
            let preserve_final_voice = budget >= active_slot_count;
            let candidate = over_share_slot(&counts, fair_share, preserve_final_voice)
                .and_then(|slot| {
                    self.slot_steal_candidate(slot)
                        .map(|(_, lane)| (slot, lane))
                })
                .or_else(|| self.global_steal_candidate(&counts, preserve_final_voice));
            let Some((slot, lane)) = candidate else {
                break;
            };
            if !self.fade_out(lane) {
                break;
            }
            let left = self.sounding_voice_count(slot);
            total -= counts[slot] - left;
            counts[slot] = left;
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

    /// The quietest voice of any instrument, with `counts` its sounding voices.
    fn global_steal_candidate(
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

/// The instrument furthest over its fair share of the device budget, the first on a tie.
fn over_share_slot(
    counts: &[usize; INSTRUMENT_SLOT_COUNT],
    fair_share: usize,
    preserve_final_voice: bool,
) -> Option<usize> {
    let mut best_slot: Option<(usize, usize)> = None;
    for (slot, &count) in counts.iter().enumerate() {
        if count <= fair_share || (preserve_final_voice && count <= 1) {
            continue;
        }
        let excess = count - fair_share;
        match best_slot {
            Some((_, best_excess)) if excess <= best_excess => {}
            _ => best_slot = Some((slot, excess)),
        }
    }
    best_slot.map(|(slot, _)| slot)
}
