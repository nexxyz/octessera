//! The scan line as the docs tell it: a pass listed step by step, each step a section, a place along
//! it and the way the line was going.

use super::act::Scan;
use super::ScanDirection::{Forward, PingPong, Reverse};
use super::{ScanDirection, GRID_HEIGHT, GRID_WIDTH};

pub(super) const SPAN: usize = GRID_WIDTH;

pub(super) type Place = (usize, usize, bool);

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

/// The step a line that takes step `next` goes on with once it is turned to `to`, having read
/// `came` last: it stands past that column the way it came, so turned round it reads it again, and
/// a line that has read nothing starts at the first step. `ping-pong` goes on the way it came.
pub(super) fn turned(scan: &Scan, next: u64, came: Option<Place>, to: ScanDirection) -> u64 {
    let Some((section, along, back)) = came else {
        return 0;
    };
    let edge = along + usize::from(!back);
    let lap = SPAN * scan.sections;
    let at = match to {
        Forward => section * SPAN + edge,
        Reverse => 2 * lap - section * SPAN - edge,
        PingPong if back => 2 * SPAN * (section + 1) - edge,
        PingPong => 2 * SPAN * section + edge,
    };
    let len = pass_len(&Scan { dir: to, ..*scan });
    next + (at as u64 + len - next % len) % len
}

/// The note each of `tiles` plays, as steps from the layer's first one: one more a column and three more
/// a grid row, a later section with the first one's places while the mapping repeats.
pub(super) fn lane_notes(scan: &Scan, tiles: &[usize]) -> Vec<u8> {
    let note = |tile: &usize| {
        let (mut x, mut y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
        if scan.on && scan.repeat {
            match scan.columns {
                true => y %= GRID_HEIGHT / scan.sections,
                false => x %= GRID_WIDTH / scan.sections,
            }
        }
        (x + 3 * y) as u8
    };
    tiles.iter().map(note).collect()
}
