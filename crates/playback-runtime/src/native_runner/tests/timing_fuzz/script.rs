//! Random scripts: bursts of timing actions, several of them within a bar, on a few layers, between
//! runs of pulses one by one and in batches.

use super::act::{Act, By, Edit, LENGTHS, TILE_LENGTHS, WORLDS};
use super::pairs::actions;
use super::*;

pub(super) struct Rng(u64);

impl Rng {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    pub(super) fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % bound as u64) as usize
    }

    pub(super) fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

/// The layer no script touches by itself.
pub(super) const UNTOUCHED: usize = LAYER_COUNT - 1;

pub(super) fn random_script(seed: u64) -> Vec<Act> {
    let mut rng = Rng::new(seed);
    let mut script = vec![Act::PlayKey];
    if rng.chance(40) {
        script.insert(0, swing(&mut rng));
    }
    for _ in 0..45 {
        if rng.chance(30) {
            // Many on one layer within a beat.
            let acts = actions(rng.below(UNTOUCHED));
            for _ in 0..4 + rng.below(5) {
                script.push(rng.pick(&acts));
                script.push(Act::Pulses(1 + rng.below(4) as u32));
            }
        }
        // Most bursts meet on one or two layers.
        let layers = [rng.below(UNTOUCHED), rng.below(UNTOUCHED)];
        for _ in 0..1 + rng.below(5) {
            let act = random_act(&mut rng, layers);
            script.push(act);
            // Round to the Scan Dir that plays, which takes the press back.
            if matches!(act, Act::DirTile(..)) && rng.chance(40) {
                script.extend([act; 2]);
            }
            if rng.chance(50) {
                let few = 1 + rng.below(14);
                pulses(&mut rng, &mut script, few);
            }
        }
        let many = 1 + rng.below(110);
        pulses(&mut rng, &mut script, many);
        if rng.chance(8) {
            script.push(transport_act(&mut rng));
            script.push(random_act(&mut rng, layers));
            script.push(Act::PlayKey);
        }
        if rng.chance(5) {
            // Sync goes back to internal while Play waits for a clock.
            script.extend([Act::Stop, Act::Sync(true), Act::PlayKey]);
            script.push(random_act(&mut rng, layers));
            script.push(Act::Sync(false));
            script.push(random_act(&mut rng, layers));
            pulses(&mut rng, &mut script, 30);
            script.push(Act::Sync(rng.chance(50)));
        }
    }
    script
}

fn pulses(rng: &mut Rng, script: &mut Vec<Act>, mut left: usize) {
    while left > 0 {
        let batch = match rng.below(20) {
            0..=1 => 2 + rng.below(23),
            2 if rng.chance(20) => 26 + rng.below(80),
            _ => 1,
        };
        let batch = batch.min(left);
        script.push(Act::Pulses(batch as u32));
        left -= batch;
    }
}

fn swing(rng: &mut Rng) -> Act {
    Act::Swing(1 + rng.below(7) as u8, 1 + rng.below(7) as u8)
}

fn transport_act(rng: &mut Rng) -> Act {
    let acts = [
        Act::PlayKey,
        Act::PlayKey,
        Act::Stop,
        Act::LoadPatch,
        Act::MidiStart,
        Act::MidiContinue,
        Act::MidiStop,
        Act::SingleStep,
        Act::Resync,
        Act::Sync(false),
        Act::Sync(true),
    ];
    rng.pick(&acts)
}

pub(super) fn random_edit(rng: &mut Rng) -> Edit {
    match rng.below(8) {
        0 => Edit::On(rng.chance(60)),
        1 => Edit::Columns(rng.chance(50)),
        2 | 3 => Edit::Unit(rng.pick(&LENGTHS)),
        4 | 5 => Edit::Dir(rng.pick(&ScanDirection::ALL)),
        6 => Edit::Sections(rng.pick(&[1, 2, 4, 8])),
        _ => Edit::Repeat(rng.chance(50)),
    }
}

fn random_act(rng: &mut Rng, layers: [usize; 2]) -> Act {
    let layer = rng.pick(&layers);
    let all = rng.chance(10);
    let by = match all {
        true => By::All,
        false => rng.pick(&[By::Tile, By::Tile, By::Aux, By::Fader]),
    };
    match rng.below(46) {
        40..=42 => page_act(rng, layer),
        43..=45 => Act::Launch(layer, rng.pick(&LaunchAction::ALL), by),
        0..=3 => Act::Rate(layer, rng.pick(&LENGTHS)),
        4..=13 => Act::Scan(layer, random_edit(rng)),
        14..=16 => Act::LaunchAt(rng.pick(&LaunchAt::ALL)),
        17..=24 => Act::Launch(layer, rng.pick(&LaunchAction::ALL), by),
        25..=27 => Act::DirTile(layer, rng.chance(50), all),
        28..=29 => Act::RateTile(layer, rng.pick(&TILE_LENGTHS), rng.chance(50)),
        30..=31 => Act::Pick(layer, rng.pick(&WORLDS)),
        32 => Act::Restart(layer),
        33..=35 => setting(rng, layer),
        36 => swing(rng),
        37 => Act::Bpm(40 + rng.below(201) as i32),
        38 => Act::Select(layer),
        _ => transport_act(rng),
    }
}

/// On a layer without pages this does nothing.
fn page_act(rng: &mut Rng, layer: usize) -> Act {
    match rng.below(3) {
        0 => Act::Prepare(layer, rng.chance(50)),
        1 => Act::Setting(layer, "pageX", 1 + rng.below(4) as i32),
        _ => Act::Setting(layer, "pageY", 1 + rng.below(4) as i32),
    }
}

fn setting(rng: &mut Rng, layer: usize) -> Act {
    let (key, value) = match rng.below(10) {
        // A pattern's world starts over for this one, and counts on.
        9 => ("pattern", 1 + rng.below(40)),
        0 | 1 => ("lengthSteps", 1 + rng.below(64)),
        2 => ("autoDropInterval", rng.below(21)),
        3 => ("cycleLength", 4 + rng.below(29)),
        4 => ("pagesX", 1 + rng.below(4)),
        5 => ("pagesY", 1 + rng.below(4)),
        6 => ("pageX", 1 + rng.below(4)),
        7 => ("pageY", 1 + rng.below(4)),
        _ => ("advanceSteps", rng.below(12)),
    };
    Act::Setting(layer, key, value as i32)
}
