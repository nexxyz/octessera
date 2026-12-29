use super::held_keys::{KeyEvent, KeyPress, Sound};
use super::modulation::RoutedMusicalEvents;
use super::tick_keys::drop_presses;
use super::{NativeRunner, Value, BUS_COUNT, INSTRUMENT_COUNT};
use crate::native_runner::InstrumentType;
use crate::protocol::RuntimeAudioCommand;

impl NativeRunner {
    pub(super) fn instrument_muted(&self, index: usize) -> bool {
        self.play_live.instrument_mutes.get(index) == Some(&true)
    }

    pub(super) fn toggle_instrument_mute(&mut self, index: usize) {
        if self
            .instruments
            .get(index)
            .is_none_or(|instrument| instrument.kind == InstrumentType::None)
        {
            return;
        }
        let muted = !self.play_live.instrument_mutes[index];
        if muted {
            self.release_midi_notes_on_mute(index);
        }
        self.play_live.instrument_mutes[index] = muted;
        let mut slots = [false; INSTRUMENT_COUNT];
        slots[index] = true;
        self.resend_mixer_volumes(slots, [false; BUS_COUNT]);
        let state = if muted { "muted" } else { "unmuted" };
        self.show_toast(format!("I{} {state}", index + 1));
    }

    pub(super) fn bus_muted(&self, index: usize) -> bool {
        self.play_live.bus_mutes.get(index) == Some(&true)
    }

    pub(super) fn toggle_bus_mute(&mut self, index: usize) {
        let Some(muted) = self.play_live.bus_mutes.get_mut(index) else {
            return;
        };
        *muted = !*muted;
        let state = if *muted { "muted" } else { "unmuted" };
        let mut buses = [false; BUS_COUNT];
        buses[index] = true;
        self.resend_mixer_volumes([false; INSTRUMENT_COUNT], buses);
        self.show_toast(format!("B{} {state}", index + 1));
    }

    /// Sends the stored volume of each flagged instrument and bus again, through the mute gate.
    pub(super) fn resend_mixer_volumes(
        &mut self,
        instruments: [bool; INSTRUMENT_COUNT],
        buses: [bool; BUS_COUNT],
    ) {
        if !instruments.contains(&true) && !buses.contains(&true) {
            return;
        }
        for index in (0..INSTRUMENT_COUNT).filter(|&index| instruments[index]) {
            let Some(volume) = self.instruments.get(index).map(|slot| slot.volume) else {
                continue;
            };
            self.queue_audio_command(RuntimeAudioCommand::SetInstrumentMixer {
                instrument_slot: index,
                generation: 0,
                volume_pct: Some(f32::from(volume)),
                pan_pos: None,
            });
        }
        for index in (0..BUS_COUNT).filter(|&index| buses[index]) {
            let Some(volume) = self.fx_buses.get(index).map(|bus| bus.volume_pct) else {
                continue;
            };
            self.queue_audio_command(RuntimeAudioCommand::SetFxBusMixer {
                bus_index: index,
                generation: 0,
                pan_pos: None,
                volume_pct: Some(f32::from(volume)),
            });
        }
        self.invalidate_lfo_audio_cache();
        if let Err(error) = self.process_modulation_step(true) {
            self.show_modulation_unavailable(&error);
        }
    }

    pub(super) fn engine_audio_command(
        &self,
        mut command: RuntimeAudioCommand,
    ) -> RuntimeAudioCommand {
        if !self.play_live.instrument_mutes.contains(&true)
            && !self.play_live.bus_mutes.contains(&true)
        {
            return command;
        }
        match &mut command {
            RuntimeAudioCommand::SetFxBusMixer {
                bus_index,
                volume_pct: Some(volume),
                ..
            } if self.bus_muted(*bus_index) => *volume = 0.0,
            RuntimeAudioCommand::SetInstrumentMixer {
                instrument_slot,
                volume_pct: Some(volume),
                ..
            } if self.instrument_muted(*instrument_slot) => *volume = 0.0,
            RuntimeAudioCommand::SetInstrumentSlot {
                instrument_slot,
                config,
                ..
            } if self.instrument_muted(*instrument_slot) => silence_payload_volume(config),
            RuntimeAudioCommand::SetAudioConfig { config, .. } => {
                let instruments = config
                    .get_mut("instruments")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten();
                for (index, instrument) in instruments.enumerate() {
                    if self.instrument_muted(index) {
                        silence_payload_volume(instrument);
                    }
                }
                let buses = config
                    .get_mut("mixer")
                    .and_then(|mixer| mixer.get_mut("buses"))
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten();
                for (index, bus) in buses.enumerate() {
                    if self.bus_muted(index) {
                        bus["volumePct"] = Value::from(0);
                    }
                }
            }
            _ => {}
        }
        command
    }

    /// Drops the MIDI presses of muted slots with their tiles' lane values, leaving a slot that
    /// shares their channel playing.
    pub(super) fn drop_muted_midi_presses(&self, keys: &mut Vec<KeyEvent>) {
        let muted = (0..INSTRUMENT_COUNT)
            .filter(|index| self.instrument_muted(*index))
            .fold(0_u16, |mask, index| mask | 1 << index);
        if muted == 0 {
            return;
        }
        drop_presses(
            keys,
            KeyEvent::is_control,
            |event| matches!(event, KeyEvent::Press(KeyPress { slot, .. }, Sound::Midi { .. }) if muted >> slot & 1 == 1),
        );
    }

    pub(super) fn release_held_midi_keys(&mut self) {
        let mut released = RoutedMusicalEvents::default();
        for slot in 0..INSTRUMENT_COUNT as u8 {
            self.held_keys.release_midi_keys(slot, &mut released);
        }
        self.pending_note_offs.extend(released);
    }

    fn release_midi_notes_on_mute(&mut self, index: usize) {
        let mut released = RoutedMusicalEvents::default();
        self.held_keys.release_midi_keys(index as u8, &mut released);
        self.pending_note_offs.extend(released);
    }
}

fn silence_payload_volume(config: &mut Value) {
    if let Some(mixer) = config.get_mut("mixer").and_then(Value::as_object_mut) {
        mixer.insert("volume".into(), Value::from(0));
    }
}
