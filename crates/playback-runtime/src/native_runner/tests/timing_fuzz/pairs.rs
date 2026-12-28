//! Every ordered pair of timing actions within one bar, or every triple with
//! `OCTESSERA_TIMING_TRIPLES`, with Change At and Launch At on each moment. Each layer but the last
//! plays its own pair, so a song tells several at once.

use super::act::{Act, Edit, Scan};
use super::script::UNTOUCHED;
use super::world::{Pages, World};
use super::*;
use std::collections::BTreeMap;
use LaunchAction::{Freeze, Launch, Pause, RestartScan, Sync};
use ScanDirection::{Forward, PingPong, Reverse};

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
    ];
    acts.extend(ChangeAt::ALL.map(Act::LaunchAt));
    let launches = [Pause, Launch, Freeze, RestartScan, Sync];
    acts.extend(launches.map(|action| Act::Launch(layer, action, false)));
    acts.extend([Forward, Reverse, PingPong].map(|dir| Act::DirTile(layer, dir, false)));
    let edits = [
        Edit::On(true),
        Edit::On(false),
        Edit::Columns(false),
        Edit::Unit(6),
        Edit::Unit(32),
        Edit::Dir(Reverse),
        Edit::Dir(PingPong),
        Edit::Sections(2),
        Edit::Repeat(true),
        Edit::ChangeAt(ChangeAt::Step),
        Edit::ChangeAt(ChangeAt::Beat),
        Edit::ChangeAt(ChangeAt::Bar),
    ];
    acts.extend(edits.map(|edit| Act::Scan(layer, edit)));
    acts
}

/// Sequencers that turn their pages, each at another speed.
fn sequencers(on: bool, at: ChangeAt) -> Band {
    [12, 8, 16, 6, 24, 4, 12, 32].map(|length| {
        let pages = Pages {
            advance: 3,
            size: (2, 2),
            count: 0,
            due: (1, 1),
            view: (1, 1),
        };
        let scan = Scan {
            on,
            columns: true,
            unit: length,
            dir: Forward,
            sections: 1,
            repeat: false,
            at,
        };
        ("sequencer", World::Pages(pages), scan, length)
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

fn every_choice(scanning: bool, at: ChangeAt) {
    // Launch At on the same moment, and on another one.
    let other = match at {
        ChangeAt::Step => ChangeAt::Bar,
        ChangeAt::Beat => ChangeAt::Step,
        ChangeAt::Bar => ChangeAt::Beat,
    };
    every_choice_after(None, None, sequencers(scanning, at), at);
    if scanning || triples() {
        every_choice_after(None, None, sequencers(scanning, at), other);
    }
}

fn every_choice_after(
    waits: Option<fn(usize) -> Act>,
    then: Option<Act>,
    band: Band,
    launch_at: ChangeAt,
) {
    let song = Told {
        external: false,
        route: Route::Menu,
        band,
    };
    let count = if triples() { 3 } else { 2 };
    for acts in songs(count, waits, then) {
        let mut script = vec![Act::LaunchAt(launch_at), Act::PlayKey];
        script.extend(acts);
        let case = format!("every {count} actions within a bar, launch at {launch_at:?}");
        assert_follows_the_docs(&case, &script, song);
    }
}

#[test]
fn every_pair_of_actions_within_a_bar_while_scanning_at_step() {
    every_choice(true, ChangeAt::Step);
}

#[test]
fn every_pair_of_actions_within_a_bar_while_scanning_at_beat() {
    every_choice(true, ChangeAt::Beat);
}

#[test]
fn every_pair_of_actions_within_a_bar_while_scanning_at_bar() {
    every_choice(true, ChangeAt::Bar);
}

#[test]
fn every_pair_of_actions_within_a_bar_without_a_scan_at_step() {
    every_choice(false, ChangeAt::Step);
}

#[test]
fn every_pair_of_actions_within_a_bar_without_a_scan_at_beat() {
    every_choice(false, ChangeAt::Beat);
}

#[test]
fn every_pair_of_actions_within_a_bar_without_a_scan_at_bar() {
    every_choice(false, ChangeAt::Bar);
}

/// With a change waiting for the bar on every layer already, and Launch At turned to `step` between
/// the two or left alone: what one of them leaves behind shows in the other.
fn every_choice_while_one_waits(scanning: bool, waits: fn(usize) -> Act) {
    for then in [None, Some(Act::LaunchAt(ChangeAt::Step))] {
        every_choice_after(
            Some(waits),
            then,
            sequencers(scanning, ChangeAt::Bar),
            ChangeAt::Bar,
        );
    }
}

#[test]
fn every_pair_of_actions_within_a_bar_while_a_scan_dir_of_the_launch_page_waits() {
    every_choice_while_one_waits(true, |layer| Act::DirTile(layer, Reverse, false));
}

#[test]
fn every_pair_of_actions_within_a_bar_while_a_scan_unit_waits() {
    every_choice_while_one_waits(true, |layer| Act::Scan(layer, Edit::Unit(3)));
}

#[test]
fn every_pair_of_actions_within_a_bar_while_a_step_rate_waits() {
    every_choice_while_one_waits(false, |layer| Act::Rate(layer, 2));
}

/// Scanning patterns, which start over for some settings, each paused at its next step.
#[test]
fn every_pair_of_actions_within_a_bar_on_paused_patterns() {
    let mut band = sequencers(true, ChangeAt::Bar);
    for (behavior, world, ..) in &mut band {
        (*behavior, *world) = ("euclid", World::Pattern { count: 0 });
    }
    let pause = |layer| Act::Launch(layer, Pause, false);
    every_choice_after(Some(pause), None, band, ChangeAt::Step);
}
