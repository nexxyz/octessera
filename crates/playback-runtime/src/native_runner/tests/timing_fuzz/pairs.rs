//! Every ordered pair of timing actions within one bar, or every triple with
//! `OCTESSERA_TIMING_TRIPLES`, with Launch At on each moment. Each layer but the last plays its own pair, so a song tells several at once.

use super::act::{Act, By, Edit, Scan};
use super::script::UNTOUCHED;
use super::world::{Pages, World};
use super::*;
use std::collections::BTreeMap;
use LaunchAction::{PauseBehavior, PauseLayer, RestartLayer, RestartScan};
use ScanDirection::{Forward, Reverse};

/// One of each timing action a player can make, those about one layer on `layer`.
pub(super) fn actions(layer: usize) -> Vec<Act> {
    let mut acts = vec![
        Act::SingleStep,
        Act::PlayKey,
        Act::Rate(layer, 6),
        Act::Rate(layer, 48),
        Act::RateTile(layer, 8, false),
        Act::RateTile(layer, 12, true),
        Act::Restart(layer),
        Act::Pick(layer, "euclid"),
        Act::Pick(layer, "raindrops"),
        Act::Pick(layer, "looper"),
        Act::Pick(layer, "sequencer"),
        Act::Setting(layer, "advanceSteps", 5),
        Act::Setting(layer, "pagesX", 3),
        Act::Setting(layer, "pattern", 7),
        Act::Setting(layer, "pageX", 2),
        Act::Prepare(layer, true),
        Act::Prepare(layer, false),
        Act::DirTile(layer, false, false),
        Act::DirTile(layer, true, false),
    ];
    acts.extend(LaunchAt::ALL.map(Act::LaunchAt));
    acts.extend(LaunchAction::ALL.map(|action| Act::Launch(layer, action, By::Tile)));
    let edits = [
        Edit::On(true),
        Edit::On(false),
        Edit::Columns(false),
        Edit::Unit(6),
        Edit::Unit(32),
        Edit::Dir(Reverse),
        Edit::Sections(2),
    ];
    acts.extend(edits.map(|edit| Act::Scan(layer, edit)));
    acts
}

/// Sequencers that turn their pages, each at another speed, their lines at yet another.
fn sequencers(on: bool) -> Band {
    let lengths = [
        (12, 12),
        (8, 12),
        (16, 6),
        (6, 16),
        (24, 8),
        (4, 24),
        (12, 4),
        (32, 32),
    ];
    lengths.map(|(rate, unit)| {
        let scan = Scan {
            on,
            columns: true,
            unit,
            dir: Forward,
            sections: 1,
            repeat: false,
        };
        let pages = Pages::new((2, 2), 3, (1, 1));
        ("sequencer", World::Pages(pages), scan, rate)
    })
}

/// The songs that tell every choice of `count` actions: from pulse 29 on, some pulses apart, then
/// on to the fourth bar. The choices of one song share what they do to the whole song. On every
/// layer `waits` comes ahead of them, and `then` follows the first.
fn songs(count: u32, waits: Option<fn(usize) -> Act>, then: Option<Act>) -> Vec<Vec<Act>> {
    let layers = (0..UNTOUCHED).map(actions).collect::<Vec<_>>();
    let all = layers[0].len();
    let mut alike = BTreeMap::<Vec<usize>, Vec<Vec<usize>>>::new();
    for choice in 0..all.pow(count) {
        let acts = (0..count).map(|place| choice / all.pow(place) % all);
        let acts = acts.collect::<Vec<_>>();
        let shared = acts.iter().map(|act| match layers[0][*act].layer() {
            None => act + 1,
            Some(_) => 0,
        });
        alike.entry(shared.collect()).or_default().push(acts);
    }
    let songs = alike.iter().flat_map(|(shared, choices)| {
        choices.chunks(UNTOUCHED).map(|choices| {
            let mut song = vec![Act::Pulses(24), Act::Pulses(1)];
            song.extend(waits.iter().flat_map(|waits| (0..UNTOUCHED).map(waits)));
            song.push(Act::Pulses(4));
            for (place, pulses) in (0..count as usize).zip([7, 10, 3]) {
                match shared[place] {
                    0 => song.extend(
                        choices
                            .iter()
                            .zip(&layers)
                            .map(|(acts, layer)| layer[acts[place]]),
                    ),
                    act => song.push(layers[0][act - 1]),
                }
                song.extend([Act::Pulses(1)].repeat(pulses));
                song.extend(then.filter(|_| place == 0));
            }
            // A pause among them holds the song up; it goes on here.
            if song.iter().filter(|act| **act == Act::PlayKey).count() % 2 == 1 {
                song.push(Act::PlayKey);
            }
            song.extend([Act::Pulses(1)].repeat(110));
            song.extend([Act::Pulses(9)].repeat(20));
            song
        })
    });
    songs.collect()
}

fn triples() -> bool {
    std::env::var("OCTESSERA_TIMING_TRIPLES").is_ok()
}

fn every_choice(waits: Option<fn(usize) -> Act>, then: Option<Act>, band: Band, at: LaunchAt) {
    let song = Told {
        external: false,
        route: Route::Menu,
        band,
    };
    let count = if triples() { 3 } else { 2 };
    for acts in songs(count, waits, then) {
        let mut script = vec![Act::LaunchAt(at), Act::PlayKey];
        script.extend(acts);
        let case = format!("every {count} actions within a bar, launch at {at:?}");
        assert_follows_the_docs(&case, &script, song);
    }
}

#[test]
fn every_pair_of_actions_within_a_bar_while_scanning_at_step() {
    every_choice(None, None, sequencers(true), LaunchAt::Step);
}

#[test]
fn every_pair_of_actions_within_a_bar_while_scanning_at_beat() {
    every_choice(None, None, sequencers(true), LaunchAt::Beat);
}

#[test]
fn every_pair_of_actions_within_a_bar_while_scanning_at_bar() {
    every_choice(None, None, sequencers(true), LaunchAt::Bar);
}

#[test]
fn every_pair_of_actions_within_a_bar_without_a_scan_at_step() {
    every_choice(None, None, sequencers(false), LaunchAt::Step);
}

#[test]
fn every_pair_of_actions_within_a_bar_without_a_scan_at_bar() {
    every_choice(None, None, sequencers(false), LaunchAt::Bar);
}

/// With a press waiting for the bar on every layer already, which Launch At turned to `step` between
/// the two leaves alone.
fn every_choice_while_one_waits(waits: fn(usize) -> Act) {
    let then = Some(Act::LaunchAt(LaunchAt::Step));
    every_choice(Some(waits), then, sequencers(true), LaunchAt::Bar);
}

#[test]
fn every_pair_of_actions_within_a_bar_while_a_scan_dir_waits() {
    every_choice_while_one_waits(|layer| Act::DirTile(layer, true, false));
}

#[test]
fn every_pair_of_actions_within_a_bar_while_a_rate_waits() {
    every_choice_while_one_waits(|layer| Act::RateTile(layer, 3, false));
}

#[test]
fn every_pair_of_actions_within_a_bar_while_a_restart_waits() {
    every_choice_while_one_waits(|layer| Act::Launch(layer, RestartLayer, By::Tile));
}

/// Scan lines out of time, as they started over at their next step.
#[test]
fn every_pair_of_actions_within_a_bar_after_a_restart_of_the_scan() {
    let restart = |layer| Act::Launch(layer, RestartScan, By::Tile);
    every_choice(Some(restart), None, sequencers(true), LaunchAt::Step);
}

/// Sequencers whose pages the player picks, one page of each waiting for the bar.
#[test]
fn every_pair_of_actions_within_a_bar_while_a_picked_page_waits() {
    let mut band = sequencers(true);
    for (_, world, ..) in &mut band {
        *world = World::Pages(Pages::new((3, 2), 0, (1, 1)));
    }
    let pick = |layer| Act::Setting(layer, "pageX", 3);
    every_choice(Some(pick), None, band, LaunchAt::Bar);
}

/// Scanning patterns, which start over for some settings, each paused at its next step.
#[test]
fn every_pair_of_actions_within_a_bar_on_paused_patterns() {
    let mut band = sequencers(true);
    for (behavior, world, ..) in &mut band {
        (*behavior, *world) = (
            "euclid",
            World::Pattern {
                number: 43,
                count: 0,
            },
        );
    }
    let pause = |layer| Act::Launch(layer, PauseLayer, By::Tile);
    every_choice(Some(pause), None, band, LaunchAt::Step);
}

/// A line that goes on over a paused behavior.
#[test]
fn every_pair_of_actions_within_a_bar_over_a_paused_behavior() {
    let pause = |layer| Act::Launch(layer, PauseBehavior, By::Tile);
    every_choice(Some(pause), None, sequencers(true), LaunchAt::Step);
}
