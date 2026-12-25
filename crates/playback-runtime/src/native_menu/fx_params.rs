use super::options::fx_source_options;
use super::{
    bool_item, enum_item_from_strings, number_curve_for_key, number_item, NativeMenuItem,
    NativeMenuValue, NumberCurve,
};
use crate::native_runner::fx_param_specs::{fx_param_specs, FxParam};
use crate::native_runner::timing_rows::{lock_value, timing_group, TimingGroup, TimingSection};
use realtime_engine::synth::{fx_listens_to_source, MOD_DELAY_MAX_MS};

pub(super) fn fx_param_items(
    slot_type: &str,
    prefix: &str,
    params: &serde_json::Value,
    bus_index: Option<usize>,
) -> Vec<NativeMenuItem> {
    let mut items = if fx_listens_to_source(slot_type) {
        fx_source_items(prefix, params, bus_index)
    } else {
        Vec::new()
    };
    for spec in fx_param_specs(slot_type) {
        let group = timing_group(TimingSection::Fx, slot_type, spec.key);
        if let Some(group) = group {
            if group.fixed.first() == Some(&spec.key) {
                items.push(timing_mode_item(prefix, params, group));
            }
            if group.slot_hides(params, spec.key) {
                continue;
            }
        }
        items.push(fx_param_row(slot_type, prefix, params, spec));
        if let Some(group) = group.filter(|group| group.note.last() == Some(&spec.key)) {
            items.extend(phase_lock_item(prefix, params, group));
        }
    }
    items
}

/// A timing group's Phase Lock row, On unless saved false; `None` for a group without one.
pub(crate) fn phase_lock_item(
    prefix: &str,
    params: &serde_json::Value,
    group: &TimingGroup,
) -> Option<NativeMenuItem> {
    let lock = group.lock?;
    let on = params.get(lock).and_then(lock_value).unwrap_or(true);
    Some(bool_item("Phase Lock", format!("{prefix}.{lock}"), on))
}

/// The number row of `spec`, as it shows whatever its timing Mode row says.
pub(crate) fn fx_param_row(
    slot_type: &str,
    prefix: &str,
    params: &serde_json::Value,
    spec: &FxParam,
) -> NativeMenuItem {
    if spec.key == "depthMs" {
        fx_number_item(
            prefix,
            params,
            &mod_delay_depth_spec(slot_type, params, spec),
        )
    } else {
        fx_number_item(prefix, params, spec)
    }
}

/// A Mode row: `Time Mode` for `timeMode`, choosing the fixed unit or `note`.
fn timing_mode_item(
    prefix: &str,
    params: &serde_json::Value,
    group: &TimingGroup,
) -> NativeMenuItem {
    let name = group.mode.strip_suffix("Mode").unwrap_or(group.mode);
    let label = format!("{} Mode", super::format_values::title_case(name));
    enum_item_from_strings(
        &label,
        format!("{prefix}.{}", group.mode),
        vec![group.unit.to_string(), "note".to_string()],
        usize::from(group.mode_of(params) == 1),
    )
}

/// Vibrato, Chorus and Flanger Depth stops where Base + Depth reaches the engine's longest delay.
fn mod_delay_depth_spec(slot_type: &str, params: &serde_json::Value, depth: &FxParam) -> FxParam {
    let base = fx_param_specs(slot_type)
        .iter()
        .find(|spec| spec.key == "baseMs")
        .map_or(0.0, |spec| fx_param_number(params, spec.key, spec.default));
    let cap = ((f64::from(MOD_DELAY_MAX_MS) - base) * depth.scale).round() as i32;
    FxParam {
        max: depth.max.min(cap).max(depth.min),
        ..*depth
    }
}

fn fx_source_items(
    prefix: &str,
    params: &serde_json::Value,
    bus_index: Option<usize>,
) -> Vec<NativeMenuItem> {
    let options = fx_source_options(bus_index.unwrap_or(usize::MAX));
    vec![
        enum_item_from_strings(
            "Source",
            format!("{prefix}.source"),
            options.clone(),
            options
                .iter()
                .position(|option| option == &fx_param_string(params, "source", "I1"))
                .unwrap_or(0),
        ),
        enum_item_from_strings(
            "Source Tap",
            format!("{prefix}.sourceTap"),
            vec!["pre".into(), "post".into()],
            match fx_param_string(params, "sourceTap", "pre").as_str() {
                "post" => 1,
                _ => 0,
            },
        ),
    ]
}

fn fx_number_item(prefix: &str, params: &serde_json::Value, spec: &FxParam) -> NativeMenuItem {
    let FxParam {
        key,
        label,
        min,
        max,
        step,
        scale,
        default,
    } = *spec;
    let mut item = number_item(
        label,
        format!("{prefix}.{key}"),
        ((fx_param_number(params, key, default) * scale).round() as i32).clamp(min, max),
        min,
        max,
        step,
    );
    if let NativeMenuValue::Number { curve, .. } = &mut item.value {
        *curve = fx_param_curve(spec);
    }
    item
}

/// The encoder curve of the number row of `spec`.
pub(crate) fn fx_param_curve(spec: &FxParam) -> NumberCurve {
    let units = spec.scale.round() as i32;
    match spec.key {
        key if key.ends_with("Ms") => NumberCurve::Time {
            units_per_ms: units,
        },
        "q" | "midQ" => NumberCurve::Ratio,
        "decay" => NumberCurve::TowardsCeiling { ceiling: units },
        "feedback" if spec.min >= 0 => NumberCurve::TowardsCeiling { ceiling: units },
        key => number_curve_for_key(key),
    }
}

fn fx_param_number(params: &serde_json::Value, key: &str, default: f64) -> f64 {
    params
        .get(key)
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(default)
}

fn fx_param_string(params: &serde_json::Value, key: &str, default: &str) -> String {
    params
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or(default)
        .into()
}
