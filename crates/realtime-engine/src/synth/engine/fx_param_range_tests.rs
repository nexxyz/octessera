use super::super::super::fx_param::{apply_fx_param, ranged_fx_kind, FxParamId, FxParamMutation};
use super::super::super::fx_param_ranges::fx_param_range;
use super::super::super::fx_params::{compile_fx_bus_params, FxKind};
use super::super::super::tests::FX_KIND_NAMES;
use super::super::super::types::FxBusSlotConfig;

#[rustfmt::skip]
const EXPECTED: &[(&str, FxParamId, f32, f32, f32)] = &[
    ("tremolo", FxParamId::RateHz, 0.05, 40.0, 4.0),
    ("tremolo", FxParamId::DepthPct, 0.0, 100.0, 60.0),
    ("delay", FxParamId::Feedback, 0.0, 0.98, 0.35),
    ("delay", FxParamId::MixPct, 0.0, 100.0, 35.0),
    ("delay", FxParamId::SpreadPct, 0.0, 100.0, 0.0),
    ("delay", FxParamId::TimeMs, 1.0, 6000.0, 250.0),
    ("delay", FxParamId::TimeMode, 0.0, 1.0, 0.0),
    ("delay", FxParamId::TimePulses, 2.0, 96.0, 12.0),
    ("vibrato", FxParamId::RateHz, 0.02, 20.0, 0.8),
    ("vibrato", FxParamId::Feedback, -0.95, 0.95, 0.0),
    ("vibrato", FxParamId::MixPct, 0.0, 100.0, 100.0),
    ("chorus", FxParamId::RateHz, 0.02, 20.0, 0.8),
    ("chorus", FxParamId::Feedback, -0.95, 0.95, 0.0),
    ("chorus", FxParamId::MixPct, 0.0, 100.0, 45.0),
    ("flanger", FxParamId::RateHz, 0.02, 20.0, 0.8),
    ("flanger", FxParamId::Feedback, -0.95, 0.95, 0.35),
    ("flanger", FxParamId::MixPct, 0.0, 100.0, 45.0),
    ("filter_lfo", FxParamId::RateHz, 0.02, 20.0, 0.5),
    ("filter_lfo", FxParamId::DepthPct, 0.0, 100.0, 70.0),
    ("filter_lfo", FxParamId::CenterHz, 40.0, 12_000.0, 1600.0),
    ("filter_lfo", FxParamId::Q, 0.25, 20.0, 1.0),
    ("wah", FxParamId::RateHz, 0.02, 20.0, 1.2),
    ("wah", FxParamId::DepthPct, 0.0, 100.0, 70.0),
    ("wah", FxParamId::CenterHz, 40.0, 12_000.0, 900.0),
    ("wah", FxParamId::Q, 0.25, 20.0, 6.0),
    ("reverb", FxParamId::MixPct, 0.0, 100.0, 30.0),
    ("reverb", FxParamId::Decay, 0.0, 0.995, 0.72),
    ("reverb", FxParamId::Damp, 0.0, 0.98, 0.35),
    ("glitch", FxParamId::ChancePct, 0.0, 100.0, 8.0),
    ("glitch", FxParamId::SliceMs, 5.0, 500.0, 80.0),
    ("glitch", FxParamId::MixPct, 0.0, 100.0, 100.0),
    ("auto_pan", FxParamId::RateHz, 0.02, 20.0, 0.5),
    ("auto_pan", FxParamId::DepthPct, 0.0, 100.0, 100.0),
    ("duck", FxParamId::Threshold, 0.0, 1.0, 0.3),
    ("duck", FxParamId::AmountPct, 0.0, 100.0, 70.0),
    ("duck", FxParamId::AttackMs, 1.0, 500.0, 8.0),
    ("duck", FxParamId::ReleaseMs, 1.0, 5000.0, 100.0),
    ("saturator", FxParamId::Drive, 0.0, 20.0, 1.8),
    ("saturator", FxParamId::MixPct, 0.0, 100.0, 100.0),
    ("distortion", FxParamId::Drive, 0.0, 50.0, 2.5),
    ("distortion", FxParamId::Clip, 0.05, 1.0, 0.6),
    ("distortion", FxParamId::MixPct, 0.0, 100.0, 100.0),
    ("bitcrusher", FxParamId::RateDiv, 1.0, 128.0, 4.0),
    ("bitcrusher", FxParamId::Bits, 1.0, 16.0, 6.0),
    ("bitcrusher", FxParamId::MixPct, 0.0, 100.0, 100.0),
    ("compressor", FxParamId::ThresholdDb, -60.0, 0.0, -24.0),
    ("compressor", FxParamId::Ratio, 1.0, 20.0, 4.0),
    ("compressor", FxParamId::AttackMs, 1.0, 200.0, 10.0),
    ("compressor", FxParamId::ReleaseMs, 5.0, 2000.0, 100.0),
    ("compressor", FxParamId::MakeupDb, 0.0, 18.0, 0.0),
    ("compressor", FxParamId::MixPct, 0.0, 100.0, 100.0),
    ("eq", FxParamId::LowGainDb, -12.0, 12.0, 0.0),
    ("eq", FxParamId::MidGainDb, -12.0, 12.0, 0.0),
    ("eq", FxParamId::MidFreqHz, 40.0, 8000.0, 1000.0),
    ("eq", FxParamId::MidQ, 0.25, 20.0, 1.0),
    ("eq", FxParamId::HighGainDb, -12.0, 12.0, 0.0),
    ("eq", FxParamId::MixPct, 0.0, 100.0, 100.0),
    ("vinyl", FxParamId::SaturationPct, 0.0, 100.0, 15.0),
    ("vinyl", FxParamId::CracklePct, 0.0, 100.0, 8.0),
    ("vinyl", FxParamId::WarpDepthPct, 0.0, 100.0, 5.0),
    ("vinyl", FxParamId::MixPct, 0.0, 100.0, 100.0),
    ("tremolo", FxParamId::RateMode, 0.0, 1.0, 0.0),
    ("tremolo", FxParamId::RatePulses, 2.0, 768.0, 12.0),
    ("tremolo", FxParamId::PhaseLock, 0.0, 1.0, 1.0),
    ("tremolo", FxParamId::PhaseDeg, 0.0, 360.0, 270.0),
    ("vibrato", FxParamId::RateMode, 0.0, 1.0, 0.0),
    ("vibrato", FxParamId::RatePulses, 2.0, 768.0, 24.0),
    ("vibrato", FxParamId::PhaseLock, 0.0, 1.0, 1.0),
    ("vibrato", FxParamId::PhaseDeg, 0.0, 360.0, 270.0),
    ("chorus", FxParamId::RateMode, 0.0, 1.0, 0.0),
    ("chorus", FxParamId::RatePulses, 2.0, 768.0, 96.0),
    ("chorus", FxParamId::PhaseLock, 0.0, 1.0, 1.0),
    ("chorus", FxParamId::PhaseDeg, 0.0, 360.0, 270.0),
    ("flanger", FxParamId::RateMode, 0.0, 1.0, 0.0),
    ("flanger", FxParamId::RatePulses, 2.0, 768.0, 192.0),
    ("flanger", FxParamId::PhaseLock, 0.0, 1.0, 1.0),
    ("flanger", FxParamId::PhaseDeg, 0.0, 360.0, 270.0),
    ("filter_lfo", FxParamId::RateMode, 0.0, 1.0, 0.0),
    ("filter_lfo", FxParamId::RatePulses, 2.0, 768.0, 96.0),
    ("filter_lfo", FxParamId::PhaseLock, 0.0, 1.0, 1.0),
    ("filter_lfo", FxParamId::PhaseDeg, 0.0, 360.0, 270.0),
    ("wah", FxParamId::RateMode, 0.0, 1.0, 0.0),
    ("wah", FxParamId::RatePulses, 2.0, 768.0, 24.0),
    ("wah", FxParamId::PhaseLock, 0.0, 1.0, 1.0),
    ("wah", FxParamId::PhaseDeg, 0.0, 360.0, 270.0),
    ("auto_pan", FxParamId::RateMode, 0.0, 1.0, 0.0),
    ("auto_pan", FxParamId::RatePulses, 2.0, 768.0, 48.0),
    ("auto_pan", FxParamId::PhaseLock, 0.0, 1.0, 1.0),
    ("auto_pan", FxParamId::PhaseDeg, 0.0, 360.0, 270.0),
    ("glitch", FxParamId::SliceMode, 0.0, 1.0, 0.0),
    ("glitch", FxParamId::SlicePulses, 2.0, 24.0, 6.0),
    ("duck", FxParamId::ReleaseMode, 0.0, 1.0, 0.0),
    ("duck", FxParamId::ReleasePulses, 2.0, 96.0, 12.0),
    ("gate", FxParamId::Threshold, 0.0, 1.0, 0.1),
    ("gate", FxParamId::AmountPct, 0.0, 100.0, 100.0),
    ("gate", FxParamId::AttackMs, 1.0, 500.0, 2.0),
    ("gate", FxParamId::ReleaseMs, 1.0, 5000.0, 100.0),
    ("gate", FxParamId::ReleaseMode, 0.0, 1.0, 0.0),
    ("gate", FxParamId::ReleasePulses, 2.0, 96.0, 12.0),
    ("filter_follow", FxParamId::CenterHz, 40.0, 12_000.0, 500.0),
    ("filter_follow", FxParamId::AmountPct, -100.0, 100.0, 70.0),
    ("filter_follow", FxParamId::Q, 0.25, 20.0, 2.0),
    ("filter_follow", FxParamId::AttackMs, 1.0, 500.0, 5.0),
    ("filter_follow", FxParamId::ReleaseMs, 1.0, 5000.0, 100.0),
    ("filter_follow", FxParamId::ReleaseMode, 0.0, 1.0, 0.0),
    ("filter_follow", FxParamId::ReleasePulses, 2.0, 96.0, 12.0),
    ("vocoder", FxParamId::MixPct, 0.0, 100.0, 100.0),
    ("vocoder", FxParamId::ShiftSemis, -12.0, 12.0, 0.0),
    ("vocoder", FxParamId::NoisePct, 0.0, 100.0, 30.0),
    ("vocoder", FxParamId::AttackMs, 1.0, 100.0, 5.0),
    ("vocoder", FxParamId::ReleaseMs, 1.0, 5000.0, 40.0),
];

fn expected_range(kind: &str, id: FxParamId) -> Option<(f32, f32, f32)> {
    EXPECTED
        .iter()
        .find(|entry| entry.0 == kind && entry.1 == id)
        .map(|&(_, _, min, max, default)| (min, max, default))
}

fn compile_with(kind: &str, id: FxParamId, value: Option<f32>) -> FxBusSlotConfig {
    let mut params = std::collections::BTreeMap::new();
    if let Some(value) = value {
        params.insert(
            serde_json::to_value(id).unwrap().as_str().unwrap().to_string(),
            serde_json::json!(value),
        );
    }
    FxBusSlotConfig::Config {
        kind: kind.to_string(),
        params,
    }
}

/// Each kind's entry in `FX_KIND_NAMES`. A new `FxKind` fails to compile here until it has an
/// arm, and its arm's index fails to compile until the list holds its name.
fn listed_name(kind: FxKind) -> &'static str {
    match kind {
        FxKind::None => FX_KIND_NAMES[0],
        FxKind::Tremolo => FX_KIND_NAMES[1],
        FxKind::Delay => FX_KIND_NAMES[2],
        FxKind::Vibrato => FX_KIND_NAMES[3],
        FxKind::Chorus => FX_KIND_NAMES[4],
        FxKind::Flanger => FX_KIND_NAMES[5],
        FxKind::FilterLfo => FX_KIND_NAMES[6],
        FxKind::Wah => FX_KIND_NAMES[7],
        FxKind::Reverb => FX_KIND_NAMES[8],
        FxKind::Glitch => FX_KIND_NAMES[9],
        FxKind::AutoPan => FX_KIND_NAMES[10],
        FxKind::Duck => FX_KIND_NAMES[11],
        FxKind::Saturator => FX_KIND_NAMES[12],
        FxKind::Distortion => FX_KIND_NAMES[13],
        FxKind::Bitcrusher => FX_KIND_NAMES[14],
        FxKind::Compressor => FX_KIND_NAMES[15],
        FxKind::Eq => FX_KIND_NAMES[16],
        FxKind::Vinyl => FX_KIND_NAMES[17],
        FxKind::Gate => FX_KIND_NAMES[18],
        FxKind::FilterFollow => FX_KIND_NAMES[19],
        FxKind::Vocoder => FX_KIND_NAMES[20],
    }
}

#[test]
fn every_listed_name_parses_to_its_own_kind() {
    for name in FX_KIND_NAMES {
        let kind = FxKind::parse(name).unwrap_or_else(|| panic!("{name} does not parse"));
        assert_eq!(listed_name(kind), name);
    }
}

#[test]
fn every_kind_and_param_keeps_its_range() {
    for kind_name in FX_KIND_NAMES {
        let kind = FxKind::parse(kind_name).unwrap();
        for id in FxParamId::ALL {
            assert_eq!(
                fx_param_range(kind, id),
                expected_range(kind_name, id),
                "{kind_name} {id:?}"
            );
        }
    }
}

#[test]
fn compile_and_live_apply_share_every_range() {
    for kind_name in FX_KIND_NAMES {
        let kind = FxKind::parse(kind_name).unwrap();
        for id in FxParamId::ALL {
            let mut live = compile_fx_bus_params(&compile_with(kind_name, id, None));
            let Some((min, max, default)) = fx_param_range(kind, id) else {
                assert_eq!(
                    apply_fx_param(&mut live, id, 1.0),
                    FxParamMutation::Rejected,
                    "{kind_name} {id:?}"
                );
                continue;
            };
            for (input, bound) in [(None, default), (Some(-1.0e6), min), (Some(1.0e6), max)] {
                let mut params = compile_fx_bus_params(&compile_with(kind_name, id, input));
                assert_eq!(
                    apply_fx_param(&mut params, id, bound),
                    FxParamMutation::Unchanged,
                    "{kind_name} {id:?} {input:?}"
                );
            }
        }
    }
}

#[test]
fn compiled_params_keep_the_kind_their_ranges_come_from() {
    for kind_name in FX_KIND_NAMES {
        let kind = FxKind::parse(kind_name).unwrap();
        let params = compile_fx_bus_params(&FxBusSlotConfig::Kind(kind_name.into()));
        assert_eq!(ranged_fx_kind(&params), kind, "{kind_name}");
    }
}

#[test]
fn mod_delay_depth_stops_where_base_plus_depth_reaches_the_longest_delay() {
    for kind in ["vibrato", "chorus", "flanger"] {
        for (base, depth, expected) in [(80.0, 40.0, 20.0), (60.0, 40.0, 40.0), (8.0, 6.0, 6.0)] {
            let params = compile_fx_bus_params(&FxBusSlotConfig::Config {
                kind: kind.into(),
                params: [
                    ("baseMs".to_string(), serde_json::json!(base)),
                    ("depthMs".to_string(), serde_json::json!(depth)),
                ]
                .into_iter()
                .collect(),
            });
            let crate::synth::fx_params::FxBusParams::ModDelay {
                base_ms, depth_ms, ..
            } = params
            else {
                panic!("{kind} compiles to a mod delay");
            };
            assert_eq!((base_ms, depth_ms), (base, expected), "{kind} {base}+{depth}");
        }
    }
}
