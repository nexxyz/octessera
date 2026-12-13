use super::PatternBehaviorState;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};

const MAX_EXTRA_HITS: usize = 5;
const POLYRHYTHM_LENGTHS: [usize; GRID_HEIGHT] = [5, 7, 8, 9, 11, 12, 13, 15];

pub(super) fn tile_active(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    match state.kind.as_str() {
        "weave" => diagonal_lanes(state, x, y, 2) || crossing_lanes(state, x, y),
        "polyrhythm" => polyrhythm_lanes(state, x, y),
        "breaks" => breaks_lanes(state, x, y),
        "fills" => fills_lanes(state, x, y),
        "clave" => clave_lanes(state, x, y),
        "groove" => groove_lanes(state, x, y),
        "euclid" => euclid_lanes(state, x, y),
        "ostinato" => diagonal_lanes(state, x, y, 3),
        "motif" => motif_lanes(state, x, y),
        "canon" => canon_lanes(state, x, y),
        "chords" => chord_lanes(state, x, y),
        "contour" => contour_lanes(state, x, y),
        "cadence" => cadence_lanes(state, x, y),
        "phrase" => phrase_lanes(state, x, y),
        _ => false,
    }
}

/// Where tile (x, y) sits in its lane on the current page: the lane step its column plays, counted
/// within the lane's repeat. Lanes that run on across pages count their steps; the others scroll
/// by page, a page turn moving each column's step one column left (two for Chords' pairs).
pub(super) fn lane_position(state: &PatternBehaviorState, x: usize, y: usize) -> u8 {
    let page = (state.phase / state.cycle_length as u64) as usize;
    let cycle = state.cycle_length as usize;
    let (column, length) = match state.kind.as_str() {
        "polyrhythm" => (lane_step(state, x), POLYRHYTHM_LENGTHS[y]),
        "euclid" => (lane_step(state, x), 8 + y),
        "canon" => (lane_step(state, x), 32),
        "weave" => (x * 2 + page, cycle),
        "ostinato" => (x * 3 + page, cycle),
        "chords" => (x + page * 2, 16),
        "motif" => (x + page, 8),
        "contour" => (x + page, 14),
        "cadence" => (x + page, 16),
        "phrase" => (x + page, 24),
        "fills" => (x + page, 32),
        _ => (x + page, cycle.max(8)),
    };
    (column % length) as u8
}

fn diagonal_lanes(state: &PatternBehaviorState, x: usize, y: usize, stride: u64) -> bool {
    let cycle = state.cycle_length as u64;
    let page = state.phase / cycle.max(1);
    let head = (x as u64 * stride + y as u64 * 2 + page + state.seed as u64) % cycle;
    head < density_hits(state, cycle) || generic_accent(state, x, y)
}

fn crossing_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let drift = (state.phase / 8) as usize;
    (x * 2 + y * 3 + drift + state.seed as usize).is_multiple_of(5)
}

fn polyrhythm_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let length = POLYRHYTHM_LENGTHS[y];
    (lane_step(state, x) + state.seed as usize + y * 2) % length < lane_hits(state, length, y)
}

fn breaks_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let page = (state.phase / state.cycle_length as u64) as usize;
    let span = state.cycle_length.max(8) as usize;
    let step = ((x + page + state.seed as usize) % span) * 16 / span;
    let ghost_rows = density_lanes(state);
    matches!(
        (y, step % 16),
        (0, 0 | 7 | 10) | (2, 4 | 12) | (4, 2 | 6 | 14)
    ) || (y >= GRID_HEIGHT - ghost_rows
        && hash(state.seed, x, y, state.phase / 8) % 100 < state.variation_pct as u32 / 3)
}

fn fills_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let phrase = (x as u64 + state.phase / state.cycle_length as u64) % 32;
    let fill = phrase >= 24
        || hash(state.seed, x, y, state.phase / 12) % 100 < state.variation_pct as u32 / 5;
    (fill && (x + y * 2 + state.seed as usize).is_multiple_of(3))
        || (!fill && groove_lanes(state, x, y))
}

fn clave_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    const CELL: [usize; 5] = [0, 3, 6, 10, 12];
    let page = (state.phase / state.cycle_length as u64) as usize;
    let span = state.cycle_length.max(8) as usize;
    let shifted =
        y >= 1 && hash(state.seed, 0, y, page as u64) % 100 < u32::from(state.variation_pct);
    let variation_shift = if shifted {
        (state.seed as usize + y) % 3 + 1
    } else {
        0
    };
    let step = (x + y % 2 + page + variation_shift + state.seed as usize) % span;
    let clave_step = (step * 16 / span) % 16;
    let lanes = 3 + fractional_count(
        state,
        usize::from(state.density_pct) * 25 / 4,
        0,
        page as u64,
    );
    (CELL.contains(&clave_step) && y < lanes)
        || (y == 7 && clave_step == 8)
        || scan_breath(state, x, y)
}

/// A four-on-the-floor bar: kicks on every beat in row 0, snares on 2 and 4 in row 2, eighth hats
/// in row 5. Each bar, Variation rolls every hit but the downbeat kick: a rolled hit drops out,
/// comes a sixteenth early, or lands late (a kick an eighth, a snare or hat a sixteenth).
fn groove_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let page = (state.phase / state.cycle_length as u64) as usize;
    let span = state.cycle_length.max(8) as usize;
    let position = x + page;
    let step = (position % span) * 16 / span;
    let bar = (position / span) as u64;
    let hits: &[usize] = match y {
        0 => &[0, 4, 8, 12],
        2 => &[4, 12],
        5 => &[0, 2, 4, 6, 8, 10, 12, 14],
        _ => &[],
    };
    hits.iter()
        .any(|&hit| groove_hit_step(state, y, hit, bar) == Some(step))
        || (y <= density_lanes(state) && generic_accent(state, x, y))
}

/// Where the bar's `hit` in row `y` plays, or None when Variation drops it.
fn groove_hit_step(state: &PatternBehaviorState, y: usize, hit: usize, bar: u64) -> Option<usize> {
    let rolled = hash(state.seed, hit, y, bar) % 200 < u32::from(state.variation_pct);
    if (y, hit) == (0, 0) || !rolled {
        return Some(hit);
    }
    match hash(state.seed, hit, y + GRID_HEIGHT, bar) % 3 {
        0 => None,
        1 if hit > 0 => Some(hit - 1),
        _ if y == 0 => Some(hit + 2),
        _ => Some(hit + 1),
    }
}

fn euclid_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let steps = 8 + y;
    let hits = lane_hits(state, steps, y);
    let position = (lane_step(state, x) + state.seed as usize + y) % steps;
    (position * hits) % steps < hits
}

fn motif_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    const SHAPE: [usize; 8] = [2, 4, 5, 3, 6, 4, 1, 3];
    let page = (state.phase / state.cycle_length as u64) as usize;
    y == (SHAPE[(x + page + state.seed as usize) % SHAPE.len()] + page % 3).min(GRID_HEIGHT - 1)
        || generic_accent(state, x, y)
}

/// A leader melody in the lower four rows and the same melody, rests included, a few steps later
/// and four rows up. Variation sets the delay; Density how often the melody sounds.
fn canon_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    const VOICE_ROWS: usize = GRID_HEIGHT / 2;
    let delay = 1 + state.variation_pct as usize / 25;
    let step = lane_step(state, x) + delay;
    let (voice_step, row) = if y < VOICE_ROWS {
        (step, y)
    } else {
        (step - delay, y - VOICE_ROWS)
    };
    canon_melody(state, voice_step) == Some(row) || scan_breath(state, x, y)
}

fn canon_melody(state: &PatternBehaviorState, step: usize) -> Option<usize> {
    const SHAPE: [usize; 8] = [0, 2, 1, 3, 2, 0, 1, 3];
    let sounding = hash(state.seed, step % 32, 0, 0) % 100 < u32::from(state.density_pct) + 30;
    sounding.then(|| SHAPE[(step + state.seed as usize) % SHAPE.len()])
}

fn chord_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let page = state.phase / state.cycle_length as u64;
    let chord = x as u64 / 2;
    let root = ((page + chord + u64::from(state.seed)) % GRID_HEIGHT as u64) as usize;
    let raised = hash(state.seed, chord as usize, 0, page) % 100 < u32::from(state.variation_pct);
    let fifth = if raised { 5 } else { 4 };
    let density = u32::from(state.density_pct);
    let tone = |salt: usize| hash(state.seed, chord as usize, salt, page) % 100;
    y == root
        || (tone(1) < density * 2 && y == (root + 2) % GRID_HEIGHT)
        || (tone(2) < density * 3 / 2 && y == (root + fifth) % GRID_HEIGHT)
        || (tone(3) < density && y == (root + 7) % GRID_HEIGHT)
}

fn contour_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let page = state.phase / state.cycle_length as u64;
    let center = ((page + x as u64 + state.seed as u64) % 14) as i32;
    let folded = if center > 7 { 14 - center } else { center } as usize;
    let width = fractional_count(state, state.density_pct as usize * 3, x, page);
    let counter_line = hash(state.seed, x, 0, page) % 100 < u32::from(state.variation_pct) / 2;
    y.abs_diff(folded.min(GRID_HEIGHT - 1)) <= width
        || (counter_line && y == (folded + 3).min(GRID_HEIGHT - 1))
        || scan_breath(state, x, y)
}

fn cadence_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let page = state.phase / state.cycle_length as u64;
    let step = (x + page as usize + state.seed as usize) % 16;
    let bar = step / 4;
    let lifted = hash(state.seed, bar, 0, page) % 100 < u32::from(state.variation_pct);
    let root = match bar {
        1 => 3,
        2 => 4,
        _ => 0,
    } + usize::from(lifted);
    let density = u32::from(state.density_pct);
    let tone = |salt: usize| hash(state.seed, x, salt, page) % 100;
    y == root
        || (tone(1) < density * 2 && y == (root + 2) % GRID_HEIGHT)
        || (tone(2) < density && y == (root + 5) % GRID_HEIGHT)
        || (step >= 14 && y == 7)
        || scan_breath(state, x, y)
}

fn phrase_lanes(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let step = (x + (state.phase / state.cycle_length as u64) as usize) % 24;
    if step > 20 {
        return false;
    }
    motif_lanes(state, x, y) || (step > 12 && contour_lanes(state, x, y))
}

fn generic_accent(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    hash(state.seed, x, y, state.phase / 8) % 100
        < (state.variation_pct as u32 * state.density_pct as u32 / 400)
}

fn scan_breath(state: &PatternBehaviorState, x: usize, y: usize) -> bool {
    let breath_x = ((state.phase / 4) as usize + state.seed as usize) % GRID_WIDTH;
    let breath_y = (state.seed as usize / 5) % GRID_HEIGHT;
    x == breath_x && y == breath_y
}

fn density_hits(state: &PatternBehaviorState, steps: u64) -> u64 {
    ((steps * state.density_pct as u64) / 100).clamp(1, steps.saturating_sub(1).max(1))
}

fn lane_hits(state: &PatternBehaviorState, steps: usize, y: usize) -> usize {
    let varied = (0..MAX_EXTRA_HITS)
        .filter(|extra| hash(state.seed, *extra, y, 0) % 100 < u32::from(state.variation_pct))
        .count();
    (((steps * state.density_pct as usize) / 100) + varied).clamp(1, steps.saturating_sub(1).max(1))
}

/// Density's share of the eight lanes; the lane a fraction reaches into plays on that share of
/// the pages, so every percent counts.
fn density_lanes(state: &PatternBehaviorState) -> usize {
    let page = state.phase / state.cycle_length as u64;
    fractional_count(state, GRID_HEIGHT * state.density_pct as usize, 0, page)
        .clamp(1, GRID_HEIGHT - 1)
}

/// `hundredths / 100`, its fraction rounded up or down by a roll for column `x` on `page`.
fn fractional_count(state: &PatternBehaviorState, hundredths: usize, x: usize, page: u64) -> usize {
    let extra = (hash(state.seed, x, GRID_HEIGHT, page) % 100) < (hundredths % 100) as u32;
    hundredths / 100 + usize::from(extra)
}

/// The lane step a column plays on the current page: each page continues the lanes where the
/// previous page stopped, so a lane longer than the grid carries on across page turns.
fn lane_step(state: &PatternBehaviorState, x: usize) -> usize {
    (state.phase / state.cycle_length as u64) as usize * GRID_WIDTH + x
}

fn hash(seed: u32, x: usize, y: usize, phase: u64) -> u32 {
    let salt = match crate::behavior_random::seeded() {
        true => crate::behavior_random::salt(),
        false => 0,
    };
    let seed = seed ^ (salt as u32) ^ ((salt >> 32) as u32);
    let mut value = seed
        ^ (x as u32).wrapping_mul(0x45d9f3b)
        ^ (y as u32).wrapping_mul(0x27d4eb2d)
        ^ phase as u32;
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb352d);
    value ^= value >> 15;
    value
}
