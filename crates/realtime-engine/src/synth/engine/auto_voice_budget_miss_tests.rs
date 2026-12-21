//! Auto Polyphony's answer to an underrun or a missed quantum: a cut at once at any load, and,
//! for a miss near the start load, a start load lowered to just under the load of the miss that
//! creeps back while it stays clean, up to just under the lowest such miss.

use super::auto_voice_budget::{AutoBudgetReading, AutoVoiceBudget, AUTO_VOICE_FLOOR};

const POOL: usize = 256;
const RATE: u32 = 48_000;
const BLOCK: u64 = 128;
const START: f32 = 0.64;

struct Run {
    budget: AutoVoiceBudget,
    clock: u64,
}

impl Run {
    fn new() -> Self {
        Self {
            budget: AutoVoiceBudget::new(POOL),
            clock: 0,
        }
    }

    fn reading(&self, load: f32, sounding: usize) -> AutoBudgetReading {
        AutoBudgetReading {
            load,
            settled_load: load,
            start: START,
            sounding,
            clock: self.clock,
            sample_rate: RATE,
        }
    }

    fn block(&mut self, load: f32, sounding: usize) -> usize {
        self.clock += BLOCK;
        self.budget.update(self.reading(load, sounding));
        self.budget.budget()
    }

    fn miss(&mut self, load: f32, sounding: usize) -> usize {
        self.budget.note_miss(self.reading(load, sounding));
        self.budget.budget()
    }

    fn blocks(&mut self, seconds: f32, load: f32, sounding: usize) -> usize {
        let blocks = (seconds * RATE as f32 / BLOCK as f32).ceil() as usize;
        for _ in 0..blocks {
            self.block(load, sounding);
        }
        self.budget.budget()
    }
}

#[test]
fn a_miss_under_the_start_load_cuts_to_seven_eighths_of_the_voices_sounding() {
    let mut run = Run::new();
    assert_eq!(run.blocks(1.0, 0.61, 64), POOL);
    assert_eq!(run.miss(0.61, 64), 56);
    let mut run = Run::new();
    assert_eq!(run.miss(0.3, 12), 10, "at least two voices");
    let mut run = Run::new();
    assert_eq!(run.miss(0.3, 9), AUTO_VOICE_FLOOR, "never under the floor");
}

#[test]
fn the_learned_start_load_holds_where_the_mode_start_would_not_cut() {
    let mut run = Run::new();
    run.miss(0.61, 64);
    assert_eq!(run.blocks(0.6, 0.55, 56), 56, "0.55 is under 0.61 - 0.04");
    assert_eq!(
        run.block(0.60, 56),
        53,
        "56 x 0.57 / 0.60, under the mode's 0.64"
    );
}

#[test]
fn misses_in_one_moment_cut_once_and_later_misses_cut_again() {
    let mut run = Run::new();
    assert_eq!(run.miss(0.61, 64), 56);
    assert_eq!(run.miss(0.61, 56), 56);
    run.blocks(0.6, 0.5, 56);
    assert_eq!(run.miss(0.55, 56), 49);
    assert_eq!(
        run.block(0.53, 49),
        49,
        "the later miss lowered the start to 0.51"
    );
    run.blocks(0.6, 0.48, 49);
    assert_eq!(run.block(0.52, 49), 48);
}

#[test]
fn a_miss_far_under_the_start_load_cuts_once_but_teaches_nothing() {
    let mut run = Run::new();
    assert_eq!(run.miss(0.48, 40), 35, "0.48 is over 0.15 under 0.64");
    run.blocks(0.6, 0.3, 35);
    let budget = run.blocks(2.0, 0.3, 35);
    assert_eq!(run.block(0.63, budget), budget, "still the mode's 0.64");
    let mut run = Run::new();
    run.miss(0.49, 40);
    run.blocks(0.6, 0.3, 35);
    let budget = run.blocks(2.0, 0.3, 35);
    assert!(run.block(0.47, budget) < budget, "0.49 taught 0.45");
}

#[test]
fn a_very_low_learned_start_load_stops_at_the_floor() {
    let mut run = Run::new();
    run.budget.note_miss(AutoBudgetReading {
        start: 0.52,
        ..run.reading(0.38, 40)
    });
    for _ in 0..300 {
        run.clock += BLOCK;
        run.budget.update(AutoBudgetReading {
            start: 0.52,
            ..run.reading(0.39, 35)
        });
    }
    run.clock += BLOCK;
    run.budget.update(AutoBudgetReading {
        start: 0.52,
        ..run.reading(0.42, 35)
    });
    assert!(run.budget.budget() < 35, "the start load stopped at 0.40");
}

#[test]
fn the_start_load_creeps_back_a_hundredth_per_ten_clean_seconds() {
    let mut run = Run::new();
    run.miss(0.61, 64);
    run.blocks(10.1, 0.3, 56);
    let budget = run.budget.budget();
    assert_eq!(
        run.block(0.575, budget),
        budget,
        "0.58 after ten clean seconds"
    );
    let mut run = Run::new();
    run.miss(0.70, 64);
    run.blocks(70.0, 0.3, 56);
    let budget = run.budget.budget();
    assert_eq!(run.block(0.635, budget), budget, "back at the mode's 0.64");
    assert!(run.block(0.66, budget) < budget);
}

#[test]
fn the_start_load_creeps_back_only_to_just_under_the_lowest_miss_that_taught() {
    let mut run = Run::new();
    run.miss(0.52, 64);
    run.blocks(0.6, 0.3, 56);
    run.miss(0.55, 56);
    let budget = run.blocks(300.0, 0.3, 49);
    assert_eq!(run.block(0.495, budget), budget, "0.50, under 0.52");
    assert!(
        run.block(0.51, budget) < budget,
        "five minutes clean still stops at 0.50, not the mode's 0.64"
    );
}

#[test]
fn a_new_patch_load_forgets_the_learned_start_load_and_the_same_one_keeps_it() {
    let mut run = Run::new();
    run.miss(0.52, 64);
    run.budget.follow_patch_load(0);
    let budget = run.blocks(300.0, 0.3, 56);
    assert!(
        run.block(0.51, budget) < budget,
        "the same patch keeps 0.50"
    );
    let mut run = Run::new();
    run.miss(0.52, 64);
    run.budget.follow_patch_load(1);
    let budget = run.blocks(0.6, 0.3, 56);
    assert_eq!(
        run.block(0.63, budget),
        budget,
        "a new patch: the mode's 0.64"
    );
}
