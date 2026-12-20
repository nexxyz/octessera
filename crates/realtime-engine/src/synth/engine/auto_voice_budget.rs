//! Auto Polyphony's device budget: how many voices may sound at the measured load. Above the
//! mode's start load, read from the current block so a burst is cut at once, it drops below the
//! sounding voices in proportion to the overload, so the render gets back under the start load
//! within a few blocks; once the settled load sits under it, less a hysteresis margin, it grows
//! back gradually. It never drops below a small musical floor or grows past the pool.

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
}

fn seconds_to_frames(seconds: f32, sample_rate: u32) -> u64 {
    (seconds * sample_rate as f32) as u64
}
