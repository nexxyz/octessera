//! What a layer's Link sends its Delay queue and its Arp: the presses and releases it hands to
//! the instruments, with what only Link needs of each, and the controls between them.

use super::held_keys::{KeyEvent, KeyPress, KeyRelease};
use super::link_arp_pool::ArpGap;
use super::live_keys::LiveTile;
use super::slot_control::SlotControl;
use platform_core::{grid_index, TileTriggerIntent};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum LinkEvent {
    Press(LinkPress),
    Release(LinkRelease),
    /// What a tile's lanes move on its slot, which rides with the press right after it.
    Control(SlotControl),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct LinkPress {
    pub(super) key: KeyPress,
    /// What its tile says of it, which an Arp turn plays again at the lanes as they are then.
    pub(super) intent: TileTriggerIntent,
    /// The tile that holds it down live; None for a step's press.
    pub(super) live_tile: Option<LiveTile>,
    /// While its layer's Arp is on, its place among its event's Retrig hits: each earlier hit
    /// keeps the key in its Arp pool for the Arp Gate of the gap, the last until its Off. None
    /// for a press with no Retrig copies.
    pub(super) arp_gap: Option<ArpGap>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LinkRelease {
    pub(super) key: KeyRelease,
    /// The live tile that let go, for an Arp pool to let only its key go; None for a step's Off.
    pub(super) live_tile: Option<LiveTile>,
}

impl LinkPress {
    /// The tile its On came from, whose Off drops it while it waits for its Delay or Retrig.
    pub(super) fn tile(&self) -> usize {
        grid_index(self.intent.x, self.intent.y)
    }
}

impl LinkRelease {
    /// The tile its Off came from.
    pub(super) fn tile(&self) -> usize {
        self.key.pad.index()
    }
}

impl LinkEvent {
    pub(super) fn is_control(&self) -> bool {
        matches!(self, Self::Control(..))
    }

    pub(super) fn press(&self) -> Option<&LinkPress> {
        match self {
            Self::Press(press) => Some(press),
            _ => None,
        }
    }
}

impl From<LinkRelease> for KeyEvent {
    fn from(release: LinkRelease) -> Self {
        Self::Release(release.key, None)
    }
}

impl From<LinkEvent> for KeyEvent {
    fn from(event: LinkEvent) -> Self {
        match event {
            LinkEvent::Press(press) => Self::Press(press.key, None),
            LinkEvent::Release(release) => release.into(),
            LinkEvent::Control(control) => Self::Control(control),
        }
    }
}

/// Names `layer` as the one that plays each press of `events`.
pub(super) fn tag_layer(events: &mut [LinkEvent], layer: usize) {
    for event in events {
        if let LinkEvent::Press(press) = event {
            press.key.player = press.key.player.on_layer(layer);
        }
    }
}
