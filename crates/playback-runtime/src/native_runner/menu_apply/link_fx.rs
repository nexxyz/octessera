use super::super::link_fields::{set_link_fields, LinkFieldKind};
use super::super::modulation::value::{apply_bool_value, apply_string_value, apply_u8_value};
use super::super::play_fx::config::{play_fx_default_params, play_fx_param_specs, PlayFxConfig};
use super::super::{parse_named_slot_index, NativeLinkLayer, NativeMenuModel, NativeRunner, Value};
impl NativeRunner {
    pub(in crate::native_runner) fn apply_play_fx_menu_state(&mut self) -> bool {
        let before = self.play_fx_selected.clone();
        let fx_type = self
            .menu
            .value_for_key("play.fx.type")
            .unwrap_or_else(|| before.fx_type.clone());
        let target_key = self
            .menu
            .value_for_key("play.fx.target")
            .unwrap_or_else(|| before.target_key.clone());
        let params = if fx_type == before.fx_type {
            play_fx_param_specs(&fx_type)
                .iter()
                .map(|spec| {
                    let value = self
                        .menu
                        .number_for_key(&format!("play.fx.{fx_type}.{}", spec.key))
                        .map(i64::from)
                        .or_else(|| before.params.get(spec.key).copied())
                        .unwrap_or_else(|| i64::from(spec.default));
                    (spec.key.to_string(), value)
                })
                .collect()
        } else {
            let switched = self.play_fx_memory.switch(
                &before.fx_type,
                before.params_value(),
                &fx_type,
                play_fx_default_params,
            );
            PlayFxConfig::with_params(&fx_type, &target_key, &switched).params
        };
        self.play_fx_selected = PlayFxConfig {
            fx_type,
            target_key,
            params,
        };
        self.play_fx_selected != before
    }
}

/// Re-reads every Link field of the menu group `field` sits in from the menu rows under `prefix`;
/// a field whose row is absent keeps its value.
pub(super) fn apply_link_menu_group(
    menu: &NativeMenuModel,
    layer: &mut NativeLinkLayer,
    prefix: &str,
    field: &str,
) -> Option<bool> {
    let group = link_menu_group(field)?;
    let changed = set_link_fields(layer, |path, kind, _| {
        let field = path.field();
        (link_menu_group(&field) == Some(group))
            .then(|| link_menu_value(menu, &format!("{prefix}.{field}"), kind))
            .flatten()
    });
    // The Tile Note is what Assign stamps, not a Link field.
    let stamp_changed = group == "pitch" && layer.note_stamps.apply_menu_state(menu, prefix);
    Some(changed || stamp_changed)
}

/// The Link menu's row groups an edit re-reads together: Arp, Change At with Scanning and Events,
/// Probability and Note Mapping, Delay Stamps, X Axis, Y Axis, Intensity.
fn link_menu_group(field: &str) -> Option<&'static str> {
    if field.starts_with("arp.") {
        Some("arp")
    } else if matches!(
        field,
        "changeAt"
            | "scanMode"
            | "scanAxis"
            | "scanUnit"
            | "scanDirection"
            | "scanSections"
            | "scanMapping"
            | "scanLanes"
            | "notePreview"
            | "liveInst"
    ) || field.starts_with("mapping.")
    {
        Some("scan")
    } else if field.starts_with("triggerProbability")
        || field == "alwaysNoteOff"
        || field.starts_with("pitch.")
        || field == "seeded"
    {
        Some("pitch")
    } else if field.starts_with("delayStamps.") {
        Some("delayStamps")
    } else if field.starts_with("x.") {
        Some("x")
    } else if field.starts_with("y.") {
        Some("y")
    } else if field.starts_with("intensity.") {
        Some("intensity")
    } else {
        None
    }
}

fn link_menu_value(menu: &NativeMenuModel, key: &str, kind: LinkFieldKind) -> Option<Value> {
    match kind {
        LinkFieldKind::Choice => menu.value_for_key(key).map(Value::String),
        LinkFieldKind::Switch => menu
            .value_for_key(key)
            .map(|value| Value::Bool(value == "true")),
        LinkFieldKind::Number => menu.number_for_key(key).map(Value::from),
        LinkFieldKind::Slot => {
            let value = menu.value_for_key(key)?;
            if value == "none" {
                Some(Value::String(value))
            } else {
                parse_named_slot_index(&value).map(Value::from)
            }
        }
    }
}

pub(super) fn apply_link_lfo_slot_menu_state(
    menu: &NativeMenuModel,
    lfo: &mut super::super::NativeLinkLfo,
    prefix: &str,
) -> bool {
    let mut changed = false;
    if let Some(value) = link_menu_value(menu, &format!("{prefix}.enabled"), LinkFieldKind::Switch)
    {
        changed |= apply_bool_value(&mut lfo.enabled, value);
    }
    if lfo.target.is_none() && lfo.enabled {
        lfo.enabled = false;
        changed = true;
    }
    if lfo
        .target
        .as_ref()
        .is_some_and(|target| !super::super::modulation::is_live_link_lfo_target(&target.key))
    {
        lfo.target = None;
        lfo.enabled = false;
        changed = true;
    }
    if let Some(value) = link_menu_value(menu, &format!("{prefix}.period"), LinkFieldKind::Choice) {
        changed |= apply_string_value(&mut lfo.period, value, &[]);
    }
    if let Some(value) = link_menu_value(menu, &format!("{prefix}.depthPct"), LinkFieldKind::Number)
    {
        changed |= apply_u8_value(&mut lfo.depth_pct, value, 100);
    }
    changed
}
