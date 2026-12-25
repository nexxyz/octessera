use super::retired_state::{store_retired_preview, store_retired_preview_buffer};
use super::*;
use crate::synth::{
    bend_semitones, BEND_LSB, BEND_MSB, FILTER_CUTOFF_CC, FILTER_RESONANCE_CC, FORGET_FILTER_CC,
};

impl SynthEngine {
    /// Applies the musical events in `apply` `offset` frames into the next rendered block.
    pub fn with_event_frame_offset<R>(
        &mut self,
        offset: u32,
        apply: impl FnOnce(&mut SynthEngine) -> R,
    ) -> R {
        let previous = std::mem::replace(&mut self.event_frame_offset, offset);
        let result = apply(self);
        self.event_frame_offset = previous;
        result
    }

    /// Anchors the tempo clock at the event's frame.
    pub fn tempo_anchor(&mut self, anchor: crate::synth::TempoAnchor) {
        let frame = self.event_block_sample_clock() + u64::from(self.event_frame_offset);
        self.tempo_clock.anchor(anchor, frame);
    }

    /// The tempo clock at the first frame of the block about to render.
    pub(super) fn beat(&self) -> crate::synth::tempo_clock::Beat {
        self.tempo_clock.beat_at(self.sample_clock)
    }

    /// The tempo clock's tempo at the first frame of the block an event applies to, anchors sent
    /// before it included: the routing-tree executor applies events a block ahead.
    pub(super) fn event_tempo_bpm(&self) -> f32 {
        let mut clock = self.tempo_clock;
        clock.advance_to(self.event_block_sample_clock());
        clock.bpm()
    }

    pub(super) fn event_block_sample_clock(&self) -> u64 {
        #[cfg(feature = "routing-tree-executor")]
        return self
            .routing_tree_source_event_sample_clock
            .unwrap_or(self.sample_clock);
        #[cfg(not(feature = "routing-tree-executor"))]
        self.sample_clock
    }

    pub fn set_sample_banks(&mut self, banks: Vec<SampleBankConfig>) -> RetiredAudioState {
        let mut retired = RetiredAudioState::default();
        if self.routing_tree_rejects_control_mutation() {
            retired.sample_banks = Some(banks);
            return retired;
        }
        if !self.sample_voice_pool.has_home() {
            retired.sample_banks = Some(banks);
            return retired;
        }
        for slot in 0..INSTRUMENT_SLOT_COUNT {
            self.finish_instrument_param_glides(slot);
        }
        retired.sample_banks = Some(std::mem::replace(&mut self.sample_banks, banks));
        self.sample_banks
            .resize(INSTRUMENT_SLOT_COUNT, SampleBankConfig::default());
        if let Some(voices) = self.sample_voice_pool.clear_all() {
            retired.sample_voices = voices;
        }
        retired
    }

    pub fn set_sample_bank(
        &mut self,
        instrument_slot: usize,
        bank: SampleBankConfig,
    ) -> RetiredAudioState {
        let mut retired = RetiredAudioState::default();
        if self.routing_tree_rejects_control_mutation() {
            retired.sample_bank = Some(bank);
            return retired;
        }
        if instrument_slot >= INSTRUMENT_SLOT_COUNT || !self.sample_voice_pool.has_home() {
            retired.sample_bank = Some(bank);
            return retired;
        }
        let slot = instrument_slot;
        self.finish_instrument_param_glides(slot);
        self.sample_banks
            .resize(INSTRUMENT_SLOT_COUNT, SampleBankConfig::default());
        retired.sample_bank = Some(std::mem::replace(&mut self.sample_banks[slot], bank));
        if let Some(voices) = self.sample_voice_pool.clear_slot(slot) {
            retired.sample_voices = voices;
        }
        retired
    }

    /// Auditions a file from the sample browser: its own pitch and level, straight into the master,
    /// with none of the slot's sampler settings, mixer, bus FX or route.
    pub fn preview_sample(&mut self, buffer: SampleBuffer) -> RetiredAudioState {
        let mut retired = RetiredAudioState::default();
        if self.routing_tree_rejects_control_mutation() {
            store_retired_preview_buffer(&mut retired.preview_sample_buffers, buffer);
            return retired;
        }
        if buffer.samples.is_empty() || buffer.sample_rate == 0 {
            store_retired_preview_buffer(&mut retired.preview_sample_buffers, buffer);
            return retired;
        }
        let step = f64::from(buffer.sample_rate) / f64::from(self.sample_rate);
        let order = self.preview_sample_next_order;
        self.preview_sample_next_order = self.preview_sample_next_order.saturating_add(1);
        let preview_slot = self
            .preview_sample_voices
            .iter()
            .position(Option::is_none)
            .unwrap_or_else(|| {
                if self.preview_sample_orders[0] <= self.preview_sample_orders[1] {
                    0
                } else {
                    1
                }
            });
        if let Some(displaced) = self.preview_sample_voices[preview_slot].take() {
            store_retired_preview(&mut retired.preview_sample_voices, displaced);
        }
        self.preview_sample_orders[preview_slot] = order;
        self.preview_sample_voices[preview_slot] = Some(PreviewSampleVoice {
            buffer,
            pos: 0.0,
            step,
            fade_left: 0,
        });
        retired
    }

    /// Starts a note; as in MIDI, one at velocity 0 is that note's note-off.
    pub fn note_on(&mut self, instrument_slot: u8, midi_note: u8, velocity: u8, duration_ms: u32) {
        if velocity == 0 {
            return self.note_off(instrument_slot, midi_note);
        }
        self.note_on_with_drum(instrument_slot, midi_note, velocity, duration_ms, None);
    }

    pub fn tile_hit(
        &mut self,
        instrument_slot: u8,
        voice: u8,
        tile: u8,
        pitch_cents: i16,
        velocity: u8,
    ) {
        let slot = usize::from(instrument_slot);
        if slot >= INSTRUMENT_SLOT_COUNT
            || voice >= 8
            || !(-TILE_PITCH_CENTS_LIMIT..=TILE_PITCH_CENTS_LIMIT).contains(&pitch_cents)
            || !(1..=127).contains(&velocity)
        {
            return;
        }
        match self.slot_kind[slot] {
            InstrumentKind::Drum => {
                let kit_voice = self.drum_voices[slot][usize::from(voice)];
                let note = (kit_voice.sound.base_midi()
                    + i32::from(kit_voice.tune_semis)
                    + (f32::from(pitch_cents) / 100.0).round() as i32)
                    .clamp(0, 127) as u8;
                self.note_on_with_drum(
                    instrument_slot,
                    note,
                    velocity,
                    kit_voice.decay_ms as u32,
                    Some((kit_voice, pitch_cents, voice, tile)),
                );
            }
            InstrumentKind::Sample => {
                #[cfg(feature = "routing-tree-executor")]
                if self.routing_tree_assignment.is_some() {
                    self.routing_tree_mark_note_event();
                }
                if !self.voice_pools_home() {
                    return;
                }
                self.sample_voice_on(slot, usize::from(voice), Some(tile), pitch_cents, velocity);
            }
            InstrumentKind::Synth
            | InstrumentKind::Fm
            | InstrumentKind::Pluck
            | InstrumentKind::Midi
            | InstrumentKind::None => {}
        }
    }

    /// Lets go what `tile` started: any sample on a Sampler, `voice`'s hits on a Drum.
    pub fn pad_release(&mut self, instrument_slot: u8, voice: u8, tile: u8) {
        let slot = usize::from(instrument_slot);
        if slot >= INSTRUMENT_SLOT_COUNT || !self.voice_pools_home() {
            return;
        }
        match self.slot_kind[slot] {
            InstrumentKind::Drum => self.release_synth_voices(slot, |hit| {
                hit.drum_voice && hit.drum_pad == voice && hit.drum_tile == tile
            }),
            InstrumentKind::Sample => {
                self.release_sample_voices(slot, |voice| voice.tile == Some(tile))
            }
            InstrumentKind::Synth
            | InstrumentKind::Fm
            | InstrumentKind::Pluck
            | InstrumentKind::Midi
            | InstrumentKind::None => {}
        }
    }

    pub fn cc(&mut self, instrument_slot: u8, controller: u8, value: u8) {
        let slot = usize::from(instrument_slot);
        if slot >= INSTRUMENT_SLOT_COUNT {
            return;
        }
        let bend = controller == BEND_MSB || controller == BEND_LSB;
        if self.slot_kind[slot] == InstrumentKind::None && !bend {
            return;
        }
        if controller == FORGET_FILTER_CC {
            match value {
                FILTER_CUTOFF_CC => self.mods[slot].cutoff_cc = None,
                FILTER_RESONANCE_CC => self.mods[slot].resonance_cc = None,
                _ => {}
            }
        } else if controller == FILTER_CUTOFF_CC {
            self.mods[slot].cutoff_cc = Some((value as f32 / 127.0).clamp(0.0, 1.0));
        } else if controller == FILTER_RESONANCE_CC {
            self.mods[slot].resonance_cc = Some((value as f32 / 127.0).clamp(0.0, 1.0));
        } else if controller == BEND_MSB {
            self.mods[slot].bend_msb = value.min(127);
        } else if controller == BEND_LSB {
            let position = u16::from(self.mods[slot].bend_msb) << 7 | u16::from(value.min(127));
            self.mods[slot].bend_target_st = bend_semitones(position);
            self.instrument_param_glides.start_bend();
        }
    }

    pub fn note_off(&mut self, instrument_slot: u8, midi_note: u8) {
        let slot = usize::from(instrument_slot);
        if slot >= INSTRUMENT_SLOT_COUNT || !self.voice_pools_home() {
            return;
        }
        self.release_synth_voices(slot, |voice| voice.midi_note == midi_note);
        let sample_slot = sample_slot_for_note(midi_note);
        self.release_sample_voices(slot, |voice| {
            voice.tile.is_none() && voice.sample_slot == sample_slot
        });
    }

    /// Releases `slot`'s synth and drum voices that `matches` picks.
    fn release_synth_voices(&mut self, slot: usize, matches: impl Fn(&Voice) -> bool) {
        let offset = self.event_frame_offset;
        let event_sample_clock = self.event_block_sample_clock() + u64::from(offset);
        let cfg = self.instruments[slot];
        if self.synth_voice_pool.compact_slot_lanes(slot) {
            let mut lane_indices = [0; SYNTH_VOICE_LANE_CAPACITY];
            let Some(lanes) = self.synth_voice_pool.slot_lanes(slot) else {
                return;
            };
            let lane_count = lanes.len();
            lane_indices[..lane_count].copy_from_slice(lanes);
            for lane in lane_indices.into_iter().take(lane_count) {
                let Some(voice) = self.synth_voice_pool.lane_mut(lane) else {
                    return;
                };
                if !voice.active || !matches(voice) {
                    continue;
                }
                if offset > 0 {
                    voice.note_off_sample = voice.note_off_sample.min(event_sample_clock);
                    continue;
                }
                voice.amp_env.begin_release(cfg.amp_env, self.sample_rate);
                voice
                    .filt_env
                    .begin_release(cfg.filter_env, self.sample_rate);
                if let render_voice::VoiceSource::Fm { index_env, .. } =
                    self.synth_render_configs[slot].source
                {
                    voice.index_env.begin_release(index_env, self.sample_rate);
                }
                voice.note_off_sample = event_sample_clock;
            }
        }
    }

    /// Forgets every slot's latched CC74/CC71, as a patch load or Panic does.
    pub fn clear_filter_cc_latches(&mut self) {
        self.mods = self.mods.map(InstrumentMod::without_cc);
    }

    /// Stop and Panic: every voice and sample preview fades out over one steal fade, whatever its
    /// instrument, and the master dips with it while the FX tails are cleared. Nothing is retired
    /// here, so the cut never waits for retirement room.
    pub fn all_notes_off(&mut self) {
        self.clear_filter_cc_latches();
        self.forget_glide_chords();
        if !self.voice_pools_home() {
            return;
        }
        for voice in self.preview_sample_voices.iter_mut().flatten() {
            voice.begin_fade();
        }
        for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
            self.synth_voice_pool.fade_out_lane(lane);
        }
        for lane in 0..SAMPLE_VOICE_LANE_CAPACITY {
            self.sample_voice_pool.fade_out_lane(lane);
        }
        self.master_cut
            .begin(self.event_block_sample_clock(), self.last_block_frames);
    }
}
