use super::note_on_lane::{split_steal, steal_victim};
use super::sample_voice_loop::{Hermite, SampleInterpolation, SampleVoiceLoop};
#[cfg(test)]
use super::sample_voice_renderer::render_sample_voice_frame;
use super::*;

impl SynthEngine {
    pub(super) fn sample_note_on(&mut self, slot: usize, midi_note: u8, velocity: u8) {
        let sample = (sample_slot_for_note(midi_note), None);
        self.sample_voice_on(slot, sample, 0, velocity, None);
    }

    pub(super) fn release_sample_voices(
        &mut self,
        slot: usize,
        matches: impl Fn(&SampleVoice) -> bool,
    ) {
        if !self.sample_voice_pool.compact_slot_lanes(slot) {
            return;
        }
        let released_sample = self.event_block_sample_clock() + u64::from(self.event_frame_offset);
        let mut lane_indices = [0; SAMPLE_VOICE_LANE_CAPACITY];
        let Some(lanes) = self.sample_voice_pool.slot_lanes(slot) else {
            return;
        };
        let lane_count = lanes.len();
        lane_indices[..lane_count].copy_from_slice(lanes);
        for lane in lane_indices.into_iter().take(lane_count) {
            let Some(voice) = self.sample_voice_pool.lane_mut(lane) else {
                return;
            };
            if voice.active && matches(voice) {
                voice.released_sample = voice.released_sample.min(released_sample);
                voice.shape.release_after(
                    &self.sample_banks[slot].shape,
                    self.event_frame_offset,
                    self.sample_rate,
                );
            }
        }
        self.sample_voice_pool.compact_slot_lanes(slot);
        self.active_sample_slots[slot] = self
            .sample_voice_pool
            .active_count_for_slot(slot)
            .unwrap_or(0)
            > 0;
    }

    /// Plays sample slot `sample.0` for pad `sample.1`, let go after `duration_ms`, if any.
    pub(super) fn sample_voice_on(
        &mut self,
        slot: usize,
        (sample_slot, pad): (usize, Option<u8>),
        pitch_cents: i16,
        velocity: u8,
        duration_ms: Option<u32>,
    ) {
        let sample_slot = sample_slot.min(SAMPLE_SLOTS_PER_INSTRUMENT - 1);
        if !self.sample_voice_pool.has_home() {
            return;
        }
        let Some((
            velocity_sensitivity_pct,
            gain_pct,
            tune_semis,
            filter_cutoff_hz,
            filter_resonance,
            shape,
            sample_count,
            sample_rate,
            (cursor, start_pos),
        )) = self.sample_banks.get(slot).and_then(|bank| {
            bank.slots.get(sample_slot).and_then(|slot| {
                slot.buffer.as_ref().map(|buffer| {
                    (
                        bank.velocity_sensitivity_pct,
                        bank.gain_pct,
                        bank.tune_semis,
                        bank.filter_cutoff_hz,
                        bank.filter_resonance,
                        bank.shape,
                        buffer.samples.len(),
                        buffer.sample_rate,
                        SampleVoiceLoop::start(&slot.playback, buffer),
                    )
                })
            })
        })
        else {
            return;
        };
        if sample_count == 0 || sample_rate == 0 {
            return;
        }
        let vel = (velocity as f32 / 127.0).clamp(0.0, 1.0);
        let vel_sens = (velocity_sensitivity_pct / 100.0).clamp(0.0, 1.0);
        let gain =
            gain_pct.clamp(0.0, SAMPLE_GAIN_MAX_PCT) / 100.0 * ((1.0 - vel_sens) + vel_sens * vel);
        let pitch_semis = tune_semis + f32::from(pitch_cents) / 100.0;
        let step = 2.0_f64.powf(f64::from(pitch_semis) / 12.0) * f64::from(sample_rate)
            / f64::from(self.sample_rate);
        self.sample_voice_pool.compact_slot_lanes(slot);
        let active = self.sample_voice_pool.sounding_count_for_slot(slot);
        let first_inactive_lane = self.sample_voice_pool.first_inactive_lane();
        if self.voice_stealing_mode == VoiceStealingMode::None && first_inactive_lane.is_none() {
            self.record_voice_admission_drop();
            return;
        }
        let victim_lane = steal_victim(
            active >= self.slot_voice_limit(slot),
            first_inactive_lane,
            || self.sample_slot_steal_lane(slot),
            || self.sample_global_steal_lane(),
        );
        let (victim_lane, faded_victim) = split_steal(victim_lane, first_inactive_lane);
        let Some(lane) = victim_lane.or(first_inactive_lane) else {
            self.record_voice_admission_drop();
            return;
        };
        let (declick, hand_off) = victim_lane.map_or((StealDeclick::default(), None), |victim| {
            self.sample_voice_pool.steal_declick(victim, slot)
        });
        let started_sample = self
            .master_cut
            .start_after(self.event_block_sample_clock() + u64::from(self.event_frame_offset));
        let mut voice = SampleVoice {
            active: true,
            instrument_slot: slot as u8,
            sample_slot,
            pad,
            buffer: None,
            filter_cutoff_hz,
            filter_resonance,
            filter_cc: self.mods[slot],
            bend_ratio: crate::synth::slot_bend::bend_ratio(self.mods[slot].bend_st),
            bend_st: self.mods[slot].bend_st,
            vibrato: crate::synth::vibrato::VibratoVoice::start(&self.mods[slot].vibrato),
            glide: Default::default(),
            note_st: f32::from(pitch_cents) / 100.0,
            released_sample: u64::MAX,
            pos: start_pos,
            step,
            cursor,
            gain,
            velocity,
            filt: BiquadState::new(),
            shape: super::sample_voice_shape::SampleVoiceShape::start(
                &shape,
                pitch_semis,
                self.sample_rate,
            ),
            last_output: 0.0,
            declick,
            start_delay: (started_sample - self.event_block_sample_clock()) as u32,
            started_sample,
        };
        if let Some(duration_ms) = duration_ms {
            let frames = ms_to_samples(duration_ms as f32, self.sample_rate).max(1);
            voice.released_sample = started_sample + u64::from(frames);
            let from_block = voice.start_delay + frames;
            (voice.shape).release_after(&shape, from_block, self.sample_rate);
        }
        voice.shape.follow_bend(self.mods[slot].bend_st);
        if !self.sample_voice_pool.replace_lane_for_admission(
            lane,
            slot,
            victim_lane,
            voice,
            &mut self.pending_render_retired.sample_voices,
        ) {
            self.record_voice_admission_drop();
            return;
        }
        let Some(target) = self.sample_voice_pool.lane_mut(lane) else {
            self.record_voice_admission_drop();
            return;
        };
        target.buffer = Some(
            self.sample_banks[slot].slots[sample_slot]
                .buffer
                .as_ref()
                .expect("sample bank buffer must remain available")
                .clone(),
        );
        self.sample_voice_pool.hand_off_steal_output(hand_off);
        if let Some(victim) = faded_victim {
            self.sample_voice_pool.fade_out_lane(victim);
        }
        if victim_lane.is_some() || faded_victim.is_some() {
            self.record_voice_steal();
        }
        self.glide_sample_chord(slot, started_sample, f32::from(pitch_cents) / 100.0);
        self.active_sample_slots[slot] = true;

        self.enforce_voice_budgets();
    }

    #[cfg(test)]
    pub(super) fn render_sample_voices(
        &mut self,
        slot_out: &mut [f32; INSTRUMENT_SLOT_COUNT],
    ) -> bool {
        let mut active = false;
        for (slot, out) in slot_out.iter_mut().enumerate().take(INSTRUMENT_SLOT_COUNT) {
            let rendered = self.render_sample_slot(slot);
            *out += rendered.sample;
            active |= rendered.active;
        }
        active
    }

    #[cfg(test)]
    pub(super) fn render_sample_slot(&mut self, slot: usize) -> SlotFrameOutput {
        if !self.active_sample_slots[slot] {
            return SlotFrameOutput::default();
        }
        let rates = self.vibrato_rates_at(self.sample_clock);
        let mut out = 0.0;
        let mut slot_active = false;
        if !self.sample_voice_pool.compact_slot_lanes(slot) {
            return SlotFrameOutput::default();
        }
        let mut lane_indices = [0; SAMPLE_VOICE_LANE_CAPACITY];
        let Some(lanes) = self.sample_voice_pool.slot_lanes(slot) else {
            return SlotFrameOutput::default();
        };
        let lane_count = lanes.len();
        lane_indices[..lane_count].copy_from_slice(lanes);
        for lane in lane_indices.into_iter().take(lane_count) {
            let Some(voice) = self.sample_voice_pool.lane_mut(lane) else {
                return SlotFrameOutput::default();
            };
            debug_assert_eq!(voice.instrument_slot as usize, slot);
            let audible = usize::from(voice.start_delay == 0);
            voice.follow_slot_mods(self.mods[slot], &rates[slot], audible, self.sample_rate);
            voice.shape.tick_pending_release(self.sample_rate);
            let sample = if voice.start_delay > 0 {
                voice.start_delay -= 1;
                0.0
            } else if let Some(sample) = render_sample_voice_frame(voice, self.sample_rate) {
                sample
            } else {
                continue;
            };
            if let Some(sample) =
                voice
                    .declick
                    .finish_frame(&mut voice.last_output, sample, self.sample_rate)
            {
                out += sample;
                slot_active = true;
            } else {
                voice.active = false;
            }
        }
        self.sample_voice_pool.compact_slot_lanes(slot);
        self.active_sample_slots[slot] = slot_active;
        SlotFrameOutput {
            sample: out,
            active: slot_active,
        }
    }

    /// The browser preview's mono contribution to this frame, already at unity, for the master.
    #[cfg(test)]
    pub(super) fn render_preview_sample_voices(&mut self) -> (f32, bool) {
        let (sample, active) = render_preview_frame(&mut self.preview_sample_voices);
        retire_completed_previews(
            &mut self.preview_sample_voices,
            &mut self.pending_render_retired.preview_sample_voices,
        );
        (sample, active)
    }
}

pub(super) fn render_preview_sample_voices_block_into(
    voices: &mut [Option<PreviewSampleVoice>; PREVIEW_AUDITION_SLOTS],
    frames: usize,
    preview_out: &mut [f32],
    active_frames: &mut [bool],
    retired: &mut [Option<PreviewSampleVoice>; PREVIEW_AUDITION_SLOTS],
) {
    for frame in 0..frames {
        (preview_out[frame], active_frames[frame]) = render_preview_frame(voices);
    }
    retire_completed_previews(voices, retired);
}

fn render_preview_frame(
    voices: &mut [Option<PreviewSampleVoice>; PREVIEW_AUDITION_SLOTS],
) -> (f32, bool) {
    let mut out = 0.0;
    let mut active = false;
    for voice in voices.iter_mut().flatten() {
        let view = SampleBufferView::from_buffer(&voice.buffer);
        let voice_frames = view.frames();
        if voice_frames == 0 || voice.pos >= voice_frames as f64 {
            voice.pos = voice_frames as f64;
            continue;
        }
        let fading = voice.fade_left > 0;
        out += Hermite::at(&view, voice.pos) * voice.fade_gain();
        voice.pos += voice.step;
        if fading && voice.fade_left == 0 {
            voice.pos = voice_frames as f64;
        }
        active = true;
    }
    (out, active || voices.iter().any(Option::is_some))
}

/// Moves finished previews to free retired slots; one with no free slot stays in place, silent,
/// so its buffer is never freed on the audio thread.
fn retire_completed_previews(
    voices: &mut [Option<PreviewSampleVoice>; PREVIEW_AUDITION_SLOTS],
    retired: &mut [Option<PreviewSampleVoice>; PREVIEW_AUDITION_SLOTS],
) {
    for voice in voices.iter_mut() {
        let complete = voice.as_ref().is_some_and(|voice| {
            let frames = voice.buffer.samples.len();
            frames == 0 || voice.pos >= frames as f64
        });
        if !complete {
            continue;
        }
        let Some(slot) = retired.iter_mut().find(|slot| slot.is_none()) else {
            return;
        };
        *slot = voice.take();
    }
}
