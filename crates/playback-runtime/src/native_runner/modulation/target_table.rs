use super::target::{TargetMode, TargetValueKind};

mod instrument_fields;
use self::instrument_fields::INSTRUMENT_FIELDS;
use self::FieldTag::{Additive, Bool, Enum, Live, Stepped};

/// How a target field takes values: a choice, a toggle, a number one source sets at a time, or a
/// number every source adds to; a `Live` one also follows a Link LFO between steps.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::native_runner) enum FieldTag {
    Enum,
    Bool,
    Stepped,
    Additive,
    Live,
}

impl FieldTag {
    fn target(self) -> (TargetValueKind, TargetMode) {
        match self {
            Enum => (TargetValueKind::Enum, TargetMode::Discrete),
            Bool => (TargetValueKind::Bool, TargetMode::Discrete),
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

/// A Synth, FM, Plucked, Sampler bank, Drum kit, kit voice, Vibrato, Glide or Unison number row's
/// tag comes from its row; every other field's from `INSTRUMENT_FIELDS`.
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
        Some(("glide" | "unison", _)) => {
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

pub(super) fn behavior_field_kind(field: &str) -> Option<TargetValueKind> {
    field_tag(BEHAVIOR_CONFIG_FIELDS, field).map(|tag| tag.target().0)
}

pub(super) fn fx_field_target(field: &str) -> Option<(TargetValueKind, TargetMode)> {
    field_tag(FX_FIELDS, field).map(FieldTag::target)
}

/// A Play FX row of any type: the percent rows are smooth, the rest step.
pub(super) fn play_field_mode(field: &str) -> Option<TargetMode> {
    use super::super::play_fx::config::{play_fx_param_specs, play_fx_types};
    play_fx_types()
        .flat_map(play_fx_param_specs)
        .any(|param| param.key == field)
        .then(|| {
            if field.ends_with("Pct") {
                TargetMode::Numeric
            } else {
                TargetMode::Discrete
            }
        })
}

const FX_FIELDS: &[(&str, FieldTag)] = &[
    ("source", Enum),
    ("sourceTap", Enum),
    ("threshold", Additive),
    ("amountPct", Additive),
    ("attackMs", Stepped),
    ("releaseMs", Stepped),
    ("mixPct", Additive),
    ("spreadPct", Additive),
    ("timeMode", Enum),
    ("timeNote", Enum),
    ("timeMs", Stepped),
    ("feedback", Additive),
    ("rateHz", Additive),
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
];

const BEHAVIOR_CONFIG_FIELDS: &[(&str, FieldTag)] = &[
    ("density", Stepped),
    ("birthChancePct", Stepped),
    ("fadeChancePct", Stepped),
    ("starLife", Stepped),
    ("clusterBiasPct", Stepped),
    ("pagesX", Stepped),
    ("pagesY", Stepped),
    ("pageX", Stepped),
    ("pageY", Stepped),
    ("advanceSteps", Stepped),
    ("randomCellsPerTick", Stepped),
    ("randomTickInterval", Stepped),
    ("gliderSpawnInterval", Stepped),
    ("spawnStep", Stepped),
    ("fireThreshold", Stepped),
    ("seedInterval", Stepped),
    ("randomSeedCells", Stepped),
    ("states", Stepped),
    ("threshold", Stepped),
    ("range", Stepped),
    ("treeDensityPct", Stepped),
    ("growChancePct", Stepped),
    ("spreadChancePct", Stepped),
    ("reseedThresholdPct", Stepped),
    ("lightningChancePerThousand", Stepped),
    ("grassGrowChancePct", Stepped),
    ("herbivoreReproducePct", Stepped),
    ("predatorReproducePct", Stepped),
    ("starveTicks", Stepped),
    ("maxAnts", Stepped),
    ("autoSpawnInterval", Stepped),
    ("spawnRatePct", Stepped),
    ("slideChancePct", Stepped),
    ("settleAge", Stepped),
    ("gravityDir", Enum),
    ("spawnInterval", Stepped),
    ("spawnCount", Stepped),
    ("minRadius", Stepped),
    ("maxRadius", Stepped),
    ("drift", Stepped),
    ("current", Stepped),
    ("buoyancy", Stepped),
    ("maxBubbles", Stepped),
    ("maxBalls", Stepped),
    ("flockSize", Stepped),
    ("separationPct", Stepped),
    ("alignmentPct", Stepped),
    ("cohesionPct", Stepped),
    ("blobCount", Stepped),
    ("viscosityPct", Stepped),
    ("heatPct", Stepped),
    ("mergePct", Stepped),
    ("temperaturePct", Stepped),
    ("fieldStrengthPct", Stepped),
    ("noisePct", Stepped),
    ("particleCount", Stepped),
    ("attractionPct", Stepped),
    ("orbitPct", Stepped),
    ("repelMode", Enum),
    ("windStrengthPct", Stepped),
    ("depositionPct", Stepped),
    ("erosionPct", Stepped),
    ("zoomRatePct", Stepped),
    ("driftPct", Stepped),
    ("iterationLimit", Stepped),
    ("fractalMode", Enum),
    ("carvePct", Stepped),
    ("collapseAge", Stepped),
    ("walkerCount", Stepped),
    ("pulseShape", Enum),
    ("lifespan", Stepped),
    ("autoPulseInterval", Stepped),
    ("diffusionPct", Stepped),
    ("fadePct", Stepped),
    ("dropStrength", Stepped),
    ("autoDropInterval", Stepped),
    ("splashRadius", Stepped),
    ("branchChancePct", Stepped),
    ("jitterChancePct", Stepped),
    ("decayTicks", Stepped),
    ("leaderLimit", Stepped),
    ("targetEdge", Enum),
    ("rainPct", Stepped),
    ("flowPct", Stepped),
    ("evaporationPct", Stepped),
    ("feedPct", Stepped),
    ("killPct", Stepped),
    ("reactionPct", Stepped),
    ("dampingPct", Stepped),
    ("tensionPct", Stepped),
    ("impulseStrength", Stepped),
    ("autoImpulseInterval", Stepped),
    ("stressPct", Stepped),
    ("branchPct", Stepped),
    ("propagationPct", Stepped),
    ("shatterThreshold", Stepped),
    ("growthPct", Stepped),
    ("competitionPct", Stepped),
    ("breakawayAge", Stepped),
    ("growthChancePct", Stepped),
    ("seedStep", Stepped),
    ("cellLife", Stepped),
    ("lightBiasPct", Stepped),
    ("pruneAge", Stepped),
    ("symmetry", Enum),
    ("agentCount", Stepped),
    ("senseDistance", Stepped),
    ("turnBiasPct", Stepped),
    ("depositAmount", Stepped),
    ("densityPct", Stepped),
    ("variationPct", Stepped),
    ("cycleLength", Stepped),
    ("pattern", Stepped),
    ("lengthSteps", Stepped),
    ("quantize", Enum),
    ("couplingPct", Stepped),
    ("frequencySpread", Stepped),
    ("jitterPct", Stepped),
    ("cpuSkillPct", Stepped),
    ("paddleSize", Stepped),
    ("colorScheme", Enum),
    ("startRows", Stepped),
    ("rowSpawn", Enum),
];
