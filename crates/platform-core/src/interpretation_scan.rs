use crate::interpretation::{AxisStrategy, InterpretationProfile, ScanDirection, TickStrategy};

/// The tiles under the scan line at `tick`, in line order: a column scan's line is one column of
/// its section, a row scan's one row. Sections play one after another, so the line walks the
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
            sections,
            direction,
            ..
        } => {
            let section_height = section_size(*sections, height);
            let step = scan_index(tick, width, section_count(*sections, height), *direction);
            let x = step % width;
            let first_y = (step / width) * section_height;
            let last_y = (first_y + section_height).min(height);
            (first_y..last_y).map(|y| y * width + x).collect()
        }
        TickStrategy::ScanRowActive {
            sections,
            direction,
            ..
        } => {
            let section_width = section_size(*sections, width);
            let step = scan_index(tick, height, section_count(*sections, width), *direction);
            let y = step % height;
            let first_x = (step / height) * section_width;
            let last_x = (first_x + section_width).min(width);
            (first_x..last_x).map(|x| y * width + x).collect()
        }
    }
}

/// Where tile `x`, `y` sits along the scan line that covers it: its row in a column scan's
/// section, its column in a row scan's.
pub fn scan_line_position(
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

/// The tick the line plays next once `before` gives way to `after`, the same scan in another
/// direction, and whether it reads the line it played last again. `tick` is the next one it had, and
/// whether it was to read again. From where it is the line goes on the way it was going if `after`
/// goes that way too, as one that starts to run out and back does; else it turns round there and
/// reads the line it is on again. The first such tick from `tick` on.
pub(crate) fn turned_round_tick(
    width: usize,
    height: usize,
    (tick, reads_again): (usize, bool),
    before: &TickStrategy,
    after: &TickStrategy,
) -> (usize, bool) {
    let (Some((span, sections, from)), Some((_, _, to))) = (
        scan_walk(width, height, before),
        scan_walk(width, height, after),
    ) else {
        return (tick, reads_again);
    };
    let played = tick.checked_sub(usize::from(!reads_again));
    let Some(last) = played.filter(|_| span > 0) else {
        return (tick, false);
    };
    let position = scan_index(last, span, sections, from);
    let lap = span * sections;
    let goes_back = |direction| match direction {
        ScanDirection::Forward => false,
        ScanDirection::Reverse => true,
        ScanDirection::PingPong => last % (2 * span) >= span,
    };
    // A line that turned round and did not step since came to its place the other way.
    let back = goes_back(from) != reads_again;
    let (index, steps) = match to {
        ScanDirection::Forward => (position, lap),
        ScanDirection::Reverse => (lap - 1 - position, lap),
        ScanDirection::PingPong => {
            let (section, along) = (position / span, position % span);
            let along = if back { 2 * span - 1 - along } else { along };
            (2 * span * section + along, 2 * lap)
        }
    };
    let turns = match to {
        ScanDirection::Forward => back,
        ScanDirection::Reverse => !back,
        ScanDirection::PingPong => false,
    };
    let next = index + usize::from(!turns);
    (tick + (next + steps - tick % steps) % steps, turns)
}

/// How many steps the line takes through one section, over how many sections, and which way.
fn scan_walk(
    width: usize,
    height: usize,
    strategy: &TickStrategy,
) -> Option<(usize, usize, ScanDirection)> {
    match strategy {
        TickStrategy::WholeGridTransitions => None,
        TickStrategy::ScanColumnActive {
            sections,
            direction,
            ..
        } => Some((width, section_count(*sections, height), *direction)),
        TickStrategy::ScanRowActive {
            sections,
            direction,
            ..
        } => Some((height, section_count(*sections, width), *direction)),
    }
}

/// How many steps the line takes until it starts over; one for a layer that does not scan.
pub(crate) fn scan_pass(width: usize, height: usize, strategy: &TickStrategy) -> usize {
    scan_walk(width, height, strategy).map_or(1, |(span, sections, direction)| {
        let ways = 1 + usize::from(direction == ScanDirection::PingPong);
        span * sections * ways
    })
}

/// The line's place at `tick`, counted along the first section, then the next: `span` places in
/// each of `sections`.
fn scan_index(tick: usize, span: usize, sections: usize, direction: ScanDirection) -> usize {
    let lap = span * sections;
    if lap == 0 {
        return 0;
    }
    match direction {
        ScanDirection::Forward => tick % lap,
        ScanDirection::Reverse => lap - 1 - tick % lap,
        ScanDirection::PingPong => {
            let index = tick % (2 * lap);
            let along = index % (2 * span);
            index / (2 * span) * span + along.min(2 * span - 1 - along)
        }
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
