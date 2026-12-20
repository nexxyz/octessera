//! How a slot voices its notes: Glide's chord-to-chord slides, the Unison copies that a steal
//! takes as one note, and Max Voices, the most voices the slot sounds at once.

use super::*;
use crate::synth::note_glide::{GlideChords, GlideConfig, GlideVoice};
use crate::synth::scalar_param::{GlideUnisonParamId, ScalarMutation};
use crate::synth::unison::UnisonConfig;

#[derive(Clone, Copy, Debug)]
pub(super) struct SlotVoicing {
    pub(super) glide: GlideConfig,
    pub(super) unison: UnisonConfig,
    pub(super) max_voices: u8,
    chords: GlideChords,
}

impl Default for SlotVoicing {
    fn default() -> Self {
        Self {
            glide: GlideConfig::default(),
            unison: UnisonConfig::default(),
            max_voices: SLOT_MAX_VOICES_DEFAULT as u8,
            chords: GlideChords::default(),
        }
    }
}

impl SynthEngine {
    /// Sets the slot's Glide, Unison or Max Voices; sounding notes keep how they started, new
    /// notes follow, except that a lowered Max Voices fades the slot's quietest voices past it at
    /// once, as a full slot's steal would.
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
            GlideUnisonParamId::MaxVoices => {
                let mutation =
                    crate::synth::voicing_config::set_max_voices(&mut voicing.max_voices, value);
                if mutation == ScalarMutation::Changed {
                    self.enforce_slot_voice_budget(instrument_slot);
                }
                mutation
            }
        }
    }

    pub(super) fn set_slot_voicing(&mut self, slot: usize, config: crate::synth::VoicingConfig) {
        self.voicing[slot].glide = config.glide;
        self.voicing[slot].unison = config.unison;
        self.voicing[slot].max_voices = config.max_voices;
        self.enforce_slot_voice_budget(slot);
    }

    /// Stop, Panic and a patch load forget every slot's chords, so the next note starts on its
    /// own pitch.
    pub(super) fn forget_glide_chords(&mut self) {
        for voicing in &mut self.voicing {
            voicing.chords = GlideChords::default();
        }
    }

    /// A slot changing type forgets its chord: a Synth remembers MIDI notes, a Sampler tile
    /// pitches around 0, so an old chord would start the new type's notes far off.
    pub(super) fn forget_slot_glide_chord(&mut self, slot: usize) {
        self.voicing[slot].chords = GlideChords::default();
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

    /// Records a synth note starting at `clock` in the slot's chord and, while Glide is on,
    /// sets the slide of every voice of that chord, its Unison copies included.
    pub(super) fn glide_synth_chord(&mut self, slot: usize, clock: u64, midi_note: u8) {
        glide_chord(
            &mut self.synth_voice_pool,
            &mut self.voicing[slot],
            slot,
            (clock, f32::from(midi_note)),
            self.sample_rate,
        );
    }

    /// Records a Sampler hit at `pitch_st` starting at `clock` in the slot's chord and, while
    /// Glide is on, sets the slide of every hit of that chord.
    pub(super) fn glide_sample_chord(&mut self, slot: usize, clock: u64, pitch_st: f32) {
        glide_chord(
            &mut self.sample_voice_pool,
            &mut self.voicing[slot],
            slot,
            (clock, pitch_st),
            self.sample_rate,
        );
    }
}

/// A voice a Glide chord is made of: a synth voice or a Sampler hit.
pub(super) trait ChordVoice: crate::synth::voice_pool::PooledVoice {
    fn started_sample(&self) -> u64;
    /// The pitch Glide matches chords by, in semitones.
    fn chord_pitch_st(&self) -> f32;
    /// Whether the voice still holds its note at `clock`, so a Legato chord starting then glides.
    fn held_at(&self, clock: u64) -> bool;
    fn set_glide(&mut self, glide: GlideVoice);
}

impl ChordVoice for Voice {
    fn started_sample(&self) -> u64 {
        self.started_sample
    }

    fn chord_pitch_st(&self) -> f32 {
        f32::from(self.midi_note)
    }

    fn held_at(&self, clock: u64) -> bool {
        self.active
            && !self.declick.is_fading()
            && self.started_sample < clock
            && self.note_off_sample > clock
            && !self.amp_env.is_releasing()
    }

    fn set_glide(&mut self, glide: GlideVoice) {
        self.glide = glide;
    }
}

impl ChordVoice for SampleVoice {
    fn started_sample(&self) -> u64 {
        self.started_sample
    }

    fn chord_pitch_st(&self) -> f32 {
        self.note_st
    }

    fn held_at(&self, clock: u64) -> bool {
        self.active
            && !self.declick.is_fading()
            && self.started_sample < clock
            && self.released_sample > clock
            && !self.shape.amp_env.is_releasing()
    }

    fn set_glide(&mut self, glide: GlideVoice) {
        self.glide = glide;
    }
}

/// Adds the note `(clock, pitch_st)` to the slot's chord; every note counts, so turning Glide on
/// slides from the last note played. While Glide is on, it then sets the slide of every voice
/// that started on the chord's frame from the previous chord.
fn glide_chord<V: ChordVoice, const LANES: usize>(
    pool: &mut crate::synth::voice_pool::VoicePool<V, LANES>,
    voicing: &mut SlotVoicing,
    slot: usize,
    (clock, pitch_st): (u64, f32),
    sample_rate: u32,
) {
    let glide = voicing.glide;
    voicing.chords.note_on(clock, pitch_st, glide.mode, || {
        glide.is_active()
            && pool.slot_lanes(slot).is_some_and(|lanes| {
                lanes
                    .iter()
                    .any(|lane| pool.lane(*lane).is_some_and(|voice| voice.held_at(clock)))
            })
    });
    if !glide.is_active() {
        return;
    }
    let chords = voicing.chords;
    let mut lane_indices = [0; LANES];
    let Some(lanes) = pool.slot_lanes(slot) else {
        return;
    };
    let lane_count = lanes.len();
    lane_indices[..lane_count].copy_from_slice(lanes);
    for lane in lane_indices.into_iter().take(lane_count) {
        let Some(voice) = pool.lane_mut(lane) else {
            continue;
        };
        if voice.is_active() && voice.started_sample() == chords.clock() {
            voice.set_glide(glide_from(
                &chords,
                voice.chord_pitch_st(),
                &glide,
                sample_rate,
            ));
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
