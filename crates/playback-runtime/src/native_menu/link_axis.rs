use super::{bool_item, group, number_item, wire_enum_item, NativeMenuItem};
use crate::native_runner::{
    LaneCurve, LaneKind, ModulationAxis, NativeLinkLayer, NativeValueLane, LANE_KIND_COUNT,
    MAX_INTENSITY_AMOUNT_PCT,
};

const GRID_OFFSET_LIMIT: i32 = 7;
/// Each kind of lane's name, as `LaneKind` lists them.
const LANE_LABELS: [&str; LANE_KIND_COUNT] = ["Velocity", "Filter Cutoff", "Filter Res", "Bend"];

/// The group of what follows `source` in a layer's Link, whose keys start with `prefix`: a lane of
/// each kind, with Grid Offs only on the grid's axes, after Intensity's own Amount and Offset.
pub(super) fn source_group(
    prefix: &str,
    source: ModulationAxis,
    sense: &NativeLinkLayer,
) -> NativeMenuItem {
    let prefix = format!("{prefix}.{}", source.wire_name());
    let mut children = Vec::new();
    if source == ModulationAxis::Intensity {
        children.push(number_item(
            "Amount",
            format!("{prefix}.amountPct"),
            i32::from(sense.intensity.amount_pct),
            0,
            i32::from(MAX_INTENSITY_AMOUNT_PCT),
            1,
        ));
        children.push(number_item(
            "Offset",
            format!("{prefix}.offset"),
            sense.intensity.offset,
            -127,
            127,
            1,
        ));
    }
    let lanes = LANE_LABELS.into_iter().zip(LaneKind::ALL);
    children.extend(lanes.map(|(label, kind)| {
        let prefix = format!("{prefix}.{}", kind.wire_name());
        lane_group(
            label,
            &prefix,
            sense.lane(source, kind),
            source.is_on_grid(),
        )
    }));
    group(source.label(), children)
}

fn lane_group(
    label: &str,
    prefix: &str,
    lane: &NativeValueLane,
    grid_offset: bool,
) -> NativeMenuItem {
    let mut children = vec![bool_item(
        "Enabled",
        format!("{prefix}.enabled"),
        lane.enabled,
    )];
    if lane.enabled {
        children.extend(vec![
            number_item(
                "From",
                format!("{prefix}.from"),
                i32::from(lane.from),
                0,
                127,
                1,
            ),
            number_item("To", format!("{prefix}.to"), i32::from(lane.to), 0, 127, 1),
        ]);
        if grid_offset {
            children.push(number_item(
                "Grid Offs",
                format!("{prefix}.gridOffset"),
                lane.grid_offset,
                -GRID_OFFSET_LIMIT,
                GRID_OFFSET_LIMIT,
                1,
            ));
        }
        children.push(wire_enum_item(
            "Curve",
            format!("{prefix}.curve"),
            LaneCurve::ALL,
            LaneCurve::wire_name,
            lane.curve,
        ));
    }
    group(label, children)
}
