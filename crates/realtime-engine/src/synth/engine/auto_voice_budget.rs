//! Auto Polyphony's device budget: how many voices may sound at the measured load. Above the
//! start load, read from the lower of the last two blocks so a burst is cut within two blocks,
//! it drops below the sounding voices in proportion to the overload, so the render gets back
//! under the start load within a few blocks; once the settled load sits under it, less a
//! hysteresis margin, it grows back gradually. An underrun or a missed quantum is an overload
//! at any load: it cuts at once and lowers the start load to just under the load it came at,
//! which then creeps back while the sound stays clean. It never drops below a small musical
//! floor or grows past the pool.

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
/// A miss lowers the start load to this far under the settled load it came at...
const MISS_START_MARGIN: f32 = 0.04;
/// ...but never under this.
const MIN_LEARNED_START: f32 = 0.40;
/// The lowered start load creeps back by this step...
const START_CREEP_STEP: f32 = 0.01;
/// ...after each this many seconds without a miss.
const START_CREEP_SECONDS: f32 = 10.0;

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
    /// The sample clock at which the learned start load creeps back one step.
    creep_at: u64,
    /// The sample clock before which another miss teaches but does not cut again.
    miss_hold_until: u64,
}

/// One block's reading: the load, which already counts this block's own, the settled load the
/// budget grows back by, the start load of the mode, the voices sounding, and the engine's
/// sample clock and rate.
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
            creep_at: 0,
            miss_hold_until: 0,
        }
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
        let start = self.creep_start(start, clock, sample_rate);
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

    /// The start load Auto works to: the mode's, or lower after a miss, creeping back one step
    /// per clean stretch until it is the mode's again.
    fn creep_start(&mut self, start: f32, clock: u64, sample_rate: u32) -> f32 {
        let Some(learned) = self.learned_start else {
            return start;
        };
        if clock < self.creep_at {
            return learned.min(start);
        }
        let crept = learned + START_CREEP_STEP;
        self.creep_at = clock + seconds_to_frames(START_CREEP_SECONDS, sample_rate);
        self.learned_start = (crept < start).then_some(crept);
        crept.min(start)
    }

    /// A new patch or a rebuilt sound may carry more: Auto starts from the mode's start load
    /// again and learns anew from the next miss.
    pub(super) fn forget_learned_start(&mut self) {
        self.learned_start = None;
    }

    /// An underrun or a missed quantum: the load this patch carries is lower than the start
    /// load, so the start load drops to just under the settled load of the miss, and the budget
    /// cuts to seven eighths of the voices sounding. A miss within the cut hold of the last miss
    /// only teaches, so a run of misses in one moment does not cut many times over.
    pub(super) fn note_miss(&mut self, reading: AutoBudgetReading) {
        let AutoBudgetReading {
            load,
            settled_load,
            start,
            sounding,
            clock,
            sample_rate,
        } = reading;
        let lowered = (settled_load - MISS_START_MARGIN)
            .min(start)
            .max(MIN_LEARNED_START.min(start));
        self.learned_start = Some(
            self.learned_start
                .map_or(lowered, |learned| learned.min(lowered)),
        );
        self.creep_at = clock + seconds_to_frames(START_CREEP_SECONDS, sample_rate);
        if clock < self.miss_hold_until {
            return;
        }
        let hold = seconds_to_frames(CUT_HOLD_SECONDS, sample_rate);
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
