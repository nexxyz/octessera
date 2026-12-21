//! CPU Guard Auto's answer to an underrun or a missed quantum: a cut at once at any load, and,
//! for a miss near the start load, a start load lowered that stays until a new patch load: by
//! the margin at most for the first, under its own load for a later one.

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
    assert_eq!(run.blocks(0.6, 0.53, 56), 56, "0.53 is under 0.64 - 0.06");
    assert_eq!(
        run.block(0.60, 56),
        54,
        "56 x 0.58 / 0.60, under the mode's 0.64"
    );
}

#[test]
fn misses_in_one_moment_cut_once_and_later_misses_cut_again() {
    let mut run = Run::new();
    assert_eq!(run.miss(0.61, 64), 56);
    assert_eq!(run.miss(0.61, 56), 56);
    run.blocks(0.6, 0.5, 56);
    assert_eq!(run.miss(0.55, 56), 49);
    assert_eq!(run.block(0.53, 49), 49, "under the load the miss cut at");
    run.blocks(0.6, 0.46, 49);
    assert_eq!(
        run.block(0.52, 49),
        46,
        "49 x 0.49 / 0.52: the later miss lowered the start to 0.49"
    );
}

#[test]
fn a_miss_far_under_the_start_load_cuts_once_but_teaches_nothing() {
    let mut run = Run::new();
    assert_eq!(run.miss(0.47, 40), 35, "0.47 is over 0.15 under 0.64");
    run.blocks(0.6, 0.3, 35);
    let budget = run.blocks(2.0, 0.3, 35);
    assert_eq!(run.block(0.63, budget), budget, "still the mode's 0.64");
    let mut run = Run::new();
    run.miss(0.51, 40);
    run.blocks(0.6, 0.3, 35);
    let budget = run.blocks(2.0, 0.3, 35);
    assert!(run.block(0.60, budget) < budget, "0.51 taught 0.58");
}

#[test]
fn a_very_low_learned_start_load_stops_at_the_floor() {
    let mut run = Run::new();
    let low_start = |run: &Run, load: f32, sounding: usize| AutoBudgetReading {
        start: 0.52,
        ..run.reading(load, sounding)
    };
    for _ in 0..2 {
        run.budget.note_miss(low_start(&run, 0.39, 40));
        run.clock += 300 * BLOCK;
    }
    let budget = run.budget.budget();
    run.budget.update(low_start(&run, 0.39, budget));
    assert_eq!(run.budget.budget(), budget, "0.39 is under the 0.40 floor");
    run.clock += BLOCK;
    run.budget.update(low_start(&run, 0.42, budget));
    assert!(run.budget.budget() < budget, "0.42 is over the 0.40 floor");
}

#[test]
fn the_learned_start_load_stays_through_minutes_of_clean_sound() {
    let mut run = Run::new();
    run.miss(0.61, 64);
    let budget = run.blocks(300.0, 0.3, 56);
    assert_eq!(budget, POOL, "a light load still grows back to the pool");
    assert_eq!(run.block(0.57, budget), budget, "under the learned 0.58");
    assert!(
        run.block(0.61, budget) < budget,
        "five minutes clean still works to 0.58, not the mode's 0.64"
    );
}

#[test]
fn only_a_lower_miss_lowers_the_learned_start_load_again() {
    let mut run = Run::new();
    run.miss(0.61, 64);
    run.blocks(0.6, 0.3, 56);
    run.miss(0.52, 56);
    run.blocks(0.6, 0.3, 49);
    run.miss(0.58, 49);
    let budget = run.blocks(300.0, 0.3, 49);
    assert_eq!(run.block(0.44, budget), budget, "0.46 from the lower miss");
    assert!(
        run.block(0.49, budget) < budget,
        "the higher miss kept 0.46"
    );
}

#[test]
fn a_new_patch_load_forgets_the_learned_start_load_and_the_same_one_keeps_it() {
    let mut run = Run::new();
    run.miss(0.52, 64);
    run.budget.follow_patch_load(0);
    let budget = run.blocks(300.0, 0.3, 56);
    assert!(
        run.block(0.61, budget) < budget,
        "the same patch keeps 0.58"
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

#[test]
fn a_cpu_guard_restart_keeps_the_patch_load() {
    let mut run = Run::new();
    run.budget.follow_patch_load(3);
    run.budget.restart();
    run.miss(0.52, 64);
    run.budget.follow_patch_load(3);
    let budget = run.blocks(0.6, 0.3, 56);
    assert!(run.block(0.61, budget) < budget, "the edit keeps 0.58");
}

#[test]
fn a_single_stray_miss_lowers_the_start_load_by_the_margin_at_most() {
    let mut run = Run::new();
    run.miss(0.50, 64);
    run.miss(0.50, 56);
    let budget = run.blocks(300.0, 0.3, 56);
    assert_eq!(
        run.block(0.57, budget),
        budget,
        "one moment of misses at 0.50 teaches 0.58, not 0.44"
    );
    run.blocks(0.6, 0.3, budget);
    run.miss(0.50, 64);
    let budget = run.blocks(300.0, 0.3, 56);
    assert_eq!(run.block(0.43, budget), budget, "under the later 0.44");
    assert!(
        run.block(0.46, budget) < budget,
        "a later miss at 0.50 teaches 0.44"
    );
}

#[test]
fn a_miss_inside_a_later_miss_hold_teaches_under_its_own_load() {
    let mut run = Run::new();
    run.miss(0.61, 64);
    run.blocks(0.6, 0.3, 56);
    run.miss(0.60, 56);
    run.blocks(0.2, 0.3, 49);
    run.miss(0.50, 49);
    let budget = run.blocks(300.0, 0.3, 49);
    assert_eq!(run.block(0.43, budget), budget, "under 0.50 - 0.06");
    assert!(
        run.block(0.46, budget) < budget,
        "the third miss taught 0.44, not the second miss's 0.54"
    );
}

#[test]
fn a_long_stall_of_misses_lowers_the_start_load_by_the_margin_at_most() {
    let mut run = Run::new();
    run.miss(0.50, 64);
    for _ in 0..4 {
        run.blocks(0.3, 0.3, 56);
        run.miss(0.50, 56);
    }
    let budget = run.blocks(300.0, 0.3, 56);
    assert_eq!(
        run.block(0.57, budget),
        budget,
        "misses 0.3 s apart over 1.2 s are one moment: 0.58, not 0.44"
    );
    assert!(run.block(0.61, budget) < budget, "but still under 0.64");
}
