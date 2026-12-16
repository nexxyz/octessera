use super::options::duck_source_options;
use super::{enum_item_from_strings, number_item, NativeMenuItem, NativeMenuValue, NumberCurve};
use crate::native_runner::fx_param_specs::{fx_param_specs, FxParam};
use crate::native_runner::timing_rows::{mode_value, timing_group, TimingGroup, TimingSection};
use realtime_engine::synth::MOD_DELAY_MAX_MS;

pub(super) fn fx_param_items(
    slot_type: &str,
    prefix: &str,
    params: &serde_json::Value,
    bus_index: Option<usize>,
) -> Vec<NativeMenuItem> {
    let mut items = if slot_type == "duck" {
        duck_source_items(prefix, params, bus_index)
    } else {
        Vec::new()
    };
    for spec in fx_param_specs(slot_type) {
        if let Some(group) = timing_group(TimingSection::Fx, slot_type, spec.key) {
            if group.fixed.first() == Some(&spec.key) {
                items.push(timing_mode_item(prefix, params, group));
            }
            if group.hides(timing_mode(params, group), spec.key) {
                continue;
            }
        }
        items.push(fx_param_row(slot_type, prefix, params, spec));
    }
    items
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

/// The Mode a slot's timing group plays: 1 for its note rows, 0 for its fixed ones.
pub(crate) fn timing_mode(params: &serde_json::Value, group: &TimingGroup) -> i64 {
    params.get(group.mode).and_then(mode_value).unwrap_or(0)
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
        vec![group.fixed_unit().to_string(), "note".to_string()],
        usize::from(timing_mode(params, group) == 1),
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

fn duck_source_items(
    prefix: &str,
    params: &serde_json::Value,
    bus_index: Option<usize>,
) -> Vec<NativeMenuItem> {
    let options = duck_source_options(bus_index.unwrap_or(usize::MAX));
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
        if key.ends_with("Ms") {
            *curve = NumberCurve::Time {
                units_per_ms: scale.round() as i32,
            };
        } else if key == "q" || key == "midQ" {
            *curve = NumberCurve::Ratio;
        } else if key == "decay" || key == "feedback" && min >= 0 {
            *curve = NumberCurve::TowardsCeiling {
                ceiling: scale.round() as i32,
            };
        }
    }
    item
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
