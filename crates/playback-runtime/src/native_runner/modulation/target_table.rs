use super::target::{TargetMode, TargetValueKind};

mod instrument_fields;
use self::instrument_fields::INSTRUMENT_FIELDS;
use self::FieldTag::{Additive, Bool, Enum, Live, Named, Stepped};

/// How a target field takes values: a choice, a toggle, a number that names one of several things,
/// such as a note length, a number one source sets at a time, or a number every source adds to; a
/// `Live` one also follows a Link LFO between steps.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::native_runner) enum FieldTag {
    Enum,
    Bool,
    Named,
    Stepped,
    Additive,
    Live,
}

impl FieldTag {
    fn target(self) -> (TargetValueKind, TargetMode) {
        match self {
            Enum => (TargetValueKind::Enum, TargetMode::Discrete),
            Bool => (TargetValueKind::Bool, TargetMode::Discrete),
            Named => (TargetValueKind::Named, TargetMode::Discrete),
            Stepped => (TargetValueKind::Numeric, TargetMode::Discrete),
            Additive | Live => (TargetValueKind::Numeric, TargetMode::Numeric),
        }
    }
}

fn field_tag(table: &[(&str, FieldTag)], field: &str) -> Option<FieldTag> {
    table
        .iter()
        .find(|(name, _)| *name == field)
        .map(|(_, tag)| *tag)
}

pub(in crate::native_runner) fn instrument_field_target(
    field: &str,
) -> Option<(TargetValueKind, TargetMode)> {
    instrument_field_tag(field).map(FieldTag::target)
}

pub(super) fn instrument_field_is_live(field: &str) -> bool {
    instrument_field_tag(field) == Some(Live)
}

/// A Synth, FM, Plucked, Sampler bank, Drum kit, kit voice, Vibrato, Glide, Unison or Max Voices
/// number row's tag comes from its row; every other field's from `INSTRUMENT_FIELDS`.
fn instrument_field_tag(field: &str) -> Option<FieldTag> {
    use super::super::voice_param_rows::{fm_row, pluck_row, sampler_row, synth_row};
    if let Some(name) = sample_slot_field(field) {
        return match name {
            "startPct" => Some(Stepped),
            "loop" => Some(Enum),
            _ => None,
        };
    }
    let row = match field.split_once('.') {
        Some(("synth", field)) => synth_row(field),
        Some(("fm", field)) => fm_row(field),
        Some(("pluck", field)) => pluck_row(field),
        Some(("sample", _)) => sampler_row(field).map(|row| row.row),
        Some(("drum", _)) => super::super::drum_config::voice_numeric_field(field)
            .map(|(_, row)| row)
            .or_else(|| super::super::drum_config::common_row(field)),
        Some(("vibrato", _)) => super::super::vibrato::vibrato_row(field).map(|(_, row)| row),
        Some(("glide" | "unison", _)) | None => {
            super::super::glide_unison::glide_unison_row(field).map(|(_, row)| row)
        }
        _ => None,
    };
    match row {
        // A found row answers alone, even with no tag: it is not a modulation target.
        Some(row) => row.tag,
        None => field_tag(INSTRUMENT_FIELDS, field),
    }
}

/// A Sampler slot field's name: `loop` in `sample.slots.3.loop`.
pub(in crate::native_runner) fn sample_slot_field(field: &str) -> Option<&str> {
    let (slot, name) = field.strip_prefix("sample.slots.")?.split_once('.')?;
    let slot = slot.parse::<usize>().ok()?;
    (slot < platform_core::SAMPLE_SLOT_COUNT).then_some(name)
}

pub(super) fn fx_field_target(field: &str) -> Option<(TargetValueKind, TargetMode)> {
    field_tag(FX_FIELDS, field).map(FieldTag::target)
}

/// A Play FX row: the percent rows are smooth, the rest step.
pub(super) fn play_field_mode(field: &str) -> TargetMode {
    if field.ends_with("Pct") {
        TargetMode::Numeric
    } else {
        TargetMode::Discrete
    }
}

const FX_FIELDS: &[(&str, FieldTag)] = &[
    ("source", Enum),
    ("sourceTap", Enum),
    ("threshold", Additive),
    ("amountPct", Additive),
    ("attackMs", Stepped),
    ("releaseMs", Stepped),
    ("releaseMode", Enum),
    ("releaseNote", Named),
    ("mixPct", Additive),
    ("spreadPct", Additive),
    ("timeMode", Enum),
    ("timeNote", Named),
    ("timeMs", Stepped),
    ("feedback", Additive),
    ("rateHz", Additive),
    ("rateMode", Enum),
    ("rateNote", Named),
    ("phaseLock", Bool),
    ("phaseDeg", Stepped),
    ("depthPct", Additive),
    ("drive", Additive),
    ("clip", Additive),
    ("bits", Stepped),
    ("rateDiv", Stepped),
    ("depthMs", Stepped),
    ("baseMs", Stepped),
    ("centerHz", Additive),
    ("q", Additive),
    ("decay", Stepped),
    ("damp", Additive),
    ("chancePct", Additive),
    ("sliceMs", Stepped),
    ("sliceMode", Enum),
    ("sliceNote", Named),
    ("thresholdDb", Additive),
    ("ratio", Additive),
    ("makeupDb", Additive),
    ("lowGainDb", Additive),
    ("midGainDb", Additive),
    ("midFreqHz", Additive),
    ("midQ", Additive),
    ("highGainDb", Additive),
    ("saturationPct", Additive),
    ("cracklePct", Additive),
    ("warpDepthPct", Additive),
    ("shiftSemis", Additive),
    ("noisePct", Additive),
];
