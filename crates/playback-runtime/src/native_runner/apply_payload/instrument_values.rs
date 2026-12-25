use super::super::config_dto::DrumDto;
use super::super::drum_pads::NativeDrumPads;
use super::super::pad_assignment::{stamp_level, stamp_offset, NativePadAssignment};
use super::super::velocity_shape::{set_velocity_shape_field, CURVE_FIELD, SCALE_FIELD};
use super::super::{
    sanitize_pan_position_payload, InstrumentDto, InstrumentType, NativeInstrumentSlot,
    NativePadStamp, NativeSamplePlayback, SampleDto, SampleSlotDto, TileStampDto,
    SAMPLE_SLOT_COUNT,
};
use crate::native_menu::{
    SAMPLE_GAIN_MAX_PCT, SAMPLE_LOOP_FADE_MAX_MS, SAMPLE_LOOP_MODES, SAMPLE_START_MAX_PCT,
};
use platform_core::NoteBehavior;
use serde_json::json;

pub(in crate::native_runner) fn apply_instrument_payload(
    slot: &InstrumentDto,
    instrument: &mut NativeInstrumentSlot,
) {
    if let Some(kind) = slot
        .r#type
        .as_deref()
        .and_then(InstrumentType::from_wire_name)
    {
        instrument.kind = kind;
    }
    if let Some(note_behavior) = slot
        .note_behavior
        .as_deref()
        .and_then(NoteBehavior::from_wire_name)
    {
        instrument.note_behavior = note_behavior;
    }
    if let Some(note_off) = &slot.note_off {
        instrument.note_off_cuts = note_off == "cut";
    }
    apply_pitch_and_velocity_shaping_payload(slot, instrument);
    instrument.gate.apply(
        slot.gate_mode.as_deref(),
        slot.gate_ms,
        slot.gate_note.as_deref(),
    );
    if let Some(auto_name) = slot.auto_name {
        instrument.auto_name = auto_name;
    }
    if let Some(name) = &slot.name {
        instrument.name.clone_from(name);
    }
    if let Some(stamp) = &slot.tile_stamp {
        instrument.pad_stamp = pad_stamp_from_payload(stamp);
    }
    if let Some(mixer) = &slot.mixer {
        if let Some(volume) = mixer.volume {
            instrument.volume = volume.min(100);
        }
        if let Some(pan_pos) = mixer.pan_pos {
            instrument.pan_pos = sanitize_pan_position_payload(u64::from(pan_pos));
        }
        if let Some(route) = mixer.route {
            instrument.route = route;
        }
    }
    if let Some(sample) = &slot.sample {
        apply_sample_payload(sample, instrument);
    }
    if let Some(synth) = &slot.synth {
        instrument.synth_config = json!(synth).into();
        if let Some(gain) = synth
            .amp
            .as_ref()
            .and_then(|amp| amp.gain_pct)
            .and_then(|gain| u8::try_from(gain).ok())
        {
            instrument.synth_gain_pct = gain.min(100);
        }
    }
    if let Some(fm) = &slot.fm {
        instrument.fm_config = json!(fm).into();
    }
    if let Some(pluck) = &slot.pluck {
        instrument.pluck_config = json!(pluck).into();
    }
    if let Some(drum) = &slot.drum {
        instrument.drum_pads = NativeDrumPads::from_payload(drum).into();
        let kit = DrumDto {
            assignments: None,
            velocity_levels: None,
            base_velocity: None,
            velocity_levels_enabled: None,
            follow_transpose: None,
            follow_pitch: None,
            ..drum.clone()
        };
        instrument.drum_config = json!(kit).into();
    }
    if let Some(midi) = &slot.midi {
        if let Some(enabled) = midi.enabled {
            instrument.midi_enabled = enabled;
        }
        if let Some(channel) = midi.channel {
            instrument.midi_channel = channel.clamp(1, 16);
        }
        if let Some(velocity) = midi.velocity {
            instrument.midi_velocity = velocity.clamp(1, 127);
        }
    }
    if let Some(midi_drum) = &slot.midi_drum {
        instrument.midi_drum.apply(midi_drum);
    }
}

fn apply_pitch_and_velocity_shaping_payload(
    slot: &InstrumentDto,
    instrument: &mut NativeInstrumentSlot,
) {
    for (field, value) in [
        (
            SCALE_FIELD,
            slot.velocity_scale_pct.map(serde_json::Value::from),
        ),
        (
            CURVE_FIELD,
            slot.velocity_curve.clone().map(serde_json::Value::from),
        ),
    ] {
        if let Some(value) = value {
            set_velocity_shape_field(&mut instrument.velocity_shape, field, &value);
        }
    }
    if let Some(bend_range) = slot.bend_range {
        instrument.bend_range = bend_range.min(super::super::slot_bend::MAX_BEND_RANGE);
    }
    if let Some(vibrato) = &slot.vibrato {
        instrument.vibrato.apply_payload(vibrato);
    }
    if let Some(glide) = &slot.glide {
        instrument.glide_unison.apply_glide(glide);
    }
    if let Some(unison) = &slot.unison {
        instrument.glide_unison.apply_unison(unison);
    }
    if let Some(voices) = slot.max_voices {
        instrument.glide_unison.apply_max_voices(voices);
    }
}

fn pad_stamp_from_payload(stamp: &TileStampDto) -> NativePadStamp {
    NativePadStamp {
        tune_semis: stamp_offset(stamp.tune_semis, 24),
        tune_cents: stamp_offset(stamp.tune_cents, 100),
        level: stamp_level(&stamp.level),
    }
}

fn apply_sample_payload(sample: &SampleDto, instrument: &mut NativeInstrumentSlot) {
    if let Some(selected_slot) = sample.selected_slot {
        instrument.selected_sample_slot = selected_slot.min(SAMPLE_SLOT_COUNT - 1);
    }
    if let Some(base_velocity) = sample.base_velocity {
        instrument.sample_base_velocity = base_velocity.clamp(1, 127);
    }
    if let Some(slots) = &sample.slots {
        for (sample_index, sample_slot) in slots.iter().take(SAMPLE_SLOT_COUNT).enumerate() {
            instrument.sample_paths[sample_index].clone_from(&sample_slot.path);
            instrument.sample_playback[sample_index] = sample_playback_from_payload(sample_slot);
        }
    }
    if let Some(assignments) = &sample.assignments {
        instrument.sample_assignments = assignments
            .iter()
            .filter_map(|assignment| {
                Some(NativePadAssignment::from_payload(
                    [assignment.x?, assignment.y?, assignment.sample_slot?],
                    &assignment.level,
                    assignment.tune_semis,
                    assignment.tune_cents,
                ))
            })
            .collect();
    }
    if let Some(tune) = sample.tune_semis {
        instrument.sample_tune_semis = tune.clamp(-24, 24);
    }
    if let Some(amp) = &sample.amp {
        if let Some(gain) = amp.gain_pct {
            instrument.sample_gain_pct = gain.min(SAMPLE_GAIN_MAX_PCT);
        }
        if let Some(velocity_sens) = amp.velocity_sensitivity_pct {
            instrument.sample_amp_velocity_sensitivity_pct = velocity_sens.min(100);
        }
    }
    if let Some(amp_env) = &sample.amp_env {
        instrument.sample_amp_env = json!(amp_env).into();
    }
    if let Some(filter) = &sample.filter {
        instrument.sample_filter = json!(filter).into();
    }
    if let Some(filter_env) = &sample.filter_env {
        instrument.sample_filter_env = json!(filter_env).into();
    }
    if let Some(enabled) = sample.velocity_levels_enabled {
        instrument.sample_velocity_levels_enabled = enabled;
    }
    if let Some(follow) = sample.follow_transpose {
        instrument.sample_follow_transpose = follow;
    }
    if let Some(follow) = sample.follow_pitch {
        instrument.sample_follow_pitch = follow;
    }
    if let Some(levels) = &sample.velocity_levels {
        for (level, target) in [
            (levels.high, &mut instrument.sample_velocity_high),
            (levels.medium, &mut instrument.sample_velocity_medium),
            (levels.low, &mut instrument.sample_velocity_low),
        ] {
            if let Some(level) = level {
                *target = level.clamp(1, 127);
            }
        }
    }
}

fn sample_playback_from_payload(slot: &SampleSlotDto) -> NativeSamplePlayback {
    let neutral = NativeSamplePlayback::default();
    let pct = |value: Option<u8>, fallback: u8| value.map_or(fallback, |value| value.min(100));
    let loop_start_pct = pct(slot.loop_start_pct, neutral.loop_start_pct).min(SAMPLE_START_MAX_PCT);
    NativeSamplePlayback {
        loop_mode: slot
            .loop_mode
            .as_deref()
            .and_then(|mode| SAMPLE_LOOP_MODES.into_iter().find(|known| *known == mode))
            .unwrap_or(neutral.loop_mode),
        start_pct: pct(slot.start_pct, neutral.start_pct).min(SAMPLE_START_MAX_PCT),
        loop_start_pct,
        loop_end_pct: pct(slot.loop_end_pct, neutral.loop_end_pct).max(loop_start_pct + 1),
        loop_fade_ms: slot
            .loop_fade_ms
            .map_or(neutral.loop_fade_ms, |ms| ms.min(SAMPLE_LOOP_FADE_MAX_MS)),
    }
}
