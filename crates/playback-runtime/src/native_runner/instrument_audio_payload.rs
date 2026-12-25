use super::pad_assignment::sample_assignments_payload;
use super::{NativeInstrumentSlot, NativePadStamp, Value};
use crate::native_runner::InstrumentType;
use serde_json::json;

/// `level` is always written, `null` for Base, so loading a patch replaces an earlier level.
fn pad_stamp_payload(stamp: &NativePadStamp) -> Value {
    json!({
        "tuneSemis": stamp.tune_semis,
        "tuneCents": stamp.tune_cents,
        "level": stamp.level,
    })
}

/// An instrument as a patch saves it, its Drum kit with its pads.
pub(super) fn instrument_audio_payload(instrument: &NativeInstrumentSlot) -> Value {
    let mut payload = instrument_payload_without_kit(instrument);
    payload["drum"] = instrument.drum_pads.payload_with(&instrument.drum_config);
    payload
}

pub(super) fn instrument_payload_without_kit(instrument: &NativeInstrumentSlot) -> Value {
    let sample_slots = instrument
        .sample_paths
        .iter()
        .zip(&instrument.sample_playback)
        .map(|(path, playback)| {
            json!({
                "path": path,
                "loop": playback.loop_mode,
                "startPct": playback.start_pct,
                "loopStartPct": playback.loop_start_pct,
                "loopEndPct": playback.loop_end_pct,
                "loopFadeMs": playback.loop_fade_ms
            })
        })
        .collect::<Vec<_>>();
    json!({
        "type": instrument.kind,
        "noteBehavior": if instrument.kind.strikes() { "oneshot" } else { instrument.note_behavior.wire_name() },
        "noteOff": if instrument.note_off_cuts { "cut" } else { "ignore" },
        "velocityScalePct": instrument.velocity_shape.scale_pct,
        "velocityCurve": super::velocity_shape::curve_id(instrument.velocity_shape.curve),
        "bendRange": instrument.bend_range,
        "vibrato": instrument.vibrato.payload(),
        "glide": instrument.glide_unison.glide_payload(),
        "unison": instrument.glide_unison.unison_payload(),
        "maxVoices": instrument.glide_unison.max_voices(),
        "gateMode": instrument.gate.mode_wire(),
        "gateMs": instrument.gate.ms,
        "gateNote": instrument.gate.note,
        "autoName": instrument.auto_name,
        "name": instrument.name,
        "synth": instrument.synth_config,
        "fm": instrument.fm_config,
        "pluck": instrument.pluck_config,
        "tileStamp": pad_stamp_payload(&instrument.pad_stamp),
        "sample": {
            "selectedSlot": instrument.selected_sample_slot,
            "baseVelocity": instrument.sample_base_velocity,
            "slots": sample_slots,
            "assignments": sample_assignments_payload(&instrument.sample_assignments),
            "tuneSemis": instrument.sample_tune_semis,
            "amp": {
                "gainPct": instrument.sample_gain_pct,
                "velocitySensitivityPct": instrument.sample_amp_velocity_sensitivity_pct
            },
            "ampEnv": instrument.sample_amp_env,
            "filter": instrument.sample_filter,
            "filterEnv": instrument.sample_filter_env,
            "velocityLevelsEnabled": instrument.sample_velocity_levels_enabled,
            "followTranspose": instrument.sample_follow_transpose,
            "followPitch": instrument.sample_follow_pitch,
            "velocityLevels": {
                "high": instrument.sample_velocity_high,
                "medium": instrument.sample_velocity_medium,
                "low": instrument.sample_velocity_low
            }
        },
        "midi": {
            "enabled": instrument.midi_enabled,
            "channel": instrument.midi_channel,
            "velocity": instrument.midi_velocity
        },
        "midiDrum": instrument.midi_drum.payload(),
        "mixer": {
            "volume": instrument.volume,
            "pan": instrument.pan_pos,
            "route": instrument.route
        }
    })
}

pub(super) fn instrument_payload_owns_sample_bank(payload: &Value) -> bool {
    payload
        .get("type")
        .and_then(Value::as_str)
        .is_some_and(|kind| kind == InstrumentType::Sampler.wire_name())
        && payload.get("sample").is_some_and(Value::is_object)
}
