use super::canonical::{
    array_field, behavior_field, bool_field, enum_field, enum_value, object_field, object_value,
    signed_field, string_field, unsigned_field,
};
use super::mapping_bindings::{validate_mapping, validate_slot_field};
use super::modulation::validate_layer_modulation;
use super::shared_voice_checks::{validate_tile_level, validate_velocity_levels};
use super::Value;
use crate::native_runner::behavior_settings::is_behavior_block;
use crate::native_runner::delay_stamps::{DELAY_STAMP_COUNT, MAX_RETRIGGER_COUNT};
use crate::native_runner::link_arp_pattern::PATTERN_STEPS;
use crate::native_runner::trigger_probability::TileProbability;
use crate::native_runner::{
    ArpDegrees, ArpDirection, NoteMode, StepVariant, GRID_HEIGHT, GRID_WIDTH,
    MAX_INTENSITY_AMOUNT_PCT,
};
use crate::native_runner::{
    ArpMode, ArpSpeed, ArpTiming, LaneCurve, ScanAxis, ScanDirection, ScanLanes, ScanMode,
    TriggerProbabilityMode,
};
use crate::timing_units::{LinkDelay, NOTE_UNIT_OPTIONS};
use platform_core::{note_set_ids, KeysQuantize, RangeMode, LAYER_COUNT, NOTE_SET_ROOTS};
use serde_json::Map;

pub(super) fn validate_layers(runtime: &Map<String, Value>) -> Result<(), String> {
    let Some(layers) = array_field(runtime, "layers", "runtimeConfig", LAYER_COUNT)? else {
        return Ok(());
    };
    for (index, value) in layers.iter().enumerate() {
        let path = format!("runtimeConfig.layers[{index}]");
        let layer = object_value(value, &path)?;
        string_field(layer, "name", &path)?;
        bool_field(layer, "autoName", &path)?;
        if let Some(build) = object_field(layer, "build", &path)? {
            behavior_field(build, "behaviorId", &format!("{path}.build"))?;
            enum_field(
                build,
                "stepRate",
                &format!("{path}.build"),
                NOTE_UNIT_OPTIONS,
            )?;
            bool_field(build, "seeded", &format!("{path}.build"))?;
            if let Some(value) = build.get("savedState") {
                if !value.is_null() && !value.is_object() {
                    return Err(format!("{path}.build.savedState must be an object or null"));
                }
            }
            for (key, value) in build {
                if is_behavior_block(key) && !value.is_object() {
                    return Err(format!("{path}.build.{key} must be an object"));
                }
            }
            validate_keys_quantize(build, &format!("{path}.build"))?;
        }
        if let Some(link) = object_field(layer, "link", &path)? {
            validate_link(link, &format!("{path}.link"))?;
        }
        validate_layer_modulation(layer, &path)?;
    }
    Ok(())
}

fn validate_keys_quantize(build: &Map<String, Value>, path: &str) -> Result<(), String> {
    let options = KeysQuantize::ALL.map(KeysQuantize::wire_name);
    let mut keys_documents = vec![(build.get("keys"), format!("{path}.keys"))];
    if build.get("behaviorId").and_then(Value::as_str) == Some("keys") {
        keys_documents.push((build.get("savedState"), format!("{path}.savedState")));
    }
    for (document, document_path) in keys_documents {
        if let Some(document) = document.and_then(Value::as_object) {
            enum_field(document, "quantize", &document_path, &options)?;
        }
    }
    Ok(())
}

fn validate_link(link: &Map<String, Value>, path: &str) -> Result<(), String> {
    enum_field(
        link,
        "scanMode",
        path,
        &ScanMode::ALL.map(ScanMode::wire_name),
    )?;
    enum_field(
        link,
        "scanAxis",
        path,
        &ScanAxis::ALL.map(ScanAxis::wire_name),
    )?;
    enum_field(link, "scanUnit", path, NOTE_UNIT_OPTIONS)?;
    enum_field(
        link,
        "scanDirection",
        path,
        &ScanDirection::ALL.map(ScanDirection::wire_name),
    )?;
    unsigned_field(link, "scanSections", path, 1, 8)?;
    enum_field(
        link,
        "scanLanes",
        path,
        &ScanLanes::ALL.map(ScanLanes::wire_name),
    )?;
    if let Some(value) = link.get("scanSections") {
        if !matches!(value.as_u64(), Some(1 | 2 | 4 | 8)) {
            return Err(format!("{path}.scanSections is unsupported"));
        }
    }
    validate_slot_field(link, "liveInst", path)?;
    enum_field(
        link,
        "triggerProbabilityMode",
        path,
        &TriggerProbabilityMode::ALL.map(TriggerProbabilityMode::wire_name),
    )?;
    for key in ["triggerProbabilityLowPct", "triggerProbabilityHighPct"] {
        unsigned_field(link, key, path, 0, 100)?;
    }
    if let Some(map) = array_field(link, "triggerProbabilityMap", path, 64)? {
        for (index, value) in map.iter().enumerate() {
            enum_value(
                value,
                &format!("{path}.triggerProbabilityMap[{index}]"),
                &TileProbability::ALL.map(TileProbability::wire_name),
            )?;
        }
    }
    validate_delay_stamps(link, path)?;
    if let Some(arp) = object_field(link, "arp", path)? {
        validate_arp(arp, &format!("{path}.arp"))?;
    }
    if let Some(mapping) = object_field(link, "mapping", path)? {
        validate_mapping(mapping, &format!("{path}.mapping"))?;
    }
    if let Some(pitch) = object_field(link, "pitch", path)? {
        for key in ["lowestNote", "highestNote", "startingNote"] {
            unsigned_field(pitch, key, &format!("{path}.pitch"), 0, 127)?;
        }
        let note_set_ids = note_set_ids().collect::<Vec<_>>();
        enum_field(pitch, "scale", &format!("{path}.pitch"), &note_set_ids)?;
        enum_field(pitch, "root", &format!("{path}.pitch"), NOTE_SET_ROOTS)?;
        enum_field(
            pitch,
            "outOfRange",
            &format!("{path}.pitch"),
            &RangeMode::ALL.map(RangeMode::wire_name),
        )?;
        validate_note_stamps(pitch, &format!("{path}.pitch"))?;
        for key in ["xSteps", "ySteps"] {
            signed_field(pitch, key, &format!("{path}.pitch"), -16, 16)?;
        }
        for key in ["xRestartEachSection", "yRestartEachSection"] {
            bool_field(pitch, key, &format!("{path}.pitch"))?;
        }
    }
    for axis in ["x", "y"] {
        if let Some(axis_value) = object_field(link, axis, path)? {
            validate_axis(axis_value, &format!("{path}.{axis}"))?;
        }
    }
    if let Some(intensity) = object_field(link, "intensity", path)? {
        validate_intensity(intensity, &format!("{path}.intensity"))?;
    }
    Ok(())
}

fn validate_delay_stamps(link: &Map<String, Value>, path: &str) -> Result<(), String> {
    if let Some(stamps) = array_field(link, "delayStamps", path, DELAY_STAMP_COUNT)? {
        for (index, stamp) in stamps.iter().enumerate() {
            let stamp_path = format!("{path}.delayStamps[{index}]");
            let stamp = object_value(stamp, &stamp_path)?;
            let delays = LinkDelay::ALL.map(LinkDelay::wire_name);
            enum_field(stamp, "delay", &stamp_path, &delays)?;
            let max_retrigger = u64::from(MAX_RETRIGGER_COUNT);
            unsigned_field(stamp, "retriggerCount", &stamp_path, 0, max_retrigger)?;
        }
    }
    if let Some(tiles) = array_field(link, "delayStampTiles", path, GRID_WIDTH * GRID_HEIGHT)? {
        for (index, tile) in tiles.iter().enumerate() {
            if tile
                .as_u64()
                .is_none_or(|stamp| stamp > DELAY_STAMP_COUNT as u64)
            {
                return Err(format!(
                    "{path}.delayStampTiles[{index}] is outside the supported range"
                ));
            }
        }
    }
    Ok(())
}

fn validate_arp(arp: &Map<String, Value>, path: &str) -> Result<(), String> {
    enum_field(arp, "mode", path, &ArpMode::ALL.map(ArpMode::wire_name))?;
    enum_field(arp, "speed", path, &ArpSpeed::ALL.map(ArpSpeed::wire_name))?;
    enum_field(
        arp,
        "timing",
        path,
        &ArpTiming::ALL.map(ArpTiming::wire_name),
    )?;
    signed_field(arp, "gatePct", path, 1, 100)?;
    signed_field(arp, "octaveSpread", path, 0, 3)?;
    let steps = PATTERN_STEPS as u64;
    enum_field(
        arp,
        "degrees",
        path,
        &ArpDegrees::ALL.map(ArpDegrees::wire_name),
    )?;
    enum_field(
        arp,
        "direction",
        path,
        &ArpDirection::ALL.map(ArpDirection::wire_name),
    )?;
    unsigned_field(arp, "length", path, 1, steps)?;
    if let Some(saved) = array_field(arp, "customSteps", path, PATTERN_STEPS)? {
        for (index, step) in saved.iter().enumerate() {
            if step.is_null() {
                continue;
            }
            let path = format!("{path}.customSteps[{index}]");
            let step = object_value(step, &path)?;
            unsigned_field(step, "degree", &path, 1, steps)?;
            enum_field(
                step,
                "variant",
                &path,
                &StepVariant::ALL.map(StepVariant::wire_name),
            )?;
        }
    }
    Ok(())
}

fn validate_note_stamps(pitch: &Map<String, Value>, path: &str) -> Result<(), String> {
    enum_field(pitch, "mode", path, &NoteMode::ALL.map(NoteMode::wire_name))?;
    let validate_stamp = |stamp: &Value, path: &str| {
        let stamp = object_value(stamp, path)?;
        unsigned_field(stamp, "note", path, 0, 127)?;
        validate_tile_level(stamp, path)
    };
    if let Some(stamp) = pitch.get("tileStamp") {
        validate_stamp(stamp, &format!("{path}.tileStamp"))?;
    }
    validate_velocity_levels(pitch, path)?;
    if let Some(tiles) = array_field(pitch, "noteStamps", path, GRID_WIDTH * GRID_HEIGHT)? {
        for (index, tile) in tiles.iter().enumerate() {
            if !tile.is_null() {
                validate_stamp(tile, &format!("{path}.noteStamps[{index}]"))?;
            }
        }
    }
    Ok(())
}

fn validate_axis(axis: &Map<String, Value>, path: &str) -> Result<(), String> {
    validate_lanes(axis, path, |lane, lane_path| {
        signed_field(lane, "gridOffset", lane_path, -7, 7)
    })
}

fn validate_intensity(intensity: &Map<String, Value>, path: &str) -> Result<(), String> {
    let max_amount = u64::from(MAX_INTENSITY_AMOUNT_PCT);
    unsigned_field(intensity, "amountPct", path, 0, max_amount)?;
    signed_field(intensity, "offset", path, -127, 127)?;
    validate_lanes(intensity, path, |lane, path| {
        if lane.contains_key("gridOffset") {
            return Err(format!("{path}.gridOffset is unsupported"));
        }
        Ok(())
    })
}

/// The Velocity, Filter Cutoff, Filter Res and Bend lanes under `path`, each with what `more`
/// checks besides the fields every lane has.
fn validate_lanes(
    lanes: &Map<String, Value>,
    path: &str,
    more: impl Fn(&Map<String, Value>, &str) -> Result<(), String>,
) -> Result<(), String> {
    for key in ["velocity", "filterCutoff", "filterResonance", "bend"] {
        if let Some(lane) = object_field(lanes, key, path)? {
            let lane_path = format!("{path}.{key}");
            bool_field(lane, "enabled", &lane_path)?;
            unsigned_field(lane, "from", &lane_path, 0, 127)?;
            unsigned_field(lane, "to", &lane_path, 0, 127)?;
            more(lane, &lane_path)?;
            enum_field(
                lane,
                "curve",
                &lane_path,
                &LaneCurve::ALL.map(LaneCurve::wire_name),
            )?;
        }
    }
    Ok(())
}
