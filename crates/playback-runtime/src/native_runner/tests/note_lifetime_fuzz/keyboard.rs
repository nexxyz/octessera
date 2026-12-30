//! The fuzz's MIDI keyboards, one a layer: keys on tiles nobody holds and on tiles a finger does,
//! the wheels, the pedal, All Notes Off, Reset All Controllers and MIDI In moving to another port.

use super::super::*;
use super::changes::CHANGED;
use super::setup::{KEYS_LAYERS, LIFE};
use super::{Run, TILES};
use crate::runtime::{MidiControlChange, CHANNEL_PRESSURE, PITCH_BEND};
use std::collections::BTreeSet;

/// The layers a keyboard plays; the plain layer's tiles stay the script's own.
const PLAYED: [usize; 6] = [
    CHANGED[0], CHANGED[1], CHANGED[2], CHANGED[3], CHANGED[4], LIFE,
];

impl Run {
    pub(super) fn hands_on_keyboard(&mut self, at: &str) {
        self.check_keys(at, true);
        let layer = PLAYED[self.rng.below(PLAYED.len() as u64) as usize];
        match self.rng.below(20) {
            0..=5 => self.notes_in_key(at),
            6..=9 => self.key_on_a_held_tile(at),
            10..=12 => self.pedal(at, layer, !self.pedals[layer]),
            13 => self.all_notes_off(at, layer),
            14 => {
                self.keyboard_cc(at, layer, 121, 0);
                assert_eq!(self.runner.layers[layer].wheels, Default::default(), "{at}");
            }
            16.. => {
                let wheel = [PITCH_BEND, 1, CHANNEL_PRESSURE][self.rng.below(3) as usize];
                let value = self.rng.below(128) as u8;
                self.keyboard_cc(at, layer, wheel, value);
            }
            _ => {
                self.runner.let_keyboard_go();
                self.keyboard.clear();
                self.pedals = [false; LAYER_COUNT];
                self.hear_let_go(at);
                assert_eq!(self.runner.wheel_bends(), [0.0; INSTRUMENT_COUNT], "{at}");
            }
        }
        self.check_keyboard_holds(at);
    }

    /// A keyboard key: half the time one that is down goes up, else a new one comes down.
    pub(super) fn notes_in_key(&mut self, at: &str) {
        let down = self.keyboard.iter().copied().collect::<Vec<_>>();
        if !down.is_empty() && self.rng.chance(50) {
            let (channel, note) = down[self.rng.below(down.len() as u64) as usize];
            self.notes_in(at, channel, note, 0);
        } else {
            // A channel is its layer; the plain layer's stays its own.
            let channel = CHANGED[self.rng.below(CHANGED.len() as u64) as usize] as u8;
            let note = 48 + self.rng.below(24) as u8;
            self.notes_in(at, channel, note, 100);
        }
    }

    /// The echo of a note-off this runtime sent: a key-up of a key `slot` holds but the keyboard on
    /// that channel never pressed, which releases nothing.
    pub(super) fn echo(&mut self, at: &str, slot: u8) {
        let held = self.runner.held_keys.held(slot);
        if held.is_empty() {
            return;
        }
        let pitch = held[self.rng.below(held.len() as u64) as usize];
        if !self.keyboard.contains(&(slot, pitch)) {
            self.midi_note(at, slot, pitch, 0);
        }
    }

    /// More keys than the grid has tiles, down at once on a Hold Synth and let up right after: each
    /// presses the tile nearest to it, so several keys share a tile, and none is left held by them.
    pub(super) fn chord(&mut self, at: &str) {
        let hold_synth = |instrument: &NativeInstrumentSlot| {
            instrument.kind == InstrumentType::Synth
                && instrument.note_behavior == NoteBehavior::Hold
        };
        // A channel is its layer: each but the plain layer whose hands play a Hold Synth, with no
        // Arp and an Intensity that plays a key at 100.
        for layer in CHANGED {
            let link = &self.runner.layers[layer].link;
            let slot = link.live_target();
            if !slot.is_some_and(|slot| hold_synth(&self.runner.instruments[slot]))
                || link.arp.mode != ArpMode::None
                || link.intensity.scale().level(100) == 0
            {
                continue;
            }
            for note in 30..100 {
                self.notes_in(at, layer as u8, note, 100);
            }
            let keys = self.runner.tile_holders.keys_down(layer);
            let tiles = keys.map(|(_, tile)| tile).collect::<BTreeSet<_>>();
            for note in 30..100 {
                self.notes_in(at, layer as u8, note, 0);
            }
            assert_eq!(self.runner.tile_holders.keys_down(layer).count(), 0, "{at}");
            self.counts.chords += usize::from(tiles.len() > 4);
        }
    }

    /// A key on the pitch of a tile a finger holds and the keyboard chooses for it, which joins it
    /// there on a layer whose instrument plays notes; with none, a finger on a key's tile.
    fn key_on_a_held_tile(&mut self, at: &str) {
        self.forget_pitches();
        let held = (0..(KEYS_LAYERS - 1) * TILES)
            .map(|index| (index / TILES, index % TILES))
            .filter(|(layer, tile)| self.lit[*layer][*tile])
            .filter_map(|(layer, tile)| {
                let pitch = self.pitch_of(layer, tile)?;
                let chosen = self.runner.layers[layer].engine.tile_for_note(pitch);
                (chosen == Some(tile)).then_some((layer, pitch))
            })
            .collect::<Vec<_>>();
        if held.is_empty() {
            self.finger_on_a_keyed_tile(at);
            return;
        }
        let (layer, pitch) = held[self.rng.below(held.len() as u64) as usize];
        let offset = self.runner.play_transpose_offset_for_layer(layer);
        let Ok(note) = u8::try_from(i16::from(pitch) + i16::from(offset)) else {
            return;
        };
        self.notes_in(at, layer as u8, note, 100);
        let joined = (self.runner.tile_holders.keys_down(layer))
            .any(|(key, tile)| key == note && self.lit[layer][tile]);
        self.counts.shared_tiles += usize::from(joined);
    }

    /// A finger on a dark tile a key holds, pressed first where none is.
    fn finger_on_a_keyed_tile(&mut self, at: &str) {
        let layer = self.rng.below(KEYS_LAYERS as u64 - 1) as usize;
        if self.runner.tile_holders.keys_down(layer).next().is_none() {
            let note = 48 + self.rng.below(24) as u8;
            self.notes_in(at, layer as u8, note, 100);
        }
        let keyed = (0..KEYS_LAYERS - 1).find_map(|layer| {
            let mut keys = self.runner.tile_holders.keys_down(layer);
            keys.find_map(|(_, tile)| (!self.lit[layer][tile]).then_some((layer, tile)))
        });
        if let Some((layer, tile)) = keyed {
            self.set_tile(at, layer, tile, true, self.step);
            self.counts.shared_tiles += 1;
        }
    }

    fn keyboard_cc(&mut self, at: &str, layer: usize, controller: u8, value: u8) {
        let change = MidiControlChange {
            channel: layer as u8,
            controller,
            value,
            detail: 0,
        };
        let messages = self.runner.send_midi_control_change(change).unwrap();
        self.hear(at, &messages);
        if [64, 121].contains(&controller) {
            self.pedals[layer] = controller == 64 && value >= 64;
        }
        self.unsettle(false);
    }

    /// The wheels that bend `slot` come back to their middle.
    pub(super) fn center_wheels_on(&mut self, at: &str, slot: usize) {
        for layer in PLAYED {
            if self.runner.wheel_bends()[slot] != 0.0 {
                self.keyboard_cc(at, layer, PITCH_BEND, 64);
                self.keyboard_cc(at, layer, 1, 64);
            }
        }
        assert_eq!(self.runner.wheel_bends()[slot], 0.0, "{at}");
    }

    fn pedal(&mut self, at: &str, layer: usize, down: bool) {
        self.keyboard_cc(at, layer, 64, if down { 127 } else { 0 });
    }

    fn all_notes_off(&mut self, at: &str, layer: usize) {
        let messages = self.runner.send_all_notes_off(layer as u8).unwrap();
        self.hear(at, &messages);
        self.keyboard
            .retain(|(channel, _)| usize::from(*channel) != layer);
        self.pedals[layer] = false;
        self.unsettle(false);
    }

    fn hear_let_go(&mut self, at: &str) {
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(at, &messages);
        self.unsettle(false);
    }

    /// Every key and pedal comes up.
    pub(super) fn lift_keyboard(&mut self, at: &str) {
        for (channel, note) in self.keyboard.clone() {
            self.notes_in(at, channel, note, 0);
        }
        for layer in 0..LAYER_COUNT {
            if self.pedals[layer] {
                self.pedal(at, layer, false);
            }
        }
    }

    fn key_or_finger(&self, layer: usize, tile: usize) -> bool {
        let mut fingers = self.runner.tile_holders;
        let mut keys = self.runner.tile_holders.keys_down(layer);
        fingers.keyboard_up(layer);
        keys.any(|(_, held)| held == tile) || fingers.holds(layer, tile)
    }

    /// Whether the script's keyboard holds `tile` of `layer`, by a key it holds down or its pedal.
    pub(super) fn keyboard_holds(&self, layer: usize, tile: usize) -> bool {
        let holders = &self.runner.tile_holders;
        holders
            .keys_down(layer)
            .any(|(note, held)| held == tile && self.keyboard.contains(&(layer as u8, note)))
            || self.pedals[layer] && holders.holds(layer, tile)
    }

    /// Every tile the runner takes as held by a keyboard has a key or pedal the script holds down.
    pub(super) fn check_keyboard_holds(&mut self, at: &str) {
        for layer in 0..LAYER_COUNT {
            for (note, tile) in self.runner.tile_holders.keys_down(layer) {
                assert!(
                    self.keyboard.contains(&(layer as u8, note)),
                    "{at}: layer {layer}'s tile {tile} is held by key {note}, which is up"
                );
            }
            let left = |tile: &usize| {
                self.runner.tile_holders.holds(layer, *tile) && !self.key_or_finger(layer, *tile)
            };
            let left = (0..TILES).filter(left).count();
            assert!(
                left == 0 || self.pedals[layer],
                "{at}: layer {layer}'s pedal is up"
            );
            self.counts.sustained += left;
        }
    }
}
