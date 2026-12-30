use super::delay_stamps::{DelayStamp, DELAY_STAMP_COUNT, MAX_RETRIGGER_COUNT};
use super::lane_sources::{LANE_KIND_COUNT, LANE_SOURCE_COUNT};
use super::link_arp_pattern::PATTERN_STEPS;
use super::modulation::target::TargetValueKind;
use super::modulation::value::{
    apply_bool_value, apply_i32_value, apply_string_value, apply_u8_enum_value, apply_u8_value,
};
use super::note_stamps::NoteMode;
use super::{
    ArpDegrees, ArpDirection, ArpMode, ArpSpeed, ArpTiming, LaneCurve, LinkDto, NativeLinkArp,
    NativeLinkEvent, NativeLinkLayer, NativeValueLane, RangeMode, ScanAxis, ScanDirection,
    ScanLanes, ScanMapping, ScanMode, TriggerAction, TriggerProbabilityMode, Value,
    INSTRUMENT_COUNT, MAX_INTENSITY_AMOUNT_PCT,
};
use crate::timing_units::{LinkDelay, NOTE_UNIT_OPTIONS};
use LinkFieldKind::{Choice, Number, Slot, Switch};

/// How a Link field's value is written: a named choice, an on/off switch, a number, or an
/// instrument slot (an index or `none`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LinkFieldKind {
    Choice,
    Switch,
    Number,
    Slot,
}

/// One Link field: its name within its group, its kind, whether a binding may set it, and its
/// setter, which reports a change and leaves the field alone for a value it does not take.
struct LinkField<T: 'static> {
    name: &'static str,
    kind: LinkFieldKind,
    bindable: bool,
    set: fn(&mut T, Value) -> bool,
}

const fn bindable<T>(
    name: &'static str,
    kind: LinkFieldKind,
    set: fn(&mut T, Value) -> bool,
) -> LinkField<T> {
    LinkField {
        name,
        kind,
        bindable: true,
        set,
    }
}

const fn saved_only<T>(
    name: &'static str,
    kind: LinkFieldKind,
    set: fn(&mut T, Value) -> bool,
) -> LinkField<T> {
    LinkField {
        name,
        kind,
        bindable: false,
        set,
    }
}

const LAYER_FIELDS: &[LinkField<NativeLinkLayer>] = &[
    bindable("scanMode", Choice, |l, v| {
        set_wire(&mut l.scan_mode, v, ScanMode::from_wire_name)
    }),
    bindable("scanAxis", Choice, |l, v| {
        set_wire(&mut l.scan_axis, v, ScanAxis::from_wire_name)
    }),
    bindable("scanUnit", Choice, |l, v| {
        apply_string_value(&mut l.scan_unit, v, NOTE_UNIT_OPTIONS)
    }),
    bindable("scanDirection", Choice, |l, v| {
        set_wire(&mut l.scan_direction, v, ScanDirection::from_wire_name)
    }),
    bindable("scanSections", Choice, |l, v| {
        apply_u8_enum_value(&mut l.scan_sections, v, 8)
    }),
    bindable("scanMapping", Choice, |l, v| {
        set_wire(&mut l.scan_mapping, v, ScanMapping::from_wire_name)
    }),
    bindable("scanLanes", Choice, |l, v| {
        set_wire(&mut l.scan_lanes, v, ScanLanes::from_wire_name)
    }),
    bindable("notePreview", Switch, |l, v| {
        apply_bool_value(&mut l.note_preview, v)
    }),
    bindable("triggerProbabilityMode", Choice, |l, v| {
        set_wire(
            &mut l.trigger_probability_mode,
            v,
            TriggerProbabilityMode::from_wire_name,
        )
    }),
    bindable("triggerProbabilityLowPct", Number, |l, v| {
        apply_u8_value(&mut l.trigger_probability_low_pct, v, 100)
    }),
    bindable("triggerProbabilityHighPct", Number, |l, v| {
        apply_u8_value(&mut l.trigger_probability_high_pct, v, 100)
    }),
    bindable("alwaysNoteOff", Switch, |l, v| {
        apply_bool_value(&mut l.always_note_off, v)
    }),
    saved_only("seeded", Switch, |l, v| apply_bool_value(&mut l.seeded, v)),
    bindable("pitch.lowestNote", Number, |l, v| {
        apply_u8_value(&mut l.lowest_note, v, 127)
    }),
    bindable("pitch.highestNote", Number, |l, v| {
        apply_u8_value(&mut l.highest_note, v, 127)
    }),
    bindable("pitch.startingNote", Number, |l, v| {
        apply_u8_value(&mut l.starting_note, v, 127)
    }),
    bindable("pitch.scale", Choice, |l, v| set_note_set(&mut l.scale, v)),
    bindable("pitch.root", Choice, |l, v| {
        apply_string_value(&mut l.root, v, platform_core::NOTE_SET_ROOTS)
    }),
    bindable("pitch.outOfRange", Choice, |l, v| {
        set_wire(&mut l.out_of_range, v, RangeMode::from_wire_name)
    }),
    bindable("pitch.xSteps", Number, |l, v| {
        apply_i32_value(&mut l.x.pitch_steps, v, -16, 16)
    }),
    bindable("pitch.ySteps", Number, |l, v| {
        apply_i32_value(&mut l.y.pitch_steps, v, -16, 16)
    }),
    saved_only("pitch.mode", Choice, |l, v| {
        set_wire(&mut l.note_stamps.mode, v, NoteMode::from_wire_name)
    }),
    bindable("intensity.amountPct", Number, |l, v| {
        let max = i32::from(MAX_INTENSITY_AMOUNT_PCT);
        set_ranged(&mut l.intensity.amount_pct, v, 0, max)
    }),
    bindable("intensity.offset", Number, |l, v| {
        apply_i32_value(&mut l.intensity.offset, v, -127, 127)
    }),
    bindable("arp.mode", Choice, |l, v| {
        set_wire(&mut l.arp.mode, v, ArpMode::from_wire_name)
    }),
    bindable("arp.speed", Choice, |l, v| {
        set_wire(&mut l.arp.speed, v, ArpSpeed::from_wire_name)
    }),
    bindable("arp.timing", Choice, |l, v| {
        set_wire(&mut l.arp.timing, v, ArpTiming::from_wire_name)
    }),
    bindable("arp.gatePct", Number, |l, v| {
        set_ranged(&mut l.arp.gate_pct, v, 1, 100)
    }),
    bindable("arp.octaveSpread", Number, |l, v| {
        set_ranged(&mut l.arp.octave_spread, v, 0, 3)
    }),
    bindable("arp.degrees", Choice, |l, v| {
        set_wire(&mut l.arp.pattern.degrees, v, ArpDegrees::from_wire_name)
    }),
    bindable("arp.direction", Choice, |l, v| {
        set_wire(
            &mut l.arp.pattern.direction,
            v,
            ArpDirection::from_wire_name,
        )
    }),
    bindable("arp.length", Number, |l, v| {
        set_ranged(&mut l.arp.pattern.length, v, 1, PATTERN_STEPS as i32)
    }),
];

const EVENT_FIELDS: &[LinkField<NativeLinkEvent>] = &[
    saved_only("slot", Slot, |e, v| set_slot(&mut e.slot, v)),
    saved_only("action", Choice, |e, v| {
        set_wire(&mut e.action, v, TriggerAction::from_wire_name)
    }),
];

const DELAY_STAMP_FIELDS: &[LinkField<DelayStamp>] = &[
    bindable("delay", Choice, |s, v| {
        set_wire(&mut s.delay, v, LinkDelay::from_wire_name)
    }),
    bindable("retriggerCount", Number, |s, v| {
        apply_u8_value(&mut s.retrigger_count, v, MAX_RETRIGGER_COUNT)
    }),
];

/// A value lane's fields; one that follows no axis of the grid has all but the last, Grid Offs.
const LANE_FIELDS: &[LinkField<NativeValueLane>] = &[
    bindable("enabled", Switch, |l, v| {
        apply_bool_value(&mut l.enabled, v)
    }),
    bindable("from", Number, |l, v| apply_u8_value(&mut l.from, v, 127)),
    bindable("to", Number, |l, v| apply_u8_value(&mut l.to, v, 127)),
    bindable("curve", Choice, |l, v| {
        set_wire(&mut l.curve, v, LaneCurve::from_wire_name)
    }),
    bindable("gridOffset", Number, |l, v| {
        apply_i32_value(&mut l.grid_offset, v, -7, 7)
    }),
];
const UNSHIFTED_LANE_FIELDS: &[LinkField<NativeValueLane>] =
    LANE_FIELDS.split_at(LANE_FIELDS.len() - 1).0;

const EVENT_GROUPS: [&str; 3] = [
    "mapping.activate.",
    "mapping.stable.",
    "mapping.deactivate.",
];
const DELAY_STAMP_GROUPS: [&str; DELAY_STAMP_COUNT] = [
    "delayStamps.0.",
    "delayStamps.1.",
    "delayStamps.2.",
    "delayStamps.3.",
];
/// The fields and groups of each source's lanes, as `lanes_mut` lists them.
const LANE_GROUPS: [(&[LinkField<NativeValueLane>], [&str; LANE_KIND_COUNT]); LANE_SOURCE_COUNT] = [
    (
        LANE_FIELDS,
        [
            "x.velocity.",
            "x.filterCutoff.",
            "x.filterResonance.",
            "x.bend.",
        ],
    ),
    (
        LANE_FIELDS,
        [
            "y.velocity.",
            "y.filterCutoff.",
            "y.filterResonance.",
            "y.bend.",
        ],
    ),
    (
        UNSHIFTED_LANE_FIELDS,
        [
            "intensity.velocity.",
            "intensity.filterCutoff.",
            "intensity.filterResonance.",
            "intensity.bend.",
        ],
    ),
    (
        UNSHIFTED_LANE_FIELDS,
        [
            "pitchWheel.velocity.",
            "pitchWheel.filterCutoff.",
            "pitchWheel.filterResonance.",
            "pitchWheel.bend.",
        ],
    ),
    (
        UNSHIFTED_LANE_FIELDS,
        [
            "modWheel.velocity.",
            "modWheel.filterCutoff.",
            "modWheel.filterResonance.",
            "modWheel.bend.",
        ],
    ),
    (
        UNSHIFTED_LANE_FIELDS,
        [
            "pressure.velocity.",
            "pressure.filterCutoff.",
            "pressure.filterResonance.",
            "pressure.bend.",
        ],
    ),
];

/// Where a Link field lives under `link`: its group prefix (`""`, `"mapping.stable."`,
/// `"delayStamps.1."`, `"x.velocity."`) and its name in that group.
#[derive(Clone, Copy)]
pub(super) struct LinkFieldPath {
    group: &'static str,
    name: &'static str,
}

impl LinkFieldPath {
    pub(super) fn is(self, field: &str) -> bool {
        field.strip_prefix(self.group) == Some(self.name)
    }

    pub(super) fn field(self) -> String {
        format!("{}{}", self.group, self.name)
    }

    fn in_saved(self, link: &Value) -> Option<&Value> {
        self.group
            .split_terminator('.')
            .chain(self.name.split('.'))
            .try_fold(link, |value, key| match key.parse::<usize>() {
                Ok(index) => value.get(index),
                Err(_) => value.get(key),
            })
    }
}

/// Writes every Link field `value_for` gives a value to, and reports whether any changed.
pub(super) fn set_link_fields(
    layer: &mut NativeLinkLayer,
    mut value_for: impl FnMut(LinkFieldPath, LinkFieldKind, bool) -> Option<Value>,
) -> bool {
    let mut changed = set_fields(layer, "", LAYER_FIELDS, &mut value_for);
    let events = [
        &mut layer.activate,
        &mut layer.stable,
        &mut layer.deactivate,
    ];
    for (event, group) in events.into_iter().zip(EVENT_GROUPS) {
        changed |= set_fields(event, group, EVENT_FIELDS, &mut value_for);
    }
    for (stamp, group) in layer.delay_stamps.iter_mut().zip(DELAY_STAMP_GROUPS) {
        changed |= set_fields(stamp, group, DELAY_STAMP_FIELDS, &mut value_for);
    }
    for (lanes, (fields, groups)) in layer.lanes_mut().into_iter().zip(LANE_GROUPS) {
        for (lane, group) in lanes.into_iter().zip(groups) {
            changed |= set_fields(lane, group, fields, &mut value_for);
        }
    }
    changed
}

fn set_fields<T>(
    target: &mut T,
    group: &'static str,
    fields: &[LinkField<T>],
    value_for: &mut impl FnMut(LinkFieldPath, LinkFieldKind, bool) -> Option<Value>,
) -> bool {
    let mut changed = false;
    for field in fields {
        let path = LinkFieldPath {
            group,
            name: field.name,
        };
        if let Some(value) = value_for(path, field.kind, field.bindable) {
            changed |= (field.set)(target, value);
        }
    }
    changed
}

pub(in crate::native_runner) fn apply_link_binding_value(
    layer: &mut NativeLinkLayer,
    field: &str,
    value: Value,
) -> bool {
    let mut value = Some(value);
    set_link_fields(layer, |path, _, bindable| {
        (bindable && path.is(field)).then(|| value.take()).flatten()
    })
}

/// The value kind of the Link field a binding may set at `field`.
pub(super) fn bindable_link_field_kind(field: &str) -> Option<TargetValueKind> {
    let found = kind_in(LAYER_FIELDS, field)
        .or_else(|| {
            let name = EVENT_GROUPS
                .iter()
                .find_map(|group| field.strip_prefix(group))?;
            kind_in(EVENT_FIELDS, name)
        })
        .or_else(|| {
            let name = DELAY_STAMP_GROUPS
                .iter()
                .find_map(|group| field.strip_prefix(group))?;
            kind_in(DELAY_STAMP_FIELDS, name)
        })
        .or_else(|| {
            LANE_GROUPS.iter().find_map(|(fields, groups)| {
                let name = groups.iter().find_map(|lane| field.strip_prefix(lane))?;
                kind_in(fields, name)
            })
        });
    match found? {
        (Choice, true) => Some(TargetValueKind::Enum),
        (Switch, true) => Some(TargetValueKind::Bool),
        (Number, true) => Some(TargetValueKind::Numeric),
        _ => None,
    }
}

fn kind_in<T>(fields: &[LinkField<T>], name: &str) -> Option<(LinkFieldKind, bool)> {
    fields
        .iter()
        .find(|field| field.name == name)
        .map(|field| (field.kind, field.bindable))
}

/// Loads a saved Link block: every field it has, over an Arp that starts from its defaults, the
/// Custom Arp's steps, the tiles its Delay Stamps are painted on, and its Tile Note and note
/// stamps.
pub(super) fn apply_link_payload(layer: &mut NativeLinkLayer, payload: &LinkDto) {
    let saved = serde_json::to_value(payload).expect("a Link block holds only plain values");
    layer.arp = NativeLinkArp::default();
    set_link_fields(layer, |path, kind, _| {
        let value = path.in_saved(&saved)?;
        Some(match (kind, value) {
            // Scan Sections is a choice in the menu but a number in a saved patch.
            (Choice, Value::Number(number)) => Value::String(number.to_string()),
            _ => value.clone(),
        })
    });
    if let Some(steps) = payload
        .arp
        .as_ref()
        .and_then(|arp| arp.custom_steps.as_ref())
    {
        layer.arp.pattern.apply_steps_payload(steps);
    }
    layer.apply_delay_stamp_tiles_payload(payload);
    if let Some(pitch) = &payload.pitch {
        layer.note_stamps.apply_payload(pitch);
    }
}

/// Writes a value-set value; a value outside the set changes nothing.
fn set_wire<T: Copy + PartialEq>(
    target: &mut T,
    value: Value,
    from_wire_name: fn(&str) -> Option<T>,
) -> bool {
    let Some(value) = value.as_str().and_then(from_wire_name) else {
        return false;
    };
    let changed = *target != value;
    *target = value;
    changed
}

fn set_ranged<T>(target: &mut T, value: Value, min: i32, max: i32) -> bool
where
    T: Copy + Into<i32> + TryFrom<i32>,
{
    let mut wide = (*target).into();
    if !apply_i32_value(&mut wide, value, min, max) {
        return false;
    }
    let Ok(narrow) = T::try_from(wide) else {
        return false;
    };
    *target = narrow;
    true
}

fn set_note_set(target: &mut String, value: Value) -> bool {
    let Some(value) = value.as_str() else {
        return false;
    };
    if platform_core::note_set_by_id(value).is_none() {
        return false;
    }
    apply_string_value(target, Value::String(value.into()), &[])
}

/// Writes an instrument slot: an index, or `none`.
fn set_slot(target: &mut usize, value: Value) -> bool {
    let next = if value.as_str() == Some("none") {
        usize::MAX
    } else if let Some(index) = value.as_u64() {
        usize::try_from(index).map_or(INSTRUMENT_COUNT - 1, |index| {
            index.min(INSTRUMENT_COUNT - 1)
        })
    } else {
        return false;
    };
    let changed = *target != next;
    *target = next;
    changed
}
