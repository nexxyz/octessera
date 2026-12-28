//! Hours of song: every layer still steps exactly where whole step lengths from Play put it, its
//! notes at their own times, at every Step Rate and every Scan Unit, with and without swing.

use super::act::{Act, Edit, LENGTHS};
use super::*;

const HOUR: usize = 120 * 60;

/// Beats of song to run at 120 BPM: two hours, or as many as `OCTESSERA_TIMING_HOURS` says.
fn beats() -> usize {
    let hours = std::env::var("OCTESSERA_TIMING_HOURS");
    hours.map_or(2, |hours| hours.parse().unwrap()) * HOUR
}

/// Six of the lengths as Step Rates of layers that do not scan, or as Scan Units.
fn stays_exact(lengths: &[u64], scans: bool, swing: Act, external: bool) {
    let mut script = vec![swing, Act::Pick(3, "sequencer"), Act::Pick(4, "sequencer")];
    let layers = [0, 1, 3, 4, 5, 7];
    for (layer, length) in layers.into_iter().zip(lengths) {
        script.extend([
            Act::Scan(layer, Edit::On(scans)),
            Act::Setting(layer, "pagesX", 3),
            Act::Setting(layer, "advanceSteps", 5),
            match scans {
                true => Act::Scan(layer, Edit::Unit(*length)),
                false => Act::Rate(layer, *length),
            },
        ]);
    }
    script.push(Act::PlayKey);
    // Half a beat at a time, as a longer read of an external clock can count as a stall.
    script.resize(script.len() + 2 * beats(), Act::Pulses(12));
    let case = format!("{lengths:?}, scanning {scans}");
    let song = Told {
        external,
        route: Route::Menu,
        band: band(),
    };
    let watchdog = Watchdog::new(case.clone());
    let end = differs(&script, song, &watchdog);
    assert_eq!(end, None, "{case}");
}

#[test]
fn hours_of_steps_at_every_step_rate_stay_exact() {
    stays_exact(&LENGTHS[..6], false, Act::Swing(4, 4), false);
    stays_exact(&LENGTHS[6..], false, Act::Swing(5, 2), false);
}

#[test]
fn hours_of_steps_at_every_step_rate_stay_exact_the_other_way_round() {
    stays_exact(&LENGTHS[..6], false, Act::Swing(3, 7), false);
    stays_exact(&LENGTHS[6..], false, Act::Swing(4, 4), true);
}

#[test]
fn hours_of_a_scan_line_at_every_scan_unit_stay_exact() {
    stays_exact(&LENGTHS[..6], true, Act::Swing(4, 4), false);
    stays_exact(&LENGTHS[6..], true, Act::Swing(5, 2), false);
}

#[test]
fn hours_of_a_swung_scan_line_on_an_external_clock_stay_exact() {
    stays_exact(&LENGTHS[..6], true, Act::Swing(1, 7), true);
    stays_exact(&LENGTHS[6..], true, Act::Swing(3, 4), false);
}
