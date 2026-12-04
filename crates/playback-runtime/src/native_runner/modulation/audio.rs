use super::super::json_voice_fields::{JsonVoice, NumericField};
use super::super::voice_shaping_rows::{shaping_row, ShapingRow};
use super::super::Value;
use super::keys::{
    parse_fx_bus_binding_key, parse_global_fx_binding_key, parse_instrument_binding_key,
};
use super::target::{classify_key, TargetMode, TargetValueKind};
use crate::native_menu::SAMPLE_GAIN_MAX_PCT;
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
    if let Some((_index, slot, field)) = parse_fx_bus_binding_key(key) {
        return match (slot, field) {
            ("bus", "panPos" | "volume") => true,
            ("slot1" | "slot2" | "slot3", field) if field.starts_with("params.") => {
                realtime_safe_fx_param_id(&field[7..]).is_some()
            }
            _ => false,
        };
    }
    if let Some((_index, field)) = parse_global_fx_binding_key(key) {
        return field
            .strip_prefix("params.")
            .is_some_and(|field| realtime_safe_fx_param_id(field).is_some());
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
        "q" => FxParamId::Q,
        "rateDiv" => FxParamId::RateDiv,
        "rateHz" => FxParamId::RateHz,
        "ratio" => FxParamId::Ratio,
        "releaseMs" => FxParamId::ReleaseMs,
        "saturationPct" => FxParamId::SaturationPct,
        "sliceMs" => FxParamId::SliceMs,
        "spreadPct" => FxParamId::SpreadPct,
        "threshold" => FxParamId::Threshold,
        "timeMs" => FxParamId::TimeMs,
        "thresholdDb" => FxParamId::ThresholdDb,
        "warpDepthPct" => FxParamId::WarpDepthPct,
        _ => return None,
    })
}

/// FM rows a modulation stores without a live engine command.
const FM_ROWS_WITHOUT_COMMAND: [&str; 4] = [
    "fm.ratioFineCents",
    "fm.velocityToIndexPct",
    "fm.modShapePct",
    "fm.modMixPct",
];

pub(in crate::native_runner) fn instrument_modulation_audio_command(
    index: usize,
    field: &str,
    value: &Value,
) -> Option<RuntimeAudioCommand> {
    let value = value.as_f64()?;
    if let Some((voice, param, min, max)) = super::super::drum_config::voice_numeric_field(field) {
        return Some(RuntimeAudioCommand::SetDrumParam {
            instrument_slot: index,
            voice: voice as u8,
            generation: 0,
            path: format!("drum.{param}"),
            value: value.round().clamp(f64::from(min), f64::from(max)) as f32,
        });
    }
    if let Some((voice, numeric)) = JsonVoice::numeric_field(field) {
        return (!FM_ROWS_WITHOUT_COMMAND.contains(&field))
            .then(|| voice.command(index, field, numeric.engine_value(value)));
    }
    let sample_bank = |value| {
        Some(RuntimeAudioCommand::SetSampleBankParam {
            instrument_slot: index,
            generation: 0,
            path: field.into(),
            value,
        })
    };
    match field {
        "mixer.volume" => Some(RuntimeAudioCommand::SetInstrumentMixer {
            instrument_slot: index,
            generation: 0,
            volume_pct: Some(value.clamp(0.0, 100.0) as f32),
            pan_pos: None,
        }),
        "mixer.panPos" => Some(RuntimeAudioCommand::SetInstrumentMixer {
            instrument_slot: index,
            generation: 0,
            volume_pct: None,
            pan_pos: Some(value.round().clamp(0.0, 32.0) as usize),
        }),
        field if field.starts_with("synth.") => {
            let numeric = shaping_row(&field[6..], true)
                .map(ShapingRow::numeric)
                .or_else(|| super::super::synth_scalar_field(field).map(NumericField::from))?;
            Some(RuntimeAudioCommand::SetSynthParam {
                instrument_slot: index,
                generation: 0,
                path: field.into(),
                value: numeric.engine_value(value),
            })
        }
        "sample.filter.cutoffHz"
        | "sample.filter.resonance"
        | "sample.amp.velocitySensitivityPct" => {
            sample_bank(ShapingRow::numeric(shaping_row(&field[7..], false)?).engine_value(value))
        }
        "sample.tuneSemis" => sample_bank(value.round().clamp(-24.0, 24.0) as f32),
        "sample.amp.gainPct" => {
            sample_bank(value.clamp(0.0, f64::from(SAMPLE_GAIN_MAX_PCT)) as f32)
        }
        _ => None,
    }
}
