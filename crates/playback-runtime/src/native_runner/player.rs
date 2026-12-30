//! Who plays a key, a layer's step, a finger or a MIDI keyboard, and which of those a drain
//! leaves down. A key carries its `Player`, and an Arp's note its `ArpTurn`, for as long as it sounds
//! without looking inside them.

use super::link_arp_pool::TurnHolder;
use super::live_keys::LiveFinger;

/// Who plays a key, for a drain to tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Player {
    /// The layer whose Link plays it; None for a Notes In key.
    layer: Option<u8>,
    /// The smallest drain setting that leaves it down on any layer; None for a step's key.
    spared_from: Option<Spares>,
}

/// Whose turn an Arp's note is, for that one's release to end it and nothing another struck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ArpTurn {
    pub(super) layer: u8,
    pub(super) holder: TurnHolder,
    pub(super) finger: Option<LiveFinger>,
}

/// The keys a drain leaves down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Spares {
    #[default]
    Nothing,
    /// The live keys of layers without an Arp, as a pitch move that keeps an Arp's pools does.
    HeldLive,
    /// The Notes In keys, as a closing Trigger Gate does.
    Keyboard,
    /// Those, the fingers' keys and every other layer's own, as a pausing layer does.
    Live,
}

/// A drain of `layer`, which leaves the keys `spares` names down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Drain {
    pub(super) layer: u8,
    pub(super) spares: Spares,
}

impl Player {
    /// A MIDI keyboard's key.
    pub(super) fn keyboard() -> Self {
        Self {
            spared_from: Some(Spares::Keyboard),
            ..Self::default()
        }
    }

    pub(super) fn on_layer(self, layer: usize) -> Self {
        Self {
            layer: Some(layer as u8),
            ..self
        }
    }

    /// Pressed by a finger or a step's live tile, so its layer pausing leaves it down.
    pub(super) fn live(self) -> Self {
        Self {
            spared_from: Some(Spares::Live),
            ..self
        }
    }

    /// Who plays the turns an Arp strikes of this one's key: a finger's own key is not among
    /// them, so its layer pausing ends them.
    pub(super) fn arp_turn(self) -> Self {
        Self {
            spared_from: self.spared_from.filter(|from| *from != Spares::Live),
            ..self
        }
    }

    #[cfg(test)]
    pub(super) fn layer(self) -> Option<usize> {
        self.layer.map(usize::from)
    }

    pub(super) fn is_live(self) -> bool {
        self.spared_from == Some(Spares::Live)
    }
}

impl Drain {
    /// Whether it leaves down a key `player` plays.
    pub(super) fn leaves(self, player: Player) -> bool {
        player.spared_from.is_some_and(|from| self.spares >= from)
            || self.spares == Spares::Live && player.layer.is_some_and(|by| by != self.layer)
    }

    pub(super) fn leaves_nothing(self) -> bool {
        self.spares == Spares::Nothing
    }

    /// Whether it also ends the sounds of instruments that ignore note-offs.
    pub(super) fn cuts_all(self) -> bool {
        self.spares == Spares::Keyboard
    }
}
