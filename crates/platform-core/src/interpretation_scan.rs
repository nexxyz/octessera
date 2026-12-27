use crate::interpretation::{AxisStrategy, InterpretationProfile, TickStrategy};

/// The tiles under the scan bar at `tick`, in bar order: a column scan's bar is one column of
/// its section, a row scan's one row. Sections play one after another, so the bar walks the
/// first section, then the next, and the lap wraps round.
pub(crate) fn scan_line(
    width: usize,
    height: usize,
    tick: usize,
    strategy: &TickStrategy,
) -> Vec<usize> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    match strategy {
        TickStrategy::WholeGridTransitions => Vec::new(),
        TickStrategy::ScanColumnActive {
            sections, reverse, ..
        } => {
            let section_height = section_size(*sections, height);
            let step = scan_index(tick, width * section_count(*sections, height), *reverse);
            let x = step % width;
            let first_y = (step / width) * section_height;
            let last_y = (first_y + section_height).min(height);
            (first_y..last_y).map(|y| y * width + x).collect()
        }
        TickStrategy::ScanRowActive {
            sections, reverse, ..
        } => {
            let section_width = section_size(*sections, width);
            let step = scan_index(tick, height * section_count(*sections, width), *reverse);
            let y = step % height;
            let first_x = (step / height) * section_width;
            let last_x = (first_x + section_width).min(width);
            (first_x..last_x).map(|x| y * width + x).collect()
        }
    }
}

/// Where tile `x`, `y` sits along the scan bar that covers it: its row in a column scan's
/// section, its column in a row scan's.
pub fn scan_bar_position(
    width: usize,
    height: usize,
    x: usize,
    y: usize,
    strategy: &TickStrategy,
) -> usize {
    match strategy {
        TickStrategy::WholeGridTransitions => 0,
        TickStrategy::ScanColumnActive { sections, .. } => y % section_size(*sections, height),
        TickStrategy::ScanRowActive { sections, .. } => x % section_size(*sections, width),
    }
}

/// How many steps one lap of the scan bar takes, over every section.
fn lap_steps(width: usize, height: usize, strategy: &TickStrategy) -> usize {
    match strategy {
        TickStrategy::WholeGridTransitions => 0,
        TickStrategy::ScanColumnActive { sections, .. } => width * section_count(*sections, height),
        TickStrategy::ScanRowActive { sections, .. } => height * section_count(*sections, width),
    }
}

/// The tick that keeps the line where `tick` left it once `strategy` runs the other way, so
/// its next step moves on from the last position it played instead of jumping to the mirror one.
pub(crate) fn turned_round_tick(
    width: usize,
    height: usize,
    tick: usize,
    strategy: &TickStrategy,
) -> usize {
    let reverse = match strategy {
        TickStrategy::WholeGridTransitions => return tick,
        TickStrategy::ScanColumnActive { reverse, .. }
        | TickStrategy::ScanRowActive { reverse, .. } => *reverse,
    };
    let span = lap_steps(width, height, strategy);
    let Some(last) = tick.checked_sub(1).filter(|_| span > 0) else {
        return tick;
    };
    let position = scan_index(last, span, reverse);
    let turned = scan_index(position, span, !reverse);
    last - last % span + turned + 1
}

fn scan_index(tick: usize, span: usize, reverse: bool) -> usize {
    if span == 0 {
        return 0;
    }
    let index = tick % span;
    if reverse {
        span - 1 - index
    } else {
        index
    }
}

fn section_count(value: Option<usize>, size: usize) -> usize {
    match value {
        Some(value @ (2 | 4 | 8)) => value.min(size),
        _ => 1,
    }
}

fn section_size(value: Option<usize>, size: usize) -> usize {
    (size / section_count(value, size)).max(1)
}

/// The tile whose place in the Link mapping tile `x`, `y` plays with: its matching tile in the
/// first section when a scan in sections repeats the mapping, else itself.
pub fn mapping_tile(
    width: usize,
    height: usize,
    x: usize,
    y: usize,
    strategy: &TickStrategy,
) -> (usize, usize) {
    match strategy {
        TickStrategy::ScanColumnActive {
            sections,
            repeat_mapping: true,
            ..
        } => (x, y % section_size(*sections, height)),
        TickStrategy::ScanRowActive {
            sections,
            repeat_mapping: true,
            ..
        } => (x % section_size(*sections, width), y),
        _ => (x, y),
    }
}

pub fn compute_degree(
    grid_width: usize,
    grid_height: usize,
    x: usize,
    y: usize,
    profile: &InterpretationProfile,
) -> i32 {
    let y = y.min(grid_height.saturating_sub(1));
    let (x, y) = mapping_tile(grid_width, grid_height, x, y, &profile.state.tick);
    axis_value(&profile.x, x) + axis_value(&profile.y, y)
}

fn axis_value(strategy: &AxisStrategy, value: usize) -> i32 {
    match strategy {
        AxisStrategy::ScaleStep { step } => value as i32 * step,
        AxisStrategy::TimingOnly | AxisStrategy::Ignore => 0,
    }
}
