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
    if super::super::drum_config::voice_numeric_field(field).is_some() {
        return Some((TargetValueKind::Numeric, TargetMode::Discrete));
    }
    instrument_field_tag(field).map(FieldTag::target)
}

pub(super) fn instrument_field_is_live(field: &str) -> bool {
    instrument_field_tag(field) == Some(Live)
}

/// A Synth, FM or Plucked shaping row's tag comes from its row; every other field's from
/// `INSTRUMENT_FIELDS`.
fn instrument_field_tag(field: &str) -> Option<FieldTag> {
    let shaping = ["synth.", "fm.", "pluck."]
        .iter()
        .find_map(|voice| field.strip_prefix(voice))
        .and_then(|field| super::super::voice_shaping_rows::shaping_row(field, true));
    shaping
        .map(|row| row.tag)
        .or_else(|| field_tag(INSTRUMENT_FIELDS, field))
}

pub(super) fn behavior_field_kind(field: &str) -> Option<TargetValueKind> {
    field_tag(BEHAVIOR_CONFIG_FIELDS, field).map(|tag| tag.target().0)
}

pub(super) fn link_field_kind(field: &str) -> Option<TargetValueKind> {
    field_tag(PULSES_FIELDS, field).map(|tag| tag.target().0)
}

pub(super) fn fx_field_target(field: &str) -> Option<(TargetValueKind, TargetMode)> {
    field_tag(FX_FIELDS, field).map(FieldTag::target)
}

pub(super) fn play_field_mode(field: &str) -> Option<TargetMode> {
    field_tag(PLAY_FIELDS, field).map(|tag| tag.target().1)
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

const PLAY_FIELDS: &[(&str, FieldTag)] = &[
    ("rateHz", Stepped),
    ("depthPct", Additive),
    ("releaseMs", Stepped),
    ("mixPct", Additive),
    ("cutoffPct", Additive),
    ("resonancePct", Additive),
    ("sweepInMs", Stepped),
    ("sweepOutMs", Stepped),
    ("semitones", Stepped),
    ("cents", Stepped),
    ("slideInMs", Stepped),
    ("slideOutMs", Stepped),
];

const BEHAVIOR_CONFIG_FIELDS: &[(&str, FieldTag)] = &[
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
    ("seed", Stepped),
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

const PULSES_FIELDS: &[(&str, FieldTag)] = &[
    ("scanMode", Enum),
    ("scanAxis", Enum),
    ("scanUnit", Enum),
    ("scanDirection", Enum),
    ("scanSections", Enum),
    ("scanLanes", Enum),
    ("notePreview", Bool),
    ("triggerProbabilityMode", Enum),
    ("triggerProbabilityLowPct", Stepped),
    ("triggerProbabilityHighPct", Stepped),
    ("triggerProbabilityNoteOffs", Bool),
    ("pitch.lowestNote", Stepped),
    ("pitch.highestNote", Stepped),
    ("pitch.startingNote", Stepped),
    ("pitch.scale", Enum),
    ("pitch.root", Enum),
    ("pitch.outOfRange", Enum),
    ("x.pitch.enabled", Bool),
    ("x.pitch.steps", Stepped),
    ("x.pitch.restartEachSection", Bool),
    ("y.pitch.enabled", Bool),
    ("y.pitch.steps", Stepped),
    ("y.pitch.restartEachSection", Bool),
    ("x.velocity.enabled", Bool),
    ("x.velocity.from", Stepped),
    ("x.velocity.to", Stepped),
    ("x.velocity.gridOffset", Stepped),
    ("x.velocity.curve", Enum),
    ("x.filterCutoff.enabled", Bool),
    ("x.filterCutoff.from", Stepped),
    ("x.filterCutoff.to", Stepped),
    ("x.filterCutoff.gridOffset", Stepped),
    ("x.filterCutoff.curve", Enum),
    ("x.filterResonance.enabled", Bool),
    ("x.filterResonance.from", Stepped),
    ("x.filterResonance.to", Stepped),
    ("x.filterResonance.gridOffset", Stepped),
    ("x.filterResonance.curve", Enum),
    ("y.velocity.enabled", Bool),
    ("y.velocity.from", Stepped),
    ("y.velocity.to", Stepped),
    ("y.velocity.gridOffset", Stepped),
    ("y.velocity.curve", Enum),
    ("y.filterCutoff.enabled", Bool),
    ("y.filterCutoff.from", Stepped),
    ("y.filterCutoff.to", Stepped),
    ("y.filterCutoff.gridOffset", Stepped),
    ("y.filterCutoff.curve", Enum),
    ("y.filterResonance.enabled", Bool),
    ("y.filterResonance.from", Stepped),
    ("y.filterResonance.to", Stepped),
    ("y.filterResonance.gridOffset", Stepped),
    ("y.filterResonance.curve", Enum),
    ("arp.mode", Enum),
    ("arp.speed", Enum),
    ("arp.timing", Enum),
    ("arp.gatePct", Stepped),
    ("arp.octaveSpread", Stepped),
];
