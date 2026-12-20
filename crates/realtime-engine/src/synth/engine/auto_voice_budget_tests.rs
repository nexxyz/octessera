//! Auto Polyphony's budget against synthetic loads: one reading per block, as the engine feeds it.

use super::auto_voice_budget::{
    AutoBudgetReading, AutoVoiceBudget, AUTO_RECOVERY_MARGIN, AUTO_VOICE_FLOOR,
};

const POOL: usize = 256;
const RATE: u32 = 44_100;
const BLOCK: u64 = 128;
const START: f32 = 0.70;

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

    fn block(&mut self, load: f32, sounding: usize) -> usize {
        self.clock += BLOCK;
        self.budget.update(AutoBudgetReading {
            load,
            start: START,
            sounding,
            clock: self.clock,
            sample_rate: RATE,
        });
        self.budget.budget()
    }

    fn blocks_for(seconds: f32) -> usize {
        (seconds * RATE as f32 / BLOCK as f32).ceil() as usize
    }
}

#[test]
fn an_idle_device_keeps_the_whole_pool() {
    let mut run = Run::new();
    for _ in 0..1000 {
        assert_eq!(run.block(0.2, 40), POOL);
    }
}

#[test]
fn an_overload_cuts_below_the_sounding_voices_in_the_first_block() {
    let mut run = Run::new();
    assert_eq!(run.block(1.0, 100), 70);
    let mut run = Run::new();
    assert_eq!(run.block(1.4, 100), 50);
}

#[test]
fn a_load_at_the_start_load_cuts_nothing() {
    let mut run = Run::new();
    assert_eq!(run.block(START, 120), POOL);
}

#[test]
fn a_rising_load_keeps_cutting_from_the_voices_that_went_over() {
    let mut run = Run::new();
    let mut sounding = 120;
    let mut previous = POOL;
    for load in [0.75, 0.8, 0.9, 1.0, 1.1] {
        let budget = run.block(load, sounding);
        assert!(budget < previous, "load {load}: {budget} after {previous}");
        assert_eq!(budget, (120.0 * START / load).floor() as usize);
        previous = budget;
        sounding = budget;
    }
    assert_eq!(run.block(1.1, sounding), previous);
}

#[test]
fn a_falling_load_waits_for_the_cut_to_show_before_cutting_again() {
    let mut run = Run::new();
    assert_eq!(run.block(1.0, 100), 70);
    for _ in 0..Run::blocks_for(0.45) {
        assert_eq!(run.block(0.9, 70), 70);
    }
    for _ in 0..Run::blocks_for(0.1) {
        run.block(0.9, 70);
    }
    assert_eq!(run.budget.budget(), 54);
}

#[test]
fn the_budget_never_drops_below_the_floor() {
    let mut run = Run::new();
    for _ in 0..10_000 {
        run.block(2.0, 3);
    }
    assert_eq!(run.budget.budget(), AUTO_VOICE_FLOOR);
}

#[test]
fn a_steady_load_in_the_hysteresis_band_holds_the_budget() {
    let mut run = Run::new();
    run.block(1.0, 100);
    for _ in 0..Run::blocks_for(5.0) {
        assert_eq!(run.block(START - AUTO_RECOVERY_MARGIN / 2.0, 70), 70);
    }
}

#[test]
fn a_light_load_grows_the_budget_back_gradually_to_the_pool() {
    let mut run = Run::new();
    run.block(1.0, 100);
    for _ in 0..Run::blocks_for(0.5) {
        run.block(START - AUTO_RECOVERY_MARGIN - 0.01, 70);
    }
    let first_steps = run.budget.budget();
    assert!((70..=80).contains(&first_steps), "{first_steps}");
    let mut previous = first_steps;
    for _ in 0..Run::blocks_for(30.0) {
        let budget = run.block(0.3, 40);
        assert!(budget >= previous && budget - previous <= previous / 16 + 1);
        previous = budget;
    }
    assert_eq!(previous, POOL);
}

#[test]
fn a_steady_overload_settles_without_swinging() {
    // Each voice costs 1 % of a block, so the device carries 70 voices at the start load.
    let mut run = Run::new();
    let mut load: f32 = 0.0;
    let mut budgets = Vec::new();
    for _ in 0..Run::blocks_for(20.0) {
        let sounding = 150.min(run.budget.budget());
        load = 0.9 * load + 0.1 * (sounding as f32 * 0.01);
        budgets.push(run.block(load, sounding));
    }
    let settled = &budgets[budgets.len() / 2..];
    let low = *settled.iter().min().unwrap();
    let high = *settled.iter().max().unwrap();
    assert!(low >= 60 && high <= 70, "{low}..{high}");
    assert!(high - low <= 4, "{low}..{high}");
}
