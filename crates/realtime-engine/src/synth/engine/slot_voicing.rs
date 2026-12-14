//! How a slot voices its notes beyond one voice per note: Glide's chord-to-chord slides and the
//! Unison copies that a steal takes as one note.

use super::*;
use crate::synth::note_glide::{GlideChords, GlideConfig, GlideVoice};
use crate::synth::scalar_param::{GlideUnisonParamId, ScalarMutation};
use crate::synth::unison::UnisonConfig;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SlotVoicing {
    pub(super) glide: GlideConfig,
    pub(super) unison: UnisonConfig,
    chords: GlideChords,
}

impl SynthEngine {
    /// Sets the slot's Glide or Unison; sounding notes keep how they started, new notes follow.
    pub fn set_glide_unison_param(
        &mut self,
        instrument_slot: usize,
        id: GlideUnisonParamId,
        value: f32,
    ) -> ScalarMutation {
        if self.routing_tree_rejects_control_mutation() {
            return ScalarMutation::Rejected;
        }
        let Some(voicing) = self.voicing.get_mut(instrument_slot) else {
            return ScalarMutation::Rejected;
        };
        match id {
            GlideUnisonParamId::GlideTimeMs => voicing.glide.set_time_ms(value),
            GlideUnisonParamId::GlideLegato => voicing.glide.set_legato(value),
            GlideUnisonParamId::UnisonVoices => voicing.unison.set_voices(value),
            GlideUnisonParamId::UnisonDetuneCents => voicing.unison.set_detune_cents(value),
        }
    }

    pub(super) fn set_slot_voicing(&mut self, slot: usize, config: crate::synth::VoicingConfig) {
        self.voicing[slot].glide = config.glide;
        self.voicing[slot].unison = config.unison;
    }

    /// Stop and Panic forget every slot's chords, so the next note starts on its own pitch.
    pub(super) fn forget_glide_chords(&mut self) {
        for voicing in &mut self.voicing {
            voicing.chords = GlideChords::default();
        }
    }

    pub(super) fn next_unison_group(&mut self) -> u32 {
        self.next_unison_group = self.next_unison_group.wrapping_add(1).max(1);
        self.next_unison_group
    }

    /// Fades out every sounding copy of the Unison note `group` of `slot`, so a steal of one copy
    /// leaves none of its copies behind.
    pub(super) fn fade_unison_group(&mut self, slot: usize, group: u32) {
        if group == 0 || slot >= INSTRUMENT_SLOT_COUNT {
            return;
        }
        let mut lane_indices = [0; SYNTH_VOICE_LANE_CAPACITY];
        let Some(lanes) = self.synth_voice_pool.slot_lanes(slot) else {
            return;
        };
        let lane_count = lanes.len();
        lane_indices[..lane_count].copy_from_slice(lanes);
        for lane in lane_indices.into_iter().take(lane_count) {
            let copy = self.synth_voice_pool.lane(lane).is_some_and(|voice| {
                voice.active && voice.unison_group == group && !voice.declick.is_fading()
            });
            if copy {
                self.synth_voice_pool.fade_out_lane(lane);
            }
        }
    }

    /// Adds a synth note starting at `clock` to the slot's chord and sets the slide of every
    /// voice of that chord, its Unison copies included, from the previous chord.
    pub(super) fn glide_synth_chord(&mut self, slot: usize, clock: u64, midi_note: u8) {
        let pool = &self.synth_voice_pool;
        let voicing = &mut self.voicing[slot];
        voicing
            .chords
            .note_on(clock, f32::from(midi_note), voicing.glide.mode, || {
                pool.slot_lanes(slot).is_some_and(|lanes| {
                    lanes.iter().any(|lane| {
                        pool.lane(*lane).is_some_and(|voice| {
                            voice.active
                                && !voice.declick.is_fading()
                                && voice.started_sample < clock
                                && voice.note_off_sample > clock
                                && !voice.amp_env.is_releasing()
                        })
                    })
                })
            });
        let (chords, glide) = (voicing.chords, voicing.glide);
        let mut lane_indices = [0; SYNTH_VOICE_LANE_CAPACITY];
        let Some(lanes) = self.synth_voice_pool.slot_lanes(slot) else {
            return;
        };
        let lane_count = lanes.len();
        lane_indices[..lane_count].copy_from_slice(lanes);
        for lane in lane_indices.into_iter().take(lane_count) {
            let Some(voice) = self.synth_voice_pool.lane_mut(lane) else {
                continue;
            };
            if voice.active && voice.started_sample == chords.clock() {
                voice.glide = glide_from(
                    &chords,
                    f32::from(voice.midi_note),
                    &glide,
                    self.sample_rate,
                );
            }
        }
    }

    /// Adds a Sampler hit at `pitch_st` starting at `clock` to the slot's chord and sets the slide
    /// of every hit of that chord from the previous chord.
    pub(super) fn glide_sample_chord(&mut self, slot: usize, clock: u64, pitch_st: f32) {
        let pool = &self.sample_voice_pool;
        let voicing = &mut self.voicing[slot];
        voicing
            .chords
            .note_on(clock, pitch_st, voicing.glide.mode, || {
                pool.slot_lanes(slot).is_some_and(|lanes| {
                    lanes.iter().any(|lane| {
                        pool.lane(*lane).is_some_and(|voice| {
                            voice.active
                                && !voice.declick.is_fading()
                                && voice.started_sample < clock
                                && !voice.shape.amp_env.is_releasing()
                                && !voice.shape.has_pending_release()
                        })
                    })
                })
            });
        let (chords, glide) = (voicing.chords, voicing.glide);
        let mut lane_indices = [0; SAMPLE_VOICE_LANE_CAPACITY];
        let Some(lanes) = self.sample_voice_pool.slot_lanes(slot) else {
            return;
        };
        let lane_count = lanes.len();
        lane_indices[..lane_count].copy_from_slice(lanes);
        for lane in lane_indices.into_iter().take(lane_count) {
            let Some(voice) = self.sample_voice_pool.lane_mut(lane) else {
                continue;
            };
            if voice.active && voice.started_sample == chords.clock() {
                voice.glide = glide_from(&chords, voice.note_st, &glide, self.sample_rate);
            }
        }
    }
}

fn glide_from(
    chords: &GlideChords,
    pitch_st: f32,
    glide: &GlideConfig,
    sample_rate: u32,
) -> GlideVoice {
    chords
        .source_st(pitch_st)
        .map_or_else(GlideVoice::default, |source| {
            GlideVoice::start(source - pitch_st, glide, sample_rate)
        })
}
