//! The band a script starts with: each layer's behavior, the world it plays and its scan.

use super::act::Scan;
use super::world::{Pages, World};
use super::*;

const LOOP: usize = 64;

const fn scan(on: bool, unit: u64, dir: ScanDirection, sections: usize) -> Scan {
    Scan {
        on,
        columns: true,
        unit,
        dir,
        sections,
        repeat: false,
    }
}

/// Each layer's behavior, its world, its scan and its Step Rate.
pub(super) type Band = [(&'static str, World, Scan, u64); LAYER_COUNT];

/// The band a random script starts with: scanned Sequencers of one and of four pages, a loop of 5 steps, a
/// Euclid, Raindrops every 7 steps, an unscanned Sequencer of three pages, an empty layer and a
/// Sequencer in two sections, out and back.
pub(super) fn band() -> Band {
    use ScanDirection::{Forward, PingPong};
    let pages = |size, advance| World::Pages(Pages::new(size, advance, (1, 1)));
    let off = scan(false, 6, Forward, 1);
    [
        ("sequencer", pages((1, 1), 0), scan(true, 12, Forward, 1), 6),
        ("sequencer", pages((2, 2), 3), scan(true, 8, Forward, 1), 12),
        ("looper", World::Loop { len: 5, at: 0 }, off, 12),
        (
            "euclid",
            World::Pattern {
                number: 43,
                count: 0,
            },
            off,
            8,
        ),
        ("raindrops", World::Interval { len: 7, count: 0 }, off, 6),
        ("sequencer", pages((3, 1), 4), off, 12),
        ("none", World::Still, off, 12),
        (
            "sequencer",
            pages((1, 1), 0),
            scan(true, 6, PingPong, 2),
            12,
        ),
    ]
}

/// Whether a Sequencer's page `page` has `tile` lit: most tiles, others on each page.
pub(super) fn lit(page: (usize, usize), tile: usize) -> bool {
    !(tile * 5 + tile / 8 + page.0 + 3 * page.1).is_multiple_of(4)
}

pub(super) fn world_state(world: &World) -> (Value, Option<Value>) {
    match world {
        World::Pages(pages) => {
            let page = |x, y| (0..64).map(|tile| lit((x, y), tile)).collect::<Vec<_>>();
            let drawn = (1..=4).flat_map(|y| (1..=4).map(move |x| (x, y)));
            let drawn = drawn
                .map(|(x, y)| json!({ "x": x, "y": y, "tiles": page(x, y) }))
                .collect::<Vec<_>>();
            let config = json!({
                "pagesX": pages.size.0, "pagesY": pages.size.1, "advanceSteps": pages.advance,
            });
            let mut state = config.clone();
            state["width"] = json!(8);
            state["height"] = json!(8);
            state["tiles"] = json!(page(1, 1));
            state["pages"] = json!(drawn);
            (config, Some(state))
        }
        World::Loop { len, .. } => {
            let tap = |tile: usize, kind: &str| json!({ "tile": tile, "kind": kind });
            let steps = (0..LOOP)
                .map(|step| json!([tap((step + LOOP - 1) % LOOP, "release"), tap(step, "press")]))
                .collect::<Vec<_>>();
            let config = json!({ "mode": "play", "lengthSteps": len });
            let state = json!({ "mode": "play", "lengthSteps": len, "steps": steps });
            (config, Some(state))
        }
        World::Interval { len, .. } => (json!({ "autoDropInterval": len }), None),
        World::Pattern { number, .. } => (json!({ "pattern": number }), None),
        _ => (Value::Null, None),
    }
}

/// The world layer `layer` of the runner plays, with the settings it started with.
pub(super) fn world_of(runner: &NativeRunner, layer: usize) -> World {
    use platform_core::NativeBehaviorState as State;
    match runner.layers[layer].engine.state() {
        State::Sequencer(state) => World::Pages(Pages::new(
            (state.pages_x, state.pages_y),
            state.advance_steps as u64,
            (state.page_x, state.page_y),
        )),
        State::Looper(state) => World::Loop {
            len: state.length_steps as u64,
            at: 0,
        },
        State::Raindrops(state) => World::Interval {
            len: state.auto_drop_interval as u64,
            count: 0,
        },
        State::Pattern(state) => World::Pattern {
            number: state.seed.into(),
            count: 0,
        },
        State::Keys(_) => World::Keys,
        State::Volumes(_) | State::Waveform(_) => World::Heard { changes: 0 },
        _ => World::Still,
    }
}
