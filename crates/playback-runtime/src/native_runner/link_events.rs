//! What a layer's Link sends its Delay queue and its Arp: the presses and releases it hands to
//! the instruments, with what only Link needs of each, and the controls between them.

use super::held_keys::{KeyEvent, KeyPress, KeyRelease, Sound};
use super::link_arp_pool::ArpGap;
use super::live_keys::LiveFinger;
use super::slot_control::{ControlPlace, SlotControl};
use platform_core::TileTriggerIntent;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum LinkEvent {
    Press(LinkPress),
    Release(LinkRelease),
    /// What a tile's lanes move on its slot, which rides with the press right after it.
    Control(SlotControl, ControlPlace),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct LinkPress {
    pub(super) key: KeyPress,
    pub(super) sound: Sound,
    pub(super) source: PressSource,
    /// The tile its On came from, or on a scan the lane, whose Off drops it while it waits for
    /// its Delay or Retrig; None for Notes In and events with no tile.
    pub(super) origin: Option<u8>,
    /// The finger or Notes In key that holds it down; None for a step's press.
    pub(super) finger: Option<LiveFinger>,
    /// While its layer's Arp is on, its place among its event's Retrig hits: each earlier hit
    /// keeps the key in its Arp pool for the Arp Gate of the gap, the last until its Off. None
    /// for a press with no Retrig copies.
    pub(super) arp_gap: Option<ArpGap>,
}

/// What an Arp turn plays a key from again, at the lanes as they are then.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum PressSource {
    Tile(TileTriggerIntent),
    /// A Notes In key, at this velocity.
    Keyboard(u8),
    /// An event that names no tile, which comes back as it landed.
    Event,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LinkRelease {
    pub(super) key: KeyRelease,
    /// The voice its pad played when it was routed, or none for every voice.
    pub(super) voice: Option<u8>,
    /// The tile its Off came from, or on a scan the lane, as a press's origin.
    pub(super) tile: Option<u8>,
    /// The finger or Notes In key that let go, for an Arp pool to let only its key go; None for
    /// a step's Off.
    pub(super) finger: Option<LiveFinger>,
}

impl LinkPress {
    pub(super) fn name_origin(&mut self, origin: u8) {
        self.origin = Some(origin);
        #[cfg(test)]
        {
            self.key.player.tile = self.origin;
        }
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
        Self::Release(release.key, release.voice)
    }
}

impl From<LinkEvent> for KeyEvent {
    fn from(event: LinkEvent) -> Self {
        match event {
            LinkEvent::Press(press) => Self::Press(press.key, press.sound),
            LinkEvent::Release(release) => release.into(),
            LinkEvent::Control(control, place) => Self::Control(control, place),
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
