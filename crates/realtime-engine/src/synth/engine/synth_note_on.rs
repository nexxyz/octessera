//! Starting a Synth, FM, Plucked or Drum note: a voice per note, or one per Unison copy, each
//! taking a free lane or one a steal frees, then the note's place in its slot's Glide chord.

use super::voice_budget::split_steal;
use super::*;

impl SynthEngine {
    pub(super) fn note_on_with_drum(
        &mut self,
        instrument_slot: u8,
        midi_note: u8,
        velocity: u8,
        duration_ms: u32,
        drum: Option<(DrumVoiceConfig, i16, u8, u8)>,
    ) {
        let slot = usize::from(instrument_slot);
        if slot >= INSTRUMENT_SLOT_COUNT {
            return;
        }
        #[cfg(feature = "routing-tree-executor")]
        if self.routing_tree_assignment.is_some() {
            self.routing_tree_mark_note_event();
        }
        if !self.voice_pools_home() {
            return;
        }
        let event_sample_clock = self
            .master_cut
            .start_after(self.event_block_sample_clock() + u64::from(self.event_frame_offset));
        if self.slot_kind[slot] == InstrumentKind::Sample && drum.is_none() {
            self.sample_note_on(slot, midi_note, velocity);
            return;
        }
        if !matches!(
            self.slot_kind[slot],
            InstrumentKind::Synth
                | InstrumentKind::Fm
                | InstrumentKind::Pluck
                | InstrumentKind::Drum
        ) {
            return;
        }
        if (self.slot_kind[slot] == InstrumentKind::Drum) != drum.is_some() {
            return;
        }
        if !self.synth_voice_pool.has_home() {
            return;
        }
        let v = velocity.max(1);
        let duration_samples = ms_to_samples(duration_ms as f32, self.sample_rate).max(1) as u64;
        let unison = match drum {
            Some(_) => crate::synth::unison::UnisonConfig::default(),
            None => self.voicing[slot].unison,
        };
        let copies = usize::from(unison.voices.max(1));
        let note = SynthNoteStart {
            slot,
            midi_note,
            velocity: v,
            note_off_sample: event_sample_clock.saturating_add(duration_samples),
            started_sample: event_sample_clock,
            drum,
            copies: copies as u8,
        };
        if copies > 1
            && self.voice_stealing_mode == VoiceStealingMode::None
            && self.synth_voice_pool.inactive_lane_count() < copies
        {
            self.record_voice_admission_drop();
            return;
        }
        let group = if copies > 1 {
            self.next_unison_group()
        } else {
            0
        };
        let mut admitted = 0;
        for copy in 0..copies {
            let voice = UnisonCopy::of(&unison, copy, copies);
            if !self.admit_synth_copy(&note, voice, group) {
                break;
            }
            admitted += 1;
        }
        if admitted == 0 {
            return;
        }
        self.active_synth_slots[slot] = true;
        if admitted < copies {
            self.fade_unison_group(slot, group);
            return;
        }
        if drum.is_none() {
            self.glide_synth_chord(slot, event_sample_clock, midi_note);
        }

        self.enforce_voice_budgets();
    }

    /// Admits one voice of a note: the whole note, or one of its Unison copies. False when the
    /// pool had no lane for it.
    fn admit_synth_copy(&mut self, note: &SynthNoteStart, copy: UnisonCopy, group: u32) -> bool {
        let UnisonCopy {
            cents,
            phase,
            gain,
            seed,
        } = copy;
        let SynthNoteStart {
            slot,
            midi_note,
            velocity: v,
            note_off_sample,
            started_sample: event_sample_clock,
            drum,
            copies,
        } = *note;
        let mut freq = midi_note_to_hz(midi_note);
        if cents != 0.0 {
            freq *= 2.0_f32.powf(cents / 1200.0);
        }
        self.synth_voice_pool.compact_slot_lanes(slot);
        let active = self.synth_voice_pool.sounding_count_for_slot(slot);
        let first_inactive_lane = self.synth_voice_pool.first_inactive_lane();
        if self.voice_stealing_mode == VoiceStealingMode::None && first_inactive_lane.is_none() {
            self.record_voice_admission_drop();
            return false;
        }
        let victim_lane = if active >= self.slot_voice_limit(slot).max(usize::from(copies)) {
            self.synth_slot_steal_lane(slot, group)
        } else if first_inactive_lane.is_none() {
            self.synth_global_steal_lane(group)
        } else {
            None
        };
        let (victim_lane, faded_victim) = split_steal(victim_lane, first_inactive_lane);
        let victim_note = victim_lane
            .or(faded_victim)
            .and_then(|lane| self.synth_voice_pool.lane(lane))
            .map(|victim| (usize::from(victim.instrument_slot), victim.unison_group));
        let lane = victim_lane.or(first_inactive_lane).unwrap_or(0);
        let cfg = self.instruments[slot];
        let amp_env = EnvState::note_on(cfg.amp_env, self.sample_rate);
        let filt_env = EnvState::note_on(cfg.filter_env, self.sample_rate);
        let pluck = if let render_voice::VoiceSource::Pluck { settings } =
            self.synth_render_configs[slot].source
        {
            let mut pluck = crate::synth::pluck_string::PluckState::note_on(
                freq,
                self.sample_rate,
                midi_note,
                v,
                settings,
            );
            if seed != 0 {
                pluck.seed = (pluck.seed ^ seed).max(1);
            }
            pluck
        } else {
            crate::synth::pluck_string::PluckState::off()
        };
        let (declick, hand_off) = victim_lane.map_or((StealDeclick::default(), None), |victim| {
            self.synth_voice_pool.steal_declick(victim, slot)
        });
        let mut voice = Voice {
            active: true,
            instrument_slot: slot as u8,
            midi_note,
            velocity: v,
            velocity_norm: 0.0,
            note_off_sample,
            started_sample: event_sample_clock,
            output_gain: self.synth_render_configs[slot].amp_gain * render_voice::SYNTH_HEADROOM,
            freq_hz: freq,
            bend_st: self.mods[slot].bend_st,
            vibrato: crate::synth::vibrato::VibratoVoice::start(&self.mods[slot].vibrato),
            glide: Default::default(),
            unison_group: group,
            unison_copies: copies,
            unison_gain: gain,
            osc1_inc: 0.0,
            osc2_inc: 0.0,
            render_revision: 0,
            phase1: phase,
            phase2: phase,
            fm: self.slot_kind[slot] == InstrumentKind::Fm,
            pluck_voice: self.slot_kind[slot] == InstrumentKind::Pluck,
            drum_voice: drum.is_some(),
            drum_pad: drum.map_or(0, |(_, _, pad, _)| pad),
            drum_tile: drum.map_or(0, |(_, _, _, tile)| tile),
            drum: if let Some((kit_voice, local_cents, _, _)) = drum {
                crate::synth::drum_state::DrumState::note_on(
                    kit_voice,
                    local_cents,
                    v,
                    lane,
                    self.sample_rate,
                )
            } else {
                crate::synth::drum_state::DrumState::off()
            },
            pluck,
            source_generation: self.synth_render_configs[slot].source_generation,
            fm_index_limit: 0.0,
            fm_modulator_raw_inc: 0.0,
            fm_index_fundamental: 0.0,
            fm_index_second: 0.0,
            fm_direct_mix: 0.0,
            fm_normalization: 1.0,
            fm_neutral: true,
            filter_key_scale: 1.0,
            filter_control_countdown: 0,
            filter_cc: f32::NAN,
            filter_resonance_cc: f32::NAN,
            index_env: if let render_voice::VoiceSource::Fm { index_env, .. } =
                self.synth_render_configs[slot].source
            {
                EnvState::note_on(index_env, self.sample_rate)
            } else {
                EnvState::note_on(FmConfig::default().index_env, self.sample_rate)
            },
            amp_env,
            filt_env,
            filt: BiquadState::new(),
            last_output: 0.0,
            declick,
        };
        refresh_synth_voice_render_cache(
            &mut voice,
            &self.synth_render_configs[slot],
            self.sample_rate,
            self.synth_render_revisions[slot],
        );
        if !self
            .synth_voice_pool
            .replace_lane_for_admission(lane, slot, victim_lane, voice)
        {
            self.record_voice_admission_drop();
            return false;
        }
        self.synth_voice_pool.hand_off_steal_output(hand_off);
        if let Some(victim) = faded_victim {
            self.synth_voice_pool.fade_out_lane(victim);
        }
        if let Some((victim_slot, victim_group)) = victim_note {
            self.fade_unison_group(victim_slot, victim_group);
        }
        if victim_lane.is_some() || faded_victim.is_some() {
            self.record_voice_steal();
        }
        true
    }
}

/// What every voice of one synth or drum note shares, whether it sounds once or as Unison copies.
#[derive(Clone, Copy)]
struct SynthNoteStart {
    slot: usize,
    midi_note: u8,
    velocity: u8,
    note_off_sample: u64,
    started_sample: u64,
    drum: Option<(DrumVoiceConfig, i16, u8, u8)>,
    /// How many copies the note sounds; Max Voices always fits them all.
    copies: u8,
}

/// How one voice of a note differs from the note: a Unison copy's detune, oscillator phase,
/// level and Plucked excitation; a note sounding once plays plain.
#[derive(Clone, Copy)]
struct UnisonCopy {
    cents: f32,
    phase: f32,
    gain: f32,
    /// Mixed into a Plucked copy's noise seed, so the copies start from different plucks.
    seed: u32,
}

impl UnisonCopy {
    fn of(unison: &crate::synth::unison::UnisonConfig, copy: usize, copies: usize) -> Self {
        if copies <= 1 {
            return Self {
                cents: 0.0,
                phase: 0.0,
                gain: 1.0,
                seed: 0,
            };
        }
        Self {
            cents: unison.copy_cents(copy),
            phase: crate::synth::unison::copy_phase(copy, copies),
            gain: (copies as f32).sqrt().recip(),
            seed: (copy as u32).wrapping_mul(0x2545_f491),
        }
    }
}
