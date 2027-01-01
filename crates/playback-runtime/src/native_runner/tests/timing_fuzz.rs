//! The timing core held against a model written from the docs.

mod accuracy;
mod act;
mod band;
mod check;
mod layer;
mod line;
mod model;
mod pairs;
mod part;
mod press;
mod rig;
mod script;
mod song;
mod sound;
mod twins;
mod watchdog;
mod world;

use super::*;
use crate::native_runner::launch::LaunchAction;
use act::Act;
use band::{band, Band};
use rig::{Rig, Route};
use script::random_script;
use watchdog::Watchdog;

/// How a script is told: who has the clock, how the menu's settings are edited and who plays.
#[derive(Clone, Copy)]
struct Told {
    external: bool,
    route: Route,
    band: Band,
}

/// Plays `script`; what differs from the model first, with the act it differs after.
fn differs(script: &[Act], song: Told, watchdog: &Watchdog) -> Option<(usize, String)> {
    watchdog.begin_script();
    let reached = std::cell::Cell::new(0);
    let run = std::panic::AssertUnwindSafe(|| {
        let mut rig = Rig::with_band(song.external, song.band);
        rig.route = song.route;
        script.iter().enumerate().find_map(|(at, act)| {
            reached.set(at);
            rig.act(*act, watchdog).err().map(|error| (at, error))
        })
    });
    std::panic::catch_unwind(run).unwrap_or_else(|panic| {
        let text = panic.downcast_ref::<String>().cloned();
        let text = text.or_else(|| panic.downcast_ref::<&str>().map(|text| text.to_string()));
        Some((
            reached.get(),
            format!("panics: {}", text.unwrap_or_default()),
        ))
    })
}

/// Scripts tried for a shorter one, so that a failure is told soon.
const TRIES: usize = 200;

/// The shortest script found by leaving acts out that still differs.
fn shortest(mut script: Vec<Act>, kind: &str, song: Told, watchdog: &Watchdog) -> String {
    let mut last = String::new();
    for layer in 0..LAYER_COUNT {
        let mut fewer = script.clone();
        fewer.retain(|act| act.layer() != Some(layer));
        if let Some((end, error)) = differs(&fewer, song, watchdog) {
            if kind_of(&error) == kind {
                fewer.truncate(end + 1);
                (script, last) = (fewer, error);
            }
        }
    }
    let (mut tries, mut chunk) = (0, script.len() / 2);
    while chunk > 0 {
        let mut at = 0;
        while at < script.len() && tries < TRIES {
            tries += 1;
            let mut fewer = script.clone();
            fewer.drain(at..(at + chunk).min(script.len()));
            match differs(&fewer, song, watchdog) {
                Some((end, error)) if kind_of(&error) == kind => {
                    fewer.truncate(end + 1);
                    (script, last) = (fewer, error);
                }
                _ => at += chunk,
            }
        }
        chunk /= 2;
    }
    let mut joined = Vec::new();
    for act in script.iter().copied() {
        match (joined.last_mut(), act) {
            (Some(Act::Pulses(sum)), Act::Pulses(more)) => *sum += more,
            _ => joined.push(act),
        }
    }
    if let Some((_, error)) = differs(&joined, song, watchdog) {
        if kind_of(&error) == kind {
            (script, last) = (joined, error);
        }
    }
    format!("{script:?}\n{last}")
}

/// What differs, without the values or the layer.
fn kind_of(error: &str) -> &str {
    error.split(':').next().unwrap_or(error)
}

fn assert_follows_the_docs(case: &str, script: &[Act], song: Told) {
    let watchdog = Watchdog::new(case.into());
    if let Some((end, error)) = differs(script, song, &watchdog) {
        let kind = kind_of(&error);
        let short = shortest(script[..=end].to_vec(), kind, song, &watchdog);
        panic!(
            "{case}, external clock {}, by {:?}: {error}\nshortest: {short}",
            song.external, song.route
        );
    }
}

/// `OCTESSERA_TIMING_SEEDS` runs one seed (`7`) or a range of them (`1-200`) instead of the few of
/// the normal run.
fn seeds() -> std::ops::RangeInclusive<u64> {
    let Ok(seeds) = std::env::var("OCTESSERA_TIMING_SEEDS") else {
        return 1..=60;
    };
    let (first, last) = seeds.split_once('-').unwrap_or((&seeds, &seeds));
    first.parse().unwrap()..=last.parse().unwrap()
}

#[test]
fn random_scripts_step_every_layer_where_the_docs_say() {
    let mut failures = Vec::new();
    for seed in seeds() {
        let external = seed % 3 == 0;
        let route = if seed % 2 == 0 {
            Route::Binding
        } else {
            Route::Menu
        };
        let script = random_script(seed);
        let case = format!("seed {seed}");
        let song = Told {
            external,
            route,
            band: band(),
        };
        let run = || assert_follows_the_docs(&case, &script, song);
        if let Err(panic) = std::panic::catch_unwind(run) {
            let text = panic.downcast_ref::<String>().cloned();
            failures.push(text.unwrap_or_default());
        }
        if failures.len() == 3 {
            break;
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// The line reads a world Build's Restart Layer just emptied; then the waiting press starts the
/// behavior over, and its first step brings the count back to where the line read it.
#[test]
fn a_world_that_started_over_since_the_line_read_it_is_not_the_one_it_read() {
    use act::{By, Edit};
    let script = [
        Act::Swing(4, 5),
        Act::PlayKey,
        Act::Pick(3, "raindrops"),
        Act::LoadPatch,
        Act::PlayKey,
        Act::LaunchAt(LaunchAt::Step),
        Act::Bpm(173),
        Act::LoadPatch,
        Act::Stop,
        Act::PlayKey,
        Act::Launch(3, LaunchAction::RestartLayer, By::Tile),
        Act::Pulses(5),
        Act::Scan(3, Edit::On(true)),
        Act::Pulses(3),
        Act::Launch(3, LaunchAction::RestartBehavior, By::Tile),
        Act::Pulses(3),
        Act::Restart(3),
        Act::Pulses(4),
    ];
    let song = Told {
        external: false,
        route: Route::Menu,
        band: band(),
    };
    let watchdog = Watchdog::new("a world that started over".into());
    assert_eq!(differs(&script, song, &watchdog), None);
}
