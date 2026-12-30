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
            "xSteps": layer.x.pitch_steps,
            "ySteps": layer.y.pitch_steps
        })),
        "x": axis_payload(&layer.x),
        "y": axis_payload(&layer.y),
        "intensity": intensity_payload(&layer.intensity),
        "pitchWheel": wheel_payload(&layer.pitch_wheel),
        "modWheel": wheel_payload(&layer.mod_wheel),
        "pressure": wheel_payload(&layer.pressure),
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

fn axis_payload(axis: &NativeLinkAxis) -> Value {
    json!({
        "velocity": value_lane_payload(&axis.velocity),
        "filterCutoff": value_lane_payload(&axis.filter_cutoff),
        "filterResonance": value_lane_payload(&axis.filter_resonance),
        "bend": value_lane_payload(&axis.bend)
    })
}

pub(super) fn intensity_payload(intensity: &NativeLinkIntensity) -> Value {
    json!({
        "amountPct": intensity.amount_pct,
        "offset": intensity.offset,
        "velocity": unshifted_lane_payload(&intensity.velocity),
        "filterCutoff": unshifted_lane_payload(&intensity.filter_cutoff),
        "filterResonance": unshifted_lane_payload(&intensity.filter_resonance),
        "bend": unshifted_lane_payload(&intensity.bend)
    })
}

pub(super) fn wheel_payload(lanes: &NativeWheelLanes) -> Value {
    let [velocity, filter_cutoff, filter_resonance, bend] =
        lanes.each_ref().map(unshifted_lane_payload);
    json!({
        "velocity": velocity,
        "filterCutoff": filter_cutoff,
        "filterResonance": filter_resonance,
        "bend": bend
    })
}

/// A lane that does not shift along the grid.
fn unshifted_lane_payload(lane: &NativeValueLane) -> Value {
    json!({
        "enabled": lane.enabled,
        "from": lane.from,
        "to": lane.to,
        "curve": lane.curve
    })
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
