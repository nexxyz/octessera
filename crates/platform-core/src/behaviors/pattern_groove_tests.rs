use crate::behavior::BehaviorContext;
use crate::behaviors::pattern_music::{groove_hit_column, pattern_init, pattern_on_tick};
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use std::collections::HashSet;

/// Groove's drawn bar at every page: (row, step) of each lit tile for one seed and Variation.
fn groove_bars(seed: u32, variation: u8) -> Vec<Vec<(usize, usize)>> {
    let config = serde_json::json!({
        "cycleLength": 16, "densityPct": 40, "variationPct": variation, "pattern": seed
    });
    let mut state = pattern_init("groove", config).unwrap();
    (0..16 * 24)
        .map(|_| {
            state = pattern_on_tick(state.clone(), &mut BehaviorContext::new());
            let page = (state.phase - 1) as usize / 16;
            (0..GRID_WIDTH)
                .flat_map(|x| (0..GRID_HEIGHT).map(move |y| (x, y)))
                .filter(|(x, y)| state.tiles[grid_index(*x, *y)])
                .map(|(x, y)| (y, (x + page) % 16))
                .collect()
        })
        .collect()
}

/// Groove's kick on the downbeat plays in every bar, whatever the seed and Variation.
#[test]
fn groove_always_keeps_the_downbeat_kick() {
    for seed in (1..=9999).step_by(611) {
        for variation in (0..=100).step_by(25) {
            for (tick, bar) in groove_bars(seed, variation).iter().enumerate() {
                let page = tick / 16;
                if (16 - page % 16) % 16 < GRID_WIDTH {
                    assert!(
                        bar.contains(&(0, 0)),
                        "seed {seed} {variation}% tick {tick}"
                    );
                }
            }
        }
    }
}

/// At Variation 0 Groove plays the plain bar: four on the floor, snares on 2 and 4, eighth hats.
#[test]
fn groove_at_variation_0_plays_the_plain_bar() {
    let plain = |(row, step): &(usize, usize)| match row {
        0 => step % 4 == 0,
        2 => step % 8 == 4,
        5 => step % 2 == 0,
        _ => false,
    };
    for seed in [1, 41, 777, 9999] {
        for (tick, bar) in groove_bars(seed, 0).iter().enumerate() {
            let page = tick / 16;
            let shown = (0..GRID_WIDTH).map(|x| (x + page) % 16).collect::<Vec<_>>();
            let expected = shown
                .iter()
                .flat_map(|step| [0, 2, 5].map(|row| (row, *step)))
                .filter(plain)
                .collect::<HashSet<_>>();
            assert_eq!(
                bar.iter().copied().collect::<HashSet<_>>(),
                expected,
                "seed {seed} tick {tick}"
            );
        }
    }
}

/// Variation moves and drops Groove's hits, differently for each seed and the same every run.
#[test]
fn groove_variation_varies_by_seed_and_repeats_exactly() {
    let plain = groove_bars(1, 0);
    let varied = (1..=12)
        .map(|seed| groove_bars(seed, 100))
        .collect::<Vec<_>>();
    assert!(varied.iter().all(|bars| *bars != plain));
    assert_eq!(varied.iter().collect::<HashSet<_>>().len(), varied.len());
    assert_eq!(groove_bars(7, 60), groove_bars(7, 60));
}

const GROOVE_HITS: [(usize, &[usize]); 3] = [
    (0, &[0, 4, 8, 12]),
    (2, &[4, 12]),
    (5, &[0, 2, 4, 6, 8, 10, 12, 14]),
];

/// At any Cycle, Fills' default 8 included, a bar of `max(Cycle, 8)` columns plays each hit in one
/// column of its own; Variation moves a hit to another column of the bar or drops it, a move
/// staying a move.
#[test]
fn groove_hits_land_on_columns_the_grid_shows_at_any_cycle() {
    for span in [8, 13, 16, 24, 32] {
        let plain = pattern_init("groove", serde_json::json!({ "variationPct": 0 })).unwrap();
        for (row, hits) in GROOVE_HITS {
            let columns = hits
                .iter()
                .map(|hit| groove_hit_column(&plain, row, *hit, 0, span).unwrap())
                .collect::<HashSet<_>>();
            assert_eq!(columns.len(), hits.len(), "span {span} row {row}");
            assert!(columns.iter().all(|column| *column < span));
        }
        let (mut moves, mut drops) = (0, 0);
        for seed in 1..200 {
            let config = serde_json::json!({ "variationPct": 100, "pattern": seed });
            let varied = pattern_init("groove", config).unwrap();
            for bar in 0..4 {
                for (row, hits) in GROOVE_HITS {
                    for hit in hits {
                        let base = hit * span / 16;
                        match groove_hit_column(&varied, row, *hit, bar, span) {
                            None => drops += 1,
                            Some(column) if column != base => {
                                assert!(column < span, "span {span} seed {seed}");
                                moves += 1;
                            }
                            Some(_) => {}
                        }
                    }
                }
            }
        }
        assert!(moves > drops, "span {span}: {moves} moves, {drops} drops");
    }
}
