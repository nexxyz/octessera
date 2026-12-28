//! The scan line as the docs tell it: a pass listed step by step, each step a section, a place along
//! it and the way the line was going.

use super::act::Scan;
use super::ScanDirection::{Forward, PingPong, Reverse};
use super::{GRID_HEIGHT, GRID_WIDTH};

pub(super) const SPAN: usize = GRID_WIDTH;

type Place = (usize, usize, bool);

/// `forward` runs through the first section, then the next; `reverse` runs the same steps
/// backwards; `ping-pong` runs each section out and back before the next one.
fn pass(scan: &Scan) -> Vec<Place> {
    let out = |section: usize| (0..SPAN).map(move |along| (section, along, false));
    let back = |section: usize| (0..SPAN).rev().map(move |along| (section, along, true));
    let sections = 0..scan.sections;
    match scan.dir {
        Forward => sections.flat_map(out).collect(),
        Reverse => sections.rev().flat_map(back).collect(),
        PingPong => sections
            .flat_map(|section| out(section).chain(back(section)))
            .collect(),
    }
}

pub(super) fn pass_len(scan: &Scan) -> u64 {
    let ways = if scan.dir == PingPong { 2 } else { 1 };
    (SPAN * scan.sections * ways) as u64
}

pub(super) fn place(scan: &Scan, line: u64) -> Place {
    pass(scan)[(line % pass_len(scan)) as usize]
}

/// The tiles under the line at its step `line`, in grid order.
pub(super) fn tiles(scan: &Scan, line: u64) -> Vec<usize> {
    let (section, along, _) = place(scan, line);
    let width = SPAN / scan.sections;
    let across = section * width..(section + 1) * width;
    let mut tiles = across
        .map(|across| match scan.columns {
            true => across * GRID_WIDTH + along,
            false => along * GRID_WIDTH + across,
        })
        .collect::<Vec<_>>();
    tiles.sort_unstable();
    tiles
}

/// The step a line that plays `line` next goes on with once `scan` runs in direction `to`: it turns
/// round where it is, or starts to ping-pong going on the way it was going.
pub(super) fn turned(scan: &Scan, line: u64, to: super::ScanDirection) -> u64 {
    let Some(last) = line.checked_sub(1) else {
        return 0;
    };
    let (section, along, back) = place(scan, last);
    let after = Scan { dir: to, ..*scan };
    let at = pass(&after)
        .iter()
        .position(|one| (one.0, one.1) == (section, along) && (to != PingPong || one.2 == back))
        .unwrap() as u64;
    let len = pass_len(&after);
    last - last % len + at + 1
}

/// The note tile `tile` plays: 36 for the first one and one more for each next, a later section
/// with the first one's places while the mapping repeats.
pub(super) fn note(scan: &Scan, tile: usize) -> u8 {
    let (mut x, mut y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
    if scan.on && scan.repeat {
        match scan.columns {
            true => y %= GRID_HEIGHT / scan.sections,
            false => x %= GRID_WIDTH / scan.sections,
        }
    }
    36 + (y * GRID_WIDTH + x) as u8
}
