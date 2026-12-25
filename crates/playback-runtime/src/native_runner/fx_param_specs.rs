use super::timing_rows::{timing_group, TimingSection};
use realtime_engine::synth::fx_listens_to_source;

/// One bus or master FX number parameter: its saved key, menu label, encoder range and
/// step in menu units, menu units per saved unit, and the value shown when it is unsaved.
pub(crate) struct FxParam {
    pub(crate) key: &'static str,
    pub(crate) label: &'static str,
    pub(crate) min: i32,
    pub(crate) max: i32,
    pub(crate) step: i32,
    pub(crate) scale: f64,
    pub(crate) default: f64,
}

impl FxParam {
    pub(crate) fn saved_range(&self) -> (f64, f64) {
        (
            f64::from(self.min) / self.scale,
            f64::from(self.max) / self.scale,
        )
    }
}

const fn param(
    key: &'static str,
    label: &'static str,
    min: i32,
    max: i32,
    step: i32,
    scale: f64,
    default: f64,
) -> FxParam {
    FxParam {
        key,
        label,
        min,
        max,
        step,
        scale,
        default,
    }
}

const MIX: FxParam = param("mixPct", "Mix", 0, 100, 1, 1.0, 100.0);
pub(crate) const DELAY_TIME_MS: FxParam = param("timeMs", "Time", 1, 6000, 5, 1.0, 250.0);

/// A bus LFO's Rate Note: an index into `LFO_PERIOD_OPTIONS`, 1/32T to 8/1.
const fn rate_note(default: f64) -> FxParam {
    param("rateNote", "Rate Note", 0, 17, 1, 1.0, default)
}

/// A locked bus LFO's Phase: where in its wave it sits on the beat, in degrees as the instrument
/// Vibrato's (0 the middle rising, 90 the top), from the bottom, where it always sat.
const PHASE: FxParam = param("phaseDeg", "Phase", 0, 360, 5, 1.0, 270.0);

/// Vibrato, Chorus and Flanger share their rows and ranges; only the defaults differ.
const fn modulation(
    mix: f64,
    rate_note_default: f64,
    depth_ms: f64,
    base_ms: f64,
    feedback: f64,
) -> [FxParam; 7] {
    [
        param("mixPct", "Mix", 0, 100, 1, 1.0, mix),
        param("rateHz", "Rate", 2, 2000, 5, 100.0, 0.8),
        rate_note(rate_note_default),
        PHASE,
        param("depthMs", "Depth", 0, 400, 1, 10.0, depth_ms),
        param("baseMs", "Base", 1, 800, 1, 10.0, base_ms),
        param("feedback", "Feedback", -95, 95, 1, 100.0, feedback),
    ]
}

/// Filter LFO and Wah share their rows and ranges; only the defaults differ.
const fn filter_sweep(
    rate_hz: f64,
    rate_note_default: f64,
    center_hz: f64,
    q: f64,
) -> [FxParam; 6] {
    [
        param("rateHz", "Rate", 2, 2000, 5, 100.0, rate_hz),
        rate_note(rate_note_default),
        PHASE,
        param("centerHz", "Center", 40, 12000, 20, 1.0, center_hz),
        param("depthPct", "Depth", 0, 100, 1, 1.0, 70.0),
        param("q", "Q", 25, 2000, 25, 100.0, q),
    ]
}

/// Each FX type's number parameters in menu row order. A timing group's Mode row shows above its
/// first fixed row, and only the rows the mode picks show (see `timing_rows`); a note row holds an
/// index into `LFO_PERIOD_OPTIONS`. An FX that listens to a source shows Source and Source Tap
/// first.
const FX_PARAMS: [(&str, &[FxParam]); 20] = [
    (
        "duck",
        &[
            param("threshold", "Threshold", 0, 100, 1, 100.0, 0.3),
            param("amountPct", "Amount", 0, 100, 1, 1.0, 70.0),
            param("attackMs", "Attack", 1, 500, 1, 1.0, 8.0),
            param("releaseMs", "Release", 1, 5000, 5, 1.0, 100.0),
            param("releaseNote", "Release Note", 0, 11, 1, 1.0, 5.0),
        ],
    ),
    (
        "gate",
        &[
            param("threshold", "Threshold", 0, 100, 1, 100.0, 0.1),
            param("amountPct", "Amount", 0, 100, 1, 1.0, 100.0),
            param("attackMs", "Attack", 1, 500, 1, 1.0, 2.0),
            param("releaseMs", "Release", 1, 5000, 5, 1.0, 100.0),
            param("releaseNote", "Release Note", 0, 11, 1, 1.0, 5.0),
        ],
    ),
    (
        "filter_follow",
        &[
            param("centerHz", "Center", 40, 12000, 20, 1.0, 500.0),
            param("amountPct", "Amount", -100, 100, 1, 1.0, 70.0),
            param("q", "Q", 25, 2000, 25, 100.0, 2.0),
            param("attackMs", "Attack", 1, 500, 1, 1.0, 5.0),
            param("releaseMs", "Release", 1, 5000, 5, 1.0, 100.0),
            param("releaseNote", "Release Note", 0, 11, 1, 1.0, 5.0),
        ],
    ),
    (
        "vocoder",
        &[
            param("mixPct", "Mix", 0, 100, 1, 1.0, 100.0),
            param("shiftSemis", "Shift", -12, 12, 1, 1.0, 0.0),
            param("noisePct", "Noise", 0, 100, 1, 1.0, 30.0),
            param("attackMs", "Attack", 1, 100, 1, 1.0, 5.0),
            param("releaseMs", "Release", 1, 5000, 5, 1.0, 40.0),
        ],
    ),
    (
        "delay",
        &[
            param("mixPct", "Mix", 0, 100, 1, 1.0, 35.0),
            param("spreadPct", "Spread", 0, 100, 1, 1.0, 0.0),
            DELAY_TIME_MS,
            param("timeNote", "Time Note", 0, 11, 1, 1.0, 5.0),
            param("feedback", "Feedback", 0, 98, 1, 100.0, 0.35),
        ],
    ),
    (
        "tremolo",
        &[
            param("rateHz", "Rate", 5, 4000, 5, 100.0, 4.0),
            rate_note(5.0),
            PHASE,
            param("depthPct", "Depth", 0, 100, 1, 1.0, 60.0),
        ],
    ),
    (
        "saturator",
        &[MIX, param("drive", "Drive", 0, 200, 1, 10.0, 1.8)],
    ),
    (
        "distortion",
        &[
            MIX,
            param("drive", "Drive", 0, 500, 5, 10.0, 2.5),
            param("clip", "Clip", 5, 100, 5, 100.0, 0.6),
        ],
    ),
    (
        "bitcrusher",
        &[
            MIX,
            param("bits", "Bits", 1, 16, 1, 1.0, 6.0),
            param("rateDiv", "Downsample", 1, 128, 1, 1.0, 4.0),
        ],
    ),
    ("vibrato", &modulation(100.0, 7.0, 6.0, 8.0, 0.0)),
    ("chorus", &modulation(45.0, 11.0, 14.0, 22.0, 0.0)),
    ("flanger", &modulation(45.0, 13.0, 2.0, 3.0, 0.35)),
    ("filter_lfo", &filter_sweep(0.5, 11.0, 1600.0, 1.0)),
    ("wah", &filter_sweep(1.2, 7.0, 900.0, 6.0)),
    (
        "reverb",
        &[
            param("mixPct", "Mix", 0, 100, 1, 1.0, 30.0),
            param("decay", "Decay", 0, 995, 5, 1000.0, 0.72),
            param("damp", "Damp", 0, 98, 1, 100.0, 0.35),
        ],
    ),
    (
        "auto_pan",
        &[
            param("rateHz", "Rate", 2, 2000, 5, 100.0, 0.5),
            rate_note(9.0),
            PHASE,
            param("depthPct", "Depth", 0, 100, 1, 1.0, 100.0),
        ],
    ),
    (
        "glitch",
        &[
            MIX,
            param("chancePct", "Chance", 0, 100, 1, 1.0, 8.0),
            param("sliceMs", "Slice", 5, 500, 5, 1.0, 80.0),
            param("sliceNote", "Slice Note", 0, 7, 1, 1.0, 3.0),
        ],
    ),
    (
        "compressor",
        &[
            MIX,
            param("thresholdDb", "Threshold", -120, 0, 1, 2.0, -24.0),
            param("ratio", "Ratio", 2, 40, 1, 2.0, 4.0),
            param("attackMs", "Attack", 1, 200, 1, 1.0, 10.0),
            param("releaseMs", "Release", 5, 2000, 5, 1.0, 100.0),
            param("makeupDb", "Makeup", 0, 36, 1, 2.0, 0.0),
        ],
    ),
    (
        "eq",
        &[
            MIX,
            param("lowGainDb", "Low Gain", -24, 24, 1, 2.0, 0.0),
            param("midGainDb", "Mid Gain", -24, 24, 1, 2.0, 0.0),
            param("highGainDb", "High Gain", -24, 24, 1, 2.0, 0.0),
            param("midFreqHz", "Mid Freq", 40, 8000, 10, 1.0, 1000.0),
            param("midQ", "Mid Q", 25, 2000, 25, 100.0, 1.0),
        ],
    ),
    (
        "vinyl",
        &[
            MIX,
            param("saturationPct", "Saturation", 0, 100, 1, 1.0, 15.0),
            param("cracklePct", "Crackle", 0, 100, 1, 1.0, 8.0),
            param("warpDepthPct", "Warp Depth", 0, 100, 1, 1.0, 5.0),
        ],
    ),
];

pub(crate) fn fx_param_specs(slot_type: &str) -> &'static [FxParam] {
    FX_PARAMS
        .iter()
        .find(|(name, _)| *name == slot_type)
        .map_or(&[], |(_, params)| params)
}

/// The param an FX slot field names when the field sits under `fx_type`: `feedback` in
/// `delay.feedback` for a Delay.
pub(crate) fn fx_field_param<'a>(fx_type: &str, field: &'a str) -> Option<&'a str> {
    field.strip_prefix(fx_type)?.strip_prefix('.')
}

/// Whether `fx_type` has a param `field`: a number row, a timing Mode or Phase Lock row, or the
/// Source rows of an FX that listens to one.
pub(crate) fn fx_type_has_field(fx_type: &str, field: &str) -> bool {
    fx_param_spec(fx_type, field).is_some()
        || timing_group(TimingSection::Fx, fx_type, field).is_some()
        || (matches!(field, "source" | "sourceTap") && fx_listens_to_source(fx_type))
}

/// The FX type and param a bus or master slot key names:
/// `mixer.buses.0.slot1.delay.feedback` or `mixer.master.slots.0.eq.midQ`.
pub(crate) fn fx_slot_param_key(key: &str) -> Option<(&str, &str)> {
    let rest = if let Some(rest) = key.strip_prefix("mixer.buses.") {
        let (_, rest) = rest.split_once('.')?;
        let (slot, rest) = rest.split_once('.')?;
        slot.strip_prefix("slot")?;
        rest
    } else {
        let rest = key.strip_prefix("mixer.master.slots.")?;
        rest.split_once('.')?.1
    };
    let (fx_type, field) = rest.split_once('.')?;
    fx_type_has_field(fx_type, field).then_some((fx_type, field))
}

pub(crate) fn fx_param_spec(slot_type: &str, key: &str) -> Option<&'static FxParam> {
    fx_param_specs(slot_type)
        .iter()
        .find(|param| param.key == key)
}

#[cfg(test)]
mod tests {
    use super::super::timing_rows::timing_groups;
    use super::*;

    #[test]
    fn every_fx_param_scale_matches_the_modulation_codec() {
        for (slot_type, params) in FX_PARAMS {
            assert!(crate::native_menu::is_valid_fx_bus_slot_type(slot_type));
            for param in params {
                assert_eq!(
                    super::super::fx_param_codec::storage_to_display(param.key, 1.0),
                    param.scale,
                    "{slot_type}.{}",
                    param.key
                );
            }
        }
    }

    #[test]
    fn every_fx_param_range_and_default_matches_the_engine() {
        let close = |menu: f64, engine: f32| (menu - f64::from(engine)).abs() <= 1.0e-6;
        for (slot_type, params) in FX_PARAMS {
            let group = |key: &str| timing_group(TimingSection::Fx, slot_type, key);
            for param in params {
                if group(param.key).is_some_and(|group| group.note.contains(&param.key)) {
                    continue;
                }
                let label = format!("{slot_type}.{}", param.key);
                let (min, max, default) =
                    realtime_engine::synth::fx_param_saved_range(slot_type, param.key)
                        .unwrap_or_else(|| panic!("{label} has no engine range"));
                let (saved_min, saved_max) = param.saved_range();
                assert!(close(saved_min, min), "{label} min {saved_min} vs {min}");
                assert!(close(saved_max, max), "{label} max {saved_max} vs {max}");
                assert!(
                    close(param.default, default),
                    "{label} default {} vs {default}",
                    param.default
                );
            }
            for id in realtime_engine::synth::FxParamId::ALL {
                let key = serde_json::to_value(id).unwrap();
                let key = key.as_str().unwrap();
                let fed_by_timing_rows = group(key).is_some()
                    || timing_groups(TimingSection::Fx, slot_type)
                        .any(|group| group.pulses.contains(&key));
                if realtime_engine::synth::fx_param_saved_range(slot_type, key).is_some()
                    && !fed_by_timing_rows
                {
                    assert!(
                        fx_param_spec(slot_type, key).is_some(),
                        "{slot_type}.{key} has no menu row"
                    );
                }
            }
        }
    }
}
