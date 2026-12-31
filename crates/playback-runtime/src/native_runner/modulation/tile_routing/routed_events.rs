//! What routing hands on: the keys a step presses and releases, in order with its controls, and
//! the pads it hit or let go.

use crate::native_runner::held_keys::KeyEvent;
use crate::protocol::PadEvent;
use platform_core::MusicalEvent;

/// What routing sends on: note-ons and note-offs as key presses and releases, played through the
/// held keys when they sound, and everything else on its output lane.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::native_runner) struct RoutedMusicalEvents {
    pub(in crate::native_runner) audio: Vec<MusicalEvent>,
    pub(in crate::native_runner) midi: Vec<MusicalEvent>,
    pub(in crate::native_runner) pads: Vec<PadEvent>,
    pub(in crate::native_runner) keys: Vec<KeyEvent>,
}

impl RoutedMusicalEvents {
    pub(in crate::native_runner) fn is_empty(&self) -> bool {
        self.audio.is_empty()
            && self.midi.is_empty()
            && self.pads.is_empty()
            && self.keys.is_empty()
    }

    pub(in crate::native_runner) fn extend(&mut self, other: RoutedMusicalEvents) {
        self.audio.extend(other.audio);
        self.midi.extend(other.midi);
        self.pads.extend(other.pads);
        self.keys.extend(other.keys);
    }

    #[cfg(test)]
    pub(in crate::native_runner) fn presses(
        &self,
    ) -> impl Iterator<Item = &crate::native_runner::held_keys::KeyPress> {
        self.keys.iter().filter_map(|event| match event {
            KeyEvent::Press(press, _) => Some(press),
            _ => None,
        })
    }

    /// What each press sounds as, in order, before the held keys merge or strike any again.
    #[cfg(test)]
    pub(in crate::native_runner) fn pressed_sounds(&self) -> Self {
        let mut sounds = Self::default();
        for event in &self.keys {
            if let KeyEvent::Press(press, Some(sound)) = event {
                sound.start_into(press.length_ms, &mut sounds);
            }
        }
        sounds
    }

    #[cfg(test)]
    pub(in crate::native_runner) fn pad_hits(&self) -> Vec<crate::protocol::PadHit> {
        self.pads
            .iter()
            .filter_map(|event| event.hit().cloned())
            .collect()
    }

    /// Sounds the presses and releases as an instrument that holds no key yet plays them.
    #[cfg(test)]
    pub(in crate::native_runner) fn sounded(
        self,
        instruments: &[crate::native_runner::NativeInstrumentSlot],
    ) -> Self {
        self.sounded_through(&mut Default::default(), instruments)
    }

    /// Sounds the presses, releases and filter values through the keys `held` holds.
    #[cfg(test)]
    pub(in crate::native_runner) fn sounded_through(
        mut self,
        held: &mut crate::native_runner::held_keys::HeldKeys,
        instruments: &[crate::native_runner::NativeInstrumentSlot],
    ) -> Self {
        let land = |press: &crate::native_runner::held_keys::KeyPress| {
            crate::native_runner::note_gate::land_press(press, instruments, 120.0)
        };
        for key in std::mem::take(&mut self.keys) {
            match key {
                KeyEvent::Control(control) => {
                    let mut filters = crate::native_runner::slot_control::SlotFilters::default();
                    filters.send(control, instruments, &mut self);
                }
                key => held.play([key], land, |_, _| false, &mut self),
            }
        }
        self
    }
}
