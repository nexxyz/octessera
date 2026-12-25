//! Notes from a MIDI keyboard on channel n (1-8) play layer Ln live, through the same live keys a
//! finger presses: on its Live Inst, with its Arp and the Retrig of the Delay Stamp on the tile the
//! layer's mapping plays the note on (the one its Looper records) while the key is down, at the
//! key's own note, with its velocity as the intensity the layer's Intensity Amount, Offset and
//! lanes play, and through the layer's Play Transpose only with Notes In Transpose on. The layer's Looper, while overdubbing, records them as tile presses. Channels 9-16 play
//! nothing.

use super::held_keys::{KeyEvent, KeyPress};
use super::live_keys::LiveFinger;
use super::midi_note_sound::keyboard_sound;
use super::modulation::tile_routing::{
    holds_keys, lane_controls, note_off_cuts, shape_press_velocity,
};
use super::modulation::{shape_routed_velocities, RoutedMusicalEvents};
use super::pad::Pad;
use super::LAYER_COUNT;
use super::{ArpMode, InstrumentType, NativeLinkIntensity, NativeRunner};
use crate::protocol::RunnerMessage;
use crate::runtime::MidiNote;
use platform_core::{grid_index, WaitingOffs};

/// A keyboard key down that sounds, until its note-off, Notes In turning off, a drain of its
/// layer, Stop, Panic or a patch load lets it up.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct HeldKeyboardNote {
    /// The channel it came on, which is its layer.
    layer: u8,
    note: u8,
    /// The slot it sounds on.
    slot: u8,
    /// The tile the layer's Looper recorded the press on.
    recorded_tile: Option<u8>,
    /// Its key is up but the sustain pedal on its channel holds it.
    pub(super) sustained: bool,
}

impl HeldKeyboardNote {
    pub(super) fn layer(&self) -> u8 {
        self.layer
    }

    pub(super) fn note(&self) -> u8 {
        self.note
    }

    pub(super) fn slot(&self) -> u8 {
        self.slot
    }
}

impl NativeRunner {
    /// A note `PlaybackRuntime` recognized as the echo of one it sent never reaches here.
    pub(super) fn send_midi_note(&mut self, note: MidiNote) -> Result<Vec<RunnerMessage>, String> {
        let layer = usize::from(note.channel);
        let plays = self.midi.enabled && self.midi.notes_in && layer < LAYER_COUNT;
        // A key pressed while Notes In played still lets up after Notes In stops; a key-up of a
        // key Notes In never pressed, such as the echo of a note-off this runtime sent, releases
        // nothing.
        let sustained = self
            .sustain_down
            .get(usize::from(note.channel))
            .copied()
            .unwrap_or(false);
        // As a key-up, a key its layer's Intensity plays at 0 lets up its own note and plays none.
        let level = self.layers.get(layer).map_or(note.velocity, |layer| {
            layer.link.intensity.level(note.velocity)
        });
        let silent = note.velocity == 0 || level == 0;
        let mut routed = if silent && sustained {
            self.sustain_keyboard_note(note.channel, note.note)
        } else {
            self.let_up_keyboard_note(note.channel, note.note)
        };
        let mut messages = Vec::with_capacity(4);
        let mut moved_slots = false;
        if !silent && plays {
            match self.play_keyboard_note(note) {
                Ok(Some(played)) => {
                    routed.extend(played);
                    // As at a live press, the key's modulation lands after its notes.
                    moved_slots = self.apply_key_intensity(layer, level);
                }
                Ok(None) => {}
                Err(error) => {
                    self.sound_keys(&mut routed);
                    self.pending_note_offs.extend(routed);
                    return Err(error);
                }
            }
        }
        self.sound_keys(&mut routed);
        if moved_slots {
            self.append_music_first_audio_commands(&mut messages);
            self.append_pending_transpose_note_offs(&mut messages);
        }
        if !routed.is_empty() {
            let now = self.display.transients.now();
            self.display.transients.trigger_event_dot(now);
            self.push_event_messages(&mut messages, routed);
        }
        messages.extend(self.messages_without_snapshot()?);
        Ok(messages)
    }

    /// A keyboard's All Notes Off on `channel` lets up every key still down on that channel.
    pub(super) fn send_all_notes_off(&mut self, channel: u8) -> Result<Vec<RunnerMessage>, String> {
        if let Some(down) = self.sustain_down.get_mut(usize::from(channel)) {
            *down = false;
        }
        let notes = self
            .keyboard_notes
            .iter()
            .filter(|held| held.layer == channel)
            .map(|held| held.note)
            .collect::<Vec<_>>();
        let mut routed = RoutedMusicalEvents::default();
        for note in notes {
            routed.extend(self.let_up_keyboard_note(channel, note));
        }
        self.sound_keys(&mut routed);
        let mut messages = Vec::new();
        self.push_event_messages(&mut messages, routed);
        messages.extend(self.messages_without_snapshot()?);
        Ok(messages)
    }

    /// Puts the key down on its layer's Live Inst: held until its key-up on a Hold slot or a
    /// MIDI Drum, otherwise played like a One-Shot Link note (its Gate, or the whole sample).
    /// None when its layer plays nothing for the key.
    fn play_keyboard_note(
        &mut self,
        note: MidiNote,
    ) -> Result<Option<RoutedMusicalEvents>, String> {
        let layer = usize::from(note.channel);
        let offset = if self.midi.notes_in_transpose {
            self.play_transpose_offset_for_layer(layer)
        } else {
            0
        };
        let heard = (i16::from(note.note) + i16::from(offset)).clamp(0, 127) as u8;
        let link = &self.layers[layer].link;
        let velocity = key_velocity(&link.intensity, note.velocity);
        let sounding = link.live_target().and_then(|slot| {
            let instrument = self.instruments.get(slot)?;
            let (sound, pad) = keyboard_sound(
                &self.instruments,
                slot as u8,
                MidiNote { velocity, ..note },
                offset,
                self.midi.notes_thru,
            )?;
            // A MIDI Drum forwards the key as played; every other slot plays it as a Link note.
            let holds = instrument.kind == InstrumentType::MidiDrum || holds_keys(instrument);
            let cuts = holds || note_off_cuts(instrument);
            Some((slot as u8, instrument.kind, sound, pad, cuts))
        });
        // A key its layer plays nothing for is not recorded either.
        let Some((slot, kind, sound, pad, cuts)) = sounding else {
            return Ok(None);
        };
        // Another layer takes its Link at its own steps; a key takes it now, and a drain waiting
        // for the layer's step lands first, as at a grid press, so it ends the keys before this
        // one instead of this one at the step.
        if layer != self.active_layer_index {
            let profile = self.interpretation_profile_for_layer(layer);
            let mapping = self.mapping_config_for_layer(layer);
            let engine = &mut self.layers[layer].engine;
            engine.set_interpretation_profile(profile);
            engine.set_mapping_config(mapping);
        }
        let tile = self.keyboard_tile(layer, heard, pad);
        let (recorded_tile, waiting) = self.record_keyboard_press(layer, tile, note.velocity)?;
        let mut played = self.take_layer_drain(layer);
        let release = KeyEvent::release(slot, note.note, sound.pad_voice());
        // A drum key records as a tap: the Looper has its press and release at once.
        let recorded_tile = if kind == InstrumentType::Drum {
            self.record_keyboard_release(layer, recorded_tile);
            None
        } else {
            recorded_tile
        };
        self.keyboard_notes.push(HeldKeyboardNote {
            layer: note.channel,
            note: note.note,
            slot,
            recorded_tile,
            sustained: false,
        });
        match self.end_waiting_link_offs(layer, waiting) {
            Ok(ended) => played.extend(ended),
            Err(error) => {
                self.sound_keys(&mut played);
                self.pending_note_offs.extend(played);
                return Err(error);
            }
        }
        let press = KeyPress {
            slot,
            pitch: note.note,
            sound,
            length_ms: None,
            holds: kind == InstrumentType::MidiDrum,
            cuts,
            lane_source: None,
            origin: None,
            keyboard: Some(note.velocity),
            arp_gap: None,
            #[cfg(test)]
            layer: None,
            #[cfg(test)]
            live: false,
        };
        let link = &self.layers[layer].link;
        // The lane values ride with the press; the Arp sends them with each of its turns instead.
        let mut keys = match link.arp.mode {
            ArpMode::None => lane_controls(&press, &self.instruments, link),
            _ => Vec::new(),
        };
        keys.push(KeyEvent::Press(press));
        let mut down = RoutedMusicalEvents {
            keys,
            ..RoutedMusicalEvents::default()
        };
        shape_routed_velocities(&mut down, &self.global_sound);
        let span = self.layer_rest_of_step(layer);
        let link = &self.layers[layer].link;
        let stamp = tile.and_then(|tile| link.delay_stamp_tiles.get(tile).copied());
        let finger = (LiveFinger::Note(note.note), stamp.unwrap_or(0));
        played.extend(self.hold_live_key(layer, finger, down, vec![release], span));
        Ok(Some(played))
    }

    /// A Notes In key's `press`, played at `velocity`, struck again at an Arp turn: under
    /// `transpose_offset`, the layer's Play Transpose, with In Transp. on, and its `intensity`,
    /// Vel Curve and Vel Scale as they are now; None when its slot plays nothing for it now.
    pub(super) fn keyboard_press_now(
        &self,
        press: &KeyPress,
        velocity: u8,
        transpose_offset: i8,
        intensity: &NativeLinkIntensity,
    ) -> Option<KeyPress> {
        let offset = if self.midi.notes_in_transpose {
            transpose_offset
        } else {
            0
        };
        let velocity = key_velocity(intensity, velocity);
        let note = MidiNote {
            channel: 0,
            note: press.pitch,
            velocity,
        };
        let (sound, _) = keyboard_sound(
            &self.instruments,
            press.slot,
            note,
            offset,
            self.midi.notes_thru,
        )?;
        let mut again = KeyPress {
            sound,
            ..press.clone()
        };
        shape_press_velocity(&mut again, &self.global_sound);
        Some(again)
    }

    /// The keyboard keys down, as (channel, note).
    #[cfg(test)]
    pub(super) fn keyboard_keys(&self) -> Vec<(u8, u8)> {
        self.keyboard_notes
            .iter()
            .map(|held| (held.layer, held.note))
            .collect()
    }

    /// The keyboard keys sounding, as (slot, note).
    #[cfg(test)]
    pub(super) fn keyboard_sounds(&self) -> Vec<(u8, u8)> {
        self.keyboard_notes
            .iter()
            .map(|held| (held.slot, held.note))
            .collect()
    }

    /// Lets up the keyboard key on `channel` and `note` if it is down: its layer's Looper records
    /// the release, and its live key lets go.
    pub(super) fn let_up_keyboard_note(&mut self, channel: u8, note: u8) -> RoutedMusicalEvents {
        let Some(index) = self
            .keyboard_notes
            .iter()
            .position(|held| (held.layer, held.note) == (channel, note))
        else {
            return RoutedMusicalEvents::default();
        };
        let held = self.keyboard_notes.swap_remove(index);
        self.let_go_of_keyboard_note(held)
    }

    pub(super) fn let_go_of_keyboard_note(
        &mut self,
        held: HeldKeyboardNote,
    ) -> RoutedMusicalEvents {
        let layer = usize::from(held.layer);
        self.record_keyboard_release(layer, held.recorded_tile);
        self.let_up_live_key(layer, LiveFinger::Note(held.note))
    }

    /// Releases every keyboard key still down, as Notes In turning off does, or with
    /// `forwarded_only` just the keys forwarded to a MIDI slot, as Notes Thru turning off does.
    pub(super) fn release_keyboard_notes(&mut self, forwarded_only: bool) {
        self.release_thru_controls();
        if !forwarded_only {
            self.reset_keyboard_bend(None);
            self.sustain_down = [false; LAYER_COUNT];
        }
        let (letting_up, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.keyboard_notes)
            .into_iter()
            .partition(|held| {
                !forwarded_only
                    || self
                        .instruments
                        .get(usize::from(held.slot))
                        .is_some_and(|instrument| instrument.kind.is_midi())
            });
        self.keyboard_notes = kept;
        let mut released = RoutedMusicalEvents::default();
        for held in letting_up {
            released.extend(self.let_go_of_keyboard_note(held));
        }
        self.sound_keys(&mut released);
        self.pending_note_offs.extend(released);
    }

    /// Lets every keyboard key of `layer`, or of every layer, and every key sounding on a slot in
    /// the `slots` bit mask up without a release of its own, after a drain released their keys,
    /// so a later key-up ends nothing.
    pub(super) fn forget_keyboard_notes(&mut self, layer: Option<usize>, slots: u16) {
        let (forgotten, kept) = std::mem::take(&mut self.keyboard_notes)
            .into_iter()
            .partition(|held| {
                layer.is_none_or(|layer| usize::from(held.layer) == layer)
                    || slots >> held.slot & 1 == 1
            });
        self.keyboard_notes = kept;
        for held in forgotten {
            self.record_keyboard_release(usize::from(held.layer), held.recorded_tile);
        }
    }

    /// The tile a key plays as on its layer: the tile of the `pad` a Drum,
    /// Sampler or MIDI Drum key played, on the other slots the tile the layer's mapping plays as
    /// the note `heard` under the Play Transpose its Looper replays with.
    fn keyboard_tile(
        &mut self,
        layer: usize,
        heard: u8,
        pad: Option<Option<Pad>>,
    ) -> Option<usize> {
        if let Some(pad) = pad {
            let (x, y) = pad?.tile();
            return Some(grid_index(x, y));
        }
        let offset = self.play_transpose_offset_for_layer(layer);
        let mapped = u8::try_from(i16::from(heard) - i16::from(offset)).ok()?;
        self.layers[layer].engine.tile_for_note(mapped)
    }

    /// The layer's overdubbing Looper records the key on its `tile`, with its `velocity` as the
    /// intensity the loop plays it at. Returns the tile with the
    /// Link Offs still waiting on it, which the press ends first.
    fn record_keyboard_press(
        &mut self,
        layer: usize,
        tile: Option<usize>,
        velocity: u8,
    ) -> Result<(Option<u8>, WaitingOffs), String> {
        let phase = self.layer_step_phase(layer);
        let engine = &mut self.layers[layer].engine;
        if !engine.records_outside_notes() {
            return Ok(Default::default());
        }
        let Some(tile) = tile else {
            return Ok(Default::default());
        };
        let Some(waiting) = engine.record_outside_tile(tile, Some(velocity), phase)? else {
            return Ok(Default::default());
        };
        self.mark_fast_autosave_dirty();
        Ok((u8::try_from(tile).ok(), waiting))
    }

    fn record_keyboard_release(&mut self, layer: usize, recorded_tile: Option<u8>) {
        let Some(tile) = recorded_tile else {
            return;
        };
        let phase = self.layer_step_phase(layer);
        let recorded =
            self.layers[layer]
                .engine
                .record_outside_tile(usize::from(tile), None, phase);
        if !matches!(recorded, Ok(None)) {
            self.mark_fast_autosave_dirty();
        }
    }
}

/// The velocity a Notes In key at `velocity` plays at through its layer's `intensity`, from a
/// level of at least 1: a key at 0 never gets this far.
fn key_velocity(intensity: &NativeLinkIntensity, velocity: u8) -> u8 {
    intensity.velocity(intensity.level(velocity).max(1))
}
