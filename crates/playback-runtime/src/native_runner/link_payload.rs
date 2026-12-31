use super::lane_sources::LaneKind;
use super::*;

pub(super) fn link_layer_payload(
    layer: &NativeLinkLayer,
    probability_map: &TileProbabilityMap,
) -> Value {
    json!({
        "scanMode": layer.scan_mode,
        "scanAxis": layer.scan_axis,
        "scanUnit": layer.scan_unit.clone(),
        "scanDirection": layer.scan_direction,
        "scanSections": layer.scan_sections,
        "scanMapping": layer.scan_mapping,
        "scanLanes": layer.scan_lanes,
        "notePreview": layer.note_preview,
        "triggerProbabilityMode": layer.trigger_probability_mode,
        "triggerProbabilityLowPct": layer.trigger_probability_low_pct,
        "triggerProbabilityHighPct": layer.trigger_probability_high_pct,
        "alwaysNoteOff": layer.always_note_off,
        "seeded": layer.seeded,
        "triggerProbabilityMap": &probability_map[..],
        "delayStamps": layer.delay_stamps.map(|stamp| json!({
            "delay": stamp.delay.wire_name(),
            "retriggerCount": stamp.retrigger_count,
        })),
        "delayStampTiles": &layer.delay_stamp_tiles[..],
        "mapping": {
            "activate": mapping_payload(layer.activate),
            "stable": mapping_payload(layer.stable),
            "deactivate": mapping_payload(layer.deactivate)
        },
        "pitch": layer.note_stamps.with_payload(json!({
            "lowestNote": layer.lowest_note,
            "highestNote": layer.highest_note,
            "startingNote": layer.starting_note,
            "scale": layer.scale.clone(),
            "root": layer.root.clone(),
            "outOfRange": layer.out_of_range,
            "xSteps": layer.x_steps,
            "ySteps": layer.y_steps
        })),
        "x": source_payload(layer, ModulationAxis::X),
        "y": source_payload(layer, ModulationAxis::Y),
        "intensity": source_payload(layer, ModulationAxis::Intensity),
        "pitchWheel": source_payload(layer, ModulationAxis::PitchWheel),
        "modWheel": source_payload(layer, ModulationAxis::ModWheel),
        "pressure": source_payload(layer, ModulationAxis::Pressure),
        "arp": {
            "mode": layer.arp.mode,
            "speed": layer.arp.speed,
            "timing": layer.arp.timing,
            "gatePct": layer.arp.gate_pct,
            "octaveSpread": layer.arp.octave_spread,
            "customSteps": layer.arp.pattern.steps_payload(),
            "degrees": layer.arp.pattern.degrees,
            "direction": layer.arp.pattern.direction,
            "length": layer.arp.pattern.length
        }
    })
}

fn mapping_payload(event: NativeLinkEvent) -> Value {
    json!({
        "slot": slot_payload(event.slot),
        "action": event.action,
    })
}

/// What follows `source`: its lanes, and Intensity's Amount and Offset.
pub(super) fn source_payload(layer: &NativeLinkLayer, source: ModulationAxis) -> Value {
    let lanes = LaneKind::ALL.map(|kind| {
        let mut lane = value_lane_payload(layer.lane(source, kind));
        if !source.is_on_grid() {
            lane.as_object_mut().expect("a lane").remove("gridOffset");
        }
        (kind.wire_name().into(), lane)
    });
    let mut payload = serde_json::Map::from_iter(lanes);
    if source == ModulationAxis::Intensity {
        payload.insert("amountPct".into(), json!(layer.intensity.amount_pct));
        payload.insert("offset".into(), json!(layer.intensity.offset));
    }
    Value::Object(payload)
}

pub(super) fn value_lane_payload(lane: &NativeValueLane) -> Value {
    json!({
        "enabled": lane.enabled,
        "from": lane.from,
        "to": lane.to,
        "gridOffset": lane.grid_offset,
        "curve": lane.curve
    })
}
