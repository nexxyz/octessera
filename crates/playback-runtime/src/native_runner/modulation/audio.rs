use super::super::json_voice_fields::JsonVoice;
use super::super::voice_param_rows::sampler_row;
use super::super::voice_shaping_rows::shaping_row;
use super::super::Value;
use super::keys::{parse_fx_bus_binding_key, parse_instrument_binding_key};
use super::target::{classify_key, TargetMode, TargetValueKind};
use crate::native_menu::{SAMPLE_LOOP_MODES, SAMPLE_START_MAX_PCT};
use crate::protocol::RuntimeAudioCommand;
use realtime_engine::synth::FxParamId;

pub(crate) fn is_live_link_lfo_target(key: &str) -> bool {
    let Some((value_kind, mode, _)) = classify_key(key) else {
        return false;
    };
    if value_kind != TargetValueKind::Numeric || mode != TargetMode::Numeric {
        return false;
    }
    if super::tempo::is_tempo_key(key) {
        return true;
    }
    if let Some((_, field)) = super::super::fx_param_specs::fx_slot_param_key(key) {
        return realtime_safe_fx_param_id(field).is_some();
    }
    if let Some((_index, slot, field)) = parse_fx_bus_binding_key(key) {
        return matches!((slot, field), ("bus", "pan" | "volume"));
    }
    parse_instrument_binding_key(key)
        .is_some_and(|(_index, field)| super::target_table::instrument_field_is_live(field))
}

pub(in crate::native_runner) fn realtime_safe_fx_param_id(field: &str) -> Option<FxParamId> {
    Some(match field {
        "amountPct" => FxParamId::AmountPct,
        "attackMs" => FxParamId::AttackMs,
        "bits" => FxParamId::Bits,
        "centerHz" => FxParamId::CenterHz,
        "chancePct" => FxParamId::ChancePct,
        "clip" => FxParamId::Clip,
        "cracklePct" => FxParamId::CracklePct,
        "damp" => FxParamId::Damp,
        "decay" => FxParamId::Decay,
        "depthPct" => FxParamId::DepthPct,
        "drive" => FxParamId::Drive,
        "feedback" => FxParamId::Feedback,
        "highGainDb" => FxParamId::HighGainDb,
        "lowGainDb" => FxParamId::LowGainDb,
        "makeupDb" => FxParamId::MakeupDb,
        "midFreqHz" => FxParamId::MidFreqHz,
        "midGainDb" => FxParamId::MidGainDb,
        "midQ" => FxParamId::MidQ,
        "mixPct" => FxParamId::MixPct,
        "noisePct" => FxParamId::NoisePct,
        "q" => FxParamId::Q,
        "rateDiv" => FxParamId::RateDiv,
        "rateHz" => FxParamId::RateHz,
        "ratio" => FxParamId::Ratio,
        "releaseMs" => FxParamId::ReleaseMs,
        "saturationPct" => FxParamId::SaturationPct,
        "shiftSemis" => FxParamId::ShiftSemis,
        "sliceMs" => FxParamId::SliceMs,
        "spreadPct" => FxParamId::SpreadPct,
        "threshold" => FxParamId::Threshold,
        "timeMs" => FxParamId::TimeMs,
        "timeMode" => FxParamId::TimeMode,
        "timePulses" => FxParamId::TimePulses,
        "rateMode" => FxParamId::RateMode,
        "ratePulses" => FxParamId::RatePulses,
        "phaseLock" => FxParamId::PhaseLock,
        "phaseDeg" => FxParamId::PhaseDeg,
        "sliceMode" => FxParamId::SliceMode,
        "slicePulses" => FxParamId::SlicePulses,
        "releaseMode" => FxParamId::ReleaseMode,
        "releasePulses" => FxParamId::ReleasePulses,
        "thresholdDb" => FxParamId::ThresholdDb,
        "warpDepthPct" => FxParamId::WarpDepthPct,
        _ => return None,
    })
}

/// What a sample slot field sends the engine live: a Loop only loops in Note Mode hold, as a
/// slot reload has it, so in oneshot it goes out as `off` while the saved choice stays.
pub(in crate::native_runner) fn sounding_sample_value(
    instrument: &super::super::NativeInstrumentSlot,
    field: &str,
    value: &Value,
) -> Value {
    if instrument.note_behavior != platform_core::NoteBehavior::Hold
        && super::target_table::sample_slot_field(field) == Some("loop")
    {
        Value::from("off")
    } else {
        value.clone()
    }
}

/// A sample slot's Start (`sample.slots.2.startPct`), Loop, Loop Start, Loop End or Loop Fade as
/// the live bank parameter: a voice reads them when it starts, so the change reaches the next
/// hits without a slot reload.
fn sample_slot_audio_command(
    index: usize,
    field: &str,
    value: &Value,
) -> Option<RuntimeAudioCommand> {
    let value = match super::target_table::sample_slot_field(field)? {
        "startPct" => value
            .as_f64()?
            .round()
            .clamp(0.0, f64::from(SAMPLE_START_MAX_PCT)) as f32,
        "loop" => {
            let mode = value.as_str()?;
            SAMPLE_LOOP_MODES.iter().position(|known| *known == mode)? as f32
        }
        "loopStartPct" | "loopEndPct" | "loopFadeMs" => value.as_f64()? as f32,
        _ => return None,
    };
    Some(RuntimeAudioCommand::SetSampleBankParam {
        instrument_slot: index,
        generation: 0,
        path: field.into(),
        value,
    })
}

pub(in crate::native_runner) fn instrument_modulation_audio_command(
    index: usize,
    field: &str,
    value: &Value,
) -> Option<RuntimeAudioCommand> {
    if let Some(command) = sample_slot_audio_command(index, field, value) {
        return Some(command);
    }
    if let Some(on) = super::super::vibrato::switch_value(field, value) {
        return Some(super::super::vibrato::vibrato_audio_command(
            index,
            field,
            f32::from(u8::from(on)),
        ));
    }
    if let Some(value) = super::super::glide_unison::glide_unison_engine_value(field, value) {
        return Some(super::super::glide_unison::glide_unison_audio_command(
            index, field, value,
        ));
    }
    let value = value.as_f64()?;
    if let Some(value) = super::super::vibrato::vibrato_engine_value(field, value) {
        return Some(super::super::vibrato::vibrato_audio_command(
            index, field, value,
        ));
    }
    if let Some((voice, row)) = super::super::drum_config::voice_numeric_field(field) {
        let (min, max) = row.range;
        return Some(RuntimeAudioCommand::SetDrumParam {
            instrument_slot: index,
            voice: voice as u8,
            generation: 0,
            path: format!("drum.{}", row.path[0]),
            value: value.round().clamp(f64::from(min), f64::from(max)) as f32,
        });
    }
    if let Some((voice, numeric)) = JsonVoice::numeric_field(field) {
        return Some(voice.command(index, field, numeric.engine_value(value)));
    }
    if let Some(row) = sampler_row(field) {
        return Some(RuntimeAudioCommand::SetSampleBankParam {
            instrument_slot: index,
            generation: 0,
            path: field.into(),
            value: row.engine_value(value),
        });
    }
    match field {
        "mixer.volume" => Some(RuntimeAudioCommand::SetInstrumentMixer {
            instrument_slot: index,
            generation: 0,
            volume_pct: Some(value.clamp(0.0, 100.0) as f32),
            pan_pos: None,
        }),
        "mixer.pan" => Some(RuntimeAudioCommand::SetInstrumentMixer {
            instrument_slot: index,
            generation: 0,
            volume_pct: None,
            pan_pos: Some(value.round().clamp(0.0, 32.0) as usize),
        }),
        field if field.starts_with("synth.") => {
            let numeric = shaping_row(&field[6..], true)
                .or_else(|| super::super::synth_scalar_field(field))?
                .numeric();
            Some(RuntimeAudioCommand::SetSynthParam {
                instrument_slot: index,
                generation: 0,
                path: field.into(),
                value: numeric.engine_value(value),
            })
        }
        _ => None,
    }
}
