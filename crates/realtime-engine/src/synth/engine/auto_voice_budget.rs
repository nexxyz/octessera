//! CPU Guard's Auto device budget: how many voices may sound at the measured load. Above the
//! start load, read from the lower of the last two blocks so a burst is cut within two blocks,
//! it drops below the sounding voices in proportion to the overload, so the render gets back
//! under the start load within a few blocks; once the settled load sits under it, less a
//! hysteresis margin, it grows back gradually. An underrun or a missed quantum is an overload
//! at any load: it cuts at once, and one that comes near the start load also lowers the start
//! load, the first such moment of misses by a small margin and a later miss to under the load
//! it came at, where it stays until a patch load, a CPU Guard change or a Perf. Mode change
//! forgets it. The learned start is a load, so an edit that lightens the patch lets more voices
//! through without it moving. It never drops below a small musical floor or grows past the pool.

/// The fewest voices Auto ever leaves: enough for a chord or a scanning row.
pub(super) const AUTO_VOICE_FLOOR: usize = 8;
/// How far under the start load the load has to sit before the budget grows again, so the
/// budget does not swing between cutting and growing at a steady load.
pub(super) const AUTO_RECOVERY_MARGIN: f32 = 0.08;
/// How long a cut waits before cutting again on a load that is no longer rising, and before
/// growing, in seconds: the block load shows a cut at once, but the routing-tree workers' 250 ms
/// load average needs this long to.
const CUT_HOLD_SECONDS: f32 = 0.5;
/// How long the budget waits between growth steps, in seconds.
const GROWTH_HOLD_SECONDS: f32 = 0.25;
/// Each growth step adds a sixteenth of the budget, at least one voice.
const GROWTH_STEP_DIVISOR: usize = 16;
/// A miss cuts to seven eighths of the voices sounding, at least this many voices fewer.
const MISS_CUT_NUMERATOR: usize = 7;
const MISS_CUT_DENOMINATOR: usize = 8;
const MISS_CUT_MIN_STEP: usize = 2;
/// Only a miss whose settled load is at most this far under the start load teaches; one further
/// under comes from something other than the voices, so it cuts but leaves the start load.
const MISS_TEACH_RANGE: f32 = 0.15;
/// A miss lowers the start load to this far under the settled load it came at, the whole first
/// moment of misses since the learned start was forgotten only this far under the higher of its
/// settled load and the mode's start...
const MISS_START_MARGIN: f32 = 0.06;
/// ...but never under this.
const MIN_LEARNED_START: f32 = 0.40;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct AutoVoiceBudget {
    budget: usize,
    pool: usize,
    /// The sample clock before which the budget neither grows nor cuts on a falling load.
    cut_hold_until: u64,
    /// The sample clock before which the budget does not grow another step.
    growth_hold_until: u64,
    /// The load the last cut answered; a load past it is still rising, so it cuts again at once.
    cut_load: f32,
    /// The voices sounding when the load first went over: a load still rising toward what they
    /// cost cuts from them, not from the voices already cut, which would cut twice.
    cut_voices: usize,
    /// The start load a miss taught, under the mode's own; None until a miss.
    learned_start: Option<f32>,
    /// The patch load the learned start load belongs to.
    patch_load: u64,
    /// The sample clock before which another miss teaches but does not cut again.
    miss_hold_until: u64,
    /// The sample clock before which a miss still belongs to the first moment of misses since
    /// the learned start was forgotten; each miss in it extends it.
    first_moment_until: u64,
    /// How often it forgot what it learned: at each new patch load and each CPU Guard change.
    restarts: u64,
}

/// One block's reading: the load, which already counts this block's own, the settled load the
/// budget grows back by, the start load of the mode, the voices sounding, and the engine's
/// sample clock, counting the blocks skipped while idle, and rate.
#[derive(Clone, Copy, Debug)]
pub(super) struct AutoBudgetReading {
    pub(super) load: f32,
    pub(super) settled_load: f32,
    pub(super) start: f32,
    pub(super) sounding: usize,
    pub(super) clock: u64,
    pub(super) sample_rate: u32,
}

impl AutoVoiceBudget {
    pub(super) fn new(pool: usize) -> Self {
        Self {
            budget: pool,
            pool,
            cut_hold_until: 0,
            growth_hold_until: 0,
            cut_load: 0.0,
            cut_voices: 0,
            learned_start: None,
            patch_load: 0,
            miss_hold_until: 0,
            first_moment_until: 0,
            restarts: 0,
        }
    }

    /// A CPU Guard change: the whole pool and the mode's own start load again, still on the
    /// same patch load, so the next edit of this patch keeps what Auto learns after it.
    pub(super) fn restart(&mut self) {
        *self = Self {
            patch_load: self.patch_load,
            restarts: self.restarts + 1,
            ..Self::new(self.pool)
        };
    }

    pub(super) fn restarts(&self) -> u64 {
        self.restarts
    }

    pub(super) fn budget(&self) -> usize {
        self.budget
    }

    /// Follows one block's load: above the start load it cuts to `voices × start / load`, the
    /// voices being those sounding when the load went over; with the settled load under the
    /// start load less the margin it grows by a sixteenth; in between it holds. A growth step
    /// only holds back the next growth step, so an overload right after one cuts from the
    /// voices sounding then.
    pub(super) fn update(&mut self, reading: AutoBudgetReading) {
        let AutoBudgetReading {
            load,
            settled_load,
            start,
            sounding,
            clock,
            sample_rate,
        } = reading;
        let start = self
            .learned_start
            .map_or(start, |learned| learned.min(start));
        let cut_held = clock < self.cut_hold_until;
        if load > start {
            if !cut_held {
                self.cut_voices = sounding;
            } else if load <= self.cut_load {
                return;
            }
            let target = ((self.cut_voices as f32) * start / load).floor() as usize;
            let target = target.clamp(AUTO_VOICE_FLOOR.min(self.pool), self.pool);
            if target < self.budget {
                self.budget = target;
                self.cut_load = load;
                self.cut_hold_until = clock + seconds_to_frames(CUT_HOLD_SECONDS, sample_rate);
            }
            return;
        }
        self.cut_load = 0.0;
        if cut_held
            || clock < self.growth_hold_until
            || settled_load >= start - AUTO_RECOVERY_MARGIN
            || self.budget >= self.pool
        {
            return;
        }
        let step = (self.budget / GROWTH_STEP_DIVISOR).max(1);
        self.budget = (self.budget + step).min(self.pool);
        self.growth_hold_until = clock + seconds_to_frames(GROWTH_HOLD_SECONDS, sample_rate);
    }

    /// A patch load may carry another load: a full config from a new one makes Auto start from
    /// the mode's start load again and learn anew from the next miss, while a full config
    /// from editing the same patch keeps what it learned.
    pub(super) fn follow_patch_load(&mut self, patch_load: u64) {
        if self.patch_load != patch_load {
            self.patch_load = patch_load;
            self.learned_start = None;
            self.first_moment_until = 0;
            self.restarts += 1;
        }
    }

    /// An underrun or a missed quantum: the budget cuts to seven eighths of the voices sounding.
    /// A miss with its settled load near the start load shows the load this patch carries is
    /// lower than the start load, so the start load drops under it and stays; one far under the
    /// start load leaves the start load alone. The first teaching miss since the learned start was
    /// forgotten, and any within the cut hold of the one before it, lower it by the margin at
    /// most, so one stray miss or one long stall costs little; only a later one lowers it to under
    /// its own load. A miss within the cut hold of the last miss only teaches, so a run of misses
    /// in one moment does not cut many times over.
    pub(super) fn note_miss(&mut self, reading: AutoBudgetReading) {
        let AutoBudgetReading {
            load,
            settled_load,
            start,
            sounding,
            clock,
            sample_rate,
        } = reading;
        let hold = seconds_to_frames(CUT_HOLD_SECONDS, sample_rate);
        let in_first_moment = clock < self.first_moment_until;
        if in_first_moment {
            self.first_moment_until = clock + hold;
        }
        if settled_load >= start - MISS_TEACH_RANGE {
            let first_moment = self.learned_start.is_none() || in_first_moment;
            if self.learned_start.is_none() {
                self.first_moment_until = clock + hold;
            }
            let taught_load = if first_moment {
                settled_load.max(start)
            } else {
                settled_load
            };
            let lowered = (taught_load - MISS_START_MARGIN)
                .min(start)
                .max(MIN_LEARNED_START.min(start));
            self.learned_start = Some(
                self.learned_start
                    .map_or(lowered, |learned| learned.min(lowered)),
            );
        }
        if clock < self.miss_hold_until {
            return;
        }
        self.miss_hold_until = clock + hold;
        let target = (sounding * MISS_CUT_NUMERATOR / MISS_CUT_DENOMINATOR)
            .min(sounding.saturating_sub(MISS_CUT_MIN_STEP))
            .clamp(AUTO_VOICE_FLOOR.min(self.pool), self.pool);
        if target < self.budget {
            self.budget = target;
        }
        self.cut_voices = sounding;
        self.cut_load = self.cut_load.max(load);
        self.cut_hold_until = clock + hold;
    }
}

fn seconds_to_frames(seconds: f32, sample_rate: u32) -> u64 {
    (seconds * sample_rate as f32) as u64
}
