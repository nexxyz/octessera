//! Notes from a MIDI keyboard on channel n (1-8) press layer Ln's tiles as a finger does, with the
//! key's velocity as the press's intensity, and its sustain pedal (CC 64) keeps tiles down. Link
//! chooses the tile: the one whose note is nearest to the key's, or on a Sampler, Drum or MIDI Drum
//! the one whose pad plays the key. The tile stays the key's until its key-up, whatever changes in
//! between. A key no tile answers to does nothing, and so do channels 9-16.

use super::midi_note_pads::pads_for_key;
use super::native_layer::NativeLayer;
use super::pad::Pad;
use super::tile_holders::TileSet;
use super::{NativeRunner, GRID_WIDTH, LAYER_COUNT};
use crate::protocol::RunnerMessage;
use crate::runtime::{MidiControlChange, MidiNote};
use platform_core::DeviceInput;

pub(super) const SUSTAIN_PEDAL: u8 = 64;

impl NativeRunner {
    /// A note `PlaybackRuntime` recognized as the echo of one it sent never reaches here.
    pub(super) fn send_midi_note(&mut self, note: MidiNote) -> Result<Vec<RunnerMessage>, String> {
        let layer = usize::from(note.channel);
        if layer >= LAYER_COUNT {
            return self.messages_without_snapshot();
        }
        let plays = self.midi.enabled && self.midi.notes_in && note.velocity > 0;
        let tile = plays.then(|| self.tile_for_key(layer, note.note)).flatten();
        if let Some(left) = self.tile_holders.key(layer, note.note, tile) {
            self.let_tile_go_silently(layer, left)?;
        }
        let mut messages = Vec::new();
        if let Some(tile) = tile {
            self.mark_fast_autosave_dirty();
            self.show_keyed_tiles(layer);
            let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
            let press = DeviceInput::GridPress { x, y };
            let result = self.layer_engine_input_result(layer, press, Some(note.velocity))?;
            messages = self.layer_input_result_messages(layer, result)?;
        }
        messages.extend(self.messages_without_snapshot()?);
        Ok(messages)
    }

    /// The tile the key `note` presses on `layer`: on a Tile On instrument that plays pads the
    /// lowest whose own pad plays the key when pressed, else the one whose note is nearest to it,
    /// as it sounds under the layer's Play Transpose or with In Transp. on as it is mapped.
    fn tile_for_key(&self, layer: usize, note: u8) -> Option<usize> {
        let NativeLayer { link, engine, .. } = &self.layers[layer];
        let instrument = self.instruments.get(link.activate.slot);
        if let Some(instrument) = instrument.filter(|instrument| instrument.kind.plays_pads()) {
            return pads_for_key(instrument, note)
                .filter(|pad| link.mapping_tile(pad.tile()) == pad.tile())
                .filter(|pad| engine.plays_tile(pad.index()))
                .min()
                .map(Pad::index);
        }
        let offset = match self.midi.notes_in_transpose {
            true => 0,
            false => self.play_transpose_offset_for_layer(layer),
        };
        let mapped = u8::try_from(i16::from(note) - i16::from(offset)).ok()?;
        engine.tile_for_note(mapped)
    }

    /// A pedal move on its channel: down keeps the layer's tiles that are let go down, up lets
    /// them go.
    pub(super) fn move_sustain_pedal(&mut self, change: &MidiControlChange) -> Result<(), String> {
        let layer = usize::from(change.channel);
        if !self.midi.notes_in || layer >= LAYER_COUNT {
            return Ok(());
        }
        if change.value >= 64 {
            self.tile_holders.pedal_down(layer);
            return Ok(());
        }
        self.lift_sustain_pedal(change.channel)
    }

    /// Reset All Controllers, or its own move, brings the pedal on `channel` up.
    pub(super) fn lift_sustain_pedal(&mut self, channel: u8) -> Result<(), String> {
        let layer = usize::from(channel);
        if layer >= LAYER_COUNT {
            return Ok(());
        }
        let left = self.tile_holders.pedal_up(layer);
        self.let_tiles_go(layer, &left)
    }

    /// A keyboard's All Notes Off on `channel` lets go of what its keys and pedal hold there.
    pub(super) fn send_all_notes_off(&mut self, channel: u8) -> Result<Vec<RunnerMessage>, String> {
        let layer = usize::from(channel);
        if layer < LAYER_COUNT {
            let left = self.tile_holders.keyboard_up(layer);
            self.let_tiles_go(layer, &left)?;
        }
        self.messages_without_snapshot()
    }

    /// The keyboard is gone, as when Notes In turns off or MIDI In moves to another port: what its
    /// keys and pedals hold is let go on every layer.
    pub(super) fn let_keyboard_go(&mut self) {
        self.release_thru_controls();
        self.reset_keyboard_bend(None);
        for layer in 0..LAYER_COUNT {
            let left = self.tile_holders.keyboard_up(layer);
            self.let_tiles_go_or_say(layer, &left);
        }
    }

    /// Panic lets go of every tile, whatever holds it, as the way out of a key-up that never came.
    pub(super) fn let_every_tile_go(&mut self) {
        for layer in 0..LAYER_COUNT {
            let left = self.tile_holders.all_up(layer);
            self.let_tiles_go_or_say(layer, &left);
        }
    }

    fn let_tiles_go_or_say(&mut self, layer: usize, tiles: &TileSet) {
        if let Err(error) = self.let_tiles_go(layer, tiles) {
            self.show_toast(error);
        }
    }

    fn let_tiles_go(&mut self, layer: usize, tiles: &TileSet) -> Result<(), String> {
        for tile in (0..tiles.len()).filter(|tile| tiles[*tile]) {
            self.let_tile_go_silently(layer, tile)?;
        }
        Ok(())
    }

    /// Lets `tile` of `layer` go; what that plays goes out with the next messages.
    fn let_tile_go_silently(&mut self, layer: usize, tile: usize) -> Result<(), String> {
        let released = self.let_tile_go(layer, tile)?;
        self.pending_note_offs.extend(released);
        self.show_keyed_tiles(layer);
        Ok(())
    }

    /// The grid shows `layer`'s tiles, which a key moved without a snapshot of its own.
    fn show_keyed_tiles(&mut self, layer: usize) {
        if layer == self.active_layer_index {
            self.display.transients.mark_presentation_due();
        }
    }
}
