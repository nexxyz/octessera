use super::super::fx_param_specs::fx_type_has_field;
use crate::native_menu::{is_valid_fx_bus_slot_type, is_valid_global_fx_slot_type};
use platform_core::{BUS_COUNT, GLOBAL_FX_SLOT_COUNT, INSTRUMENT_COUNT, LAYER_COUNT};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum TargetMode {
    Numeric,
    Discrete,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum TargetValueKind {
    Numeric,
    /// A number that names one of several things rather than measuring one: a page, a pattern, a
    /// random seed, a MIDI channel or a note length.
    Named,
    Enum,
    Bool,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Endpoint {
    GlobalControl { key: String },
    LayerControl { layer_index: usize, key: String },
    InstrumentMixer { index: usize },
    InstrumentParameter { index: usize, field: String },
    FxBusMixer { index: usize },
    FxBusSlot { bus_index: usize, slot: usize },
    GlobalFxSlot { slot: usize },
    PlayFx,
}

pub(crate) fn classify_key(key: &str) -> Option<(TargetValueKind, TargetMode, Endpoint)> {
    if key.starts_with("instruments.") {
        let (index, field) = indexed_key(key, "instruments.")?;
        return classify_instrument_key(index, field);
    }
    if key.starts_with("mixer.") {
        if let Some((index, field)) = indexed_key(key, "mixer.buses.") {
            return classify_bus_key(index, field);
        }
        let (index, field) = indexed_key(key, "mixer.master.slots.")?;
        return classify_global_fx_key(index, field);
    }
    if let Some(result) = classify_global_key(key) {
        return Some(result);
    }
    if let Some((index, field)) = indexed_key(key, "layers.") {
        return classify_layer_key(index, field);
    }
    classify_play_key(key).map(|(kind, mode)| (kind, mode, Endpoint::PlayFx))
}

pub(super) fn target_kind_for_binding(
    binding: &super::super::NativeParamBinding,
) -> Result<(TargetMode, &'static str), ()> {
    let Some((value_kind, mode, _)) = classify_key(&binding.key) else {
        return Err(());
    };
    let expected = match value_kind {
        TargetValueKind::Numeric | TargetValueKind::Named => "number",
        TargetValueKind::Enum => "enum",
        TargetValueKind::Bool => "bool",
    };
    if binding.kind != expected {
        return Err(());
    }
    Ok((mode, expected))
}

/// Whether the setting `key` holds a number a move may pass through on its way to another; a
/// choice, a switch and a number that only names something have nothing between two values.
pub(super) fn glides(key: &str) -> bool {
    matches!(classify_key(key), Some((TargetValueKind::Numeric, _, _)))
}

fn classify_global_key(key: &str) -> Option<(TargetValueKind, TargetMode, Endpoint)> {
    let (value_kind, mode) = match key {
        "transport.bpm" | "transport.swingA" | "transport.swingB" => {
            (TargetValueKind::Numeric, TargetMode::Numeric)
        }
        "randomSeed" => (TargetValueKind::Named, TargetMode::Discrete),
        _ => (
            super::mapping_settings::mapping_setting_kind(key)?,
            TargetMode::Discrete,
        ),
    };
    Some((
        value_kind,
        mode,
        Endpoint::GlobalControl { key: key.into() },
    ))
}

fn classify_layer_key(
    layer_index: usize,
    field: &str,
) -> Option<(TargetValueKind, TargetMode, Endpoint)> {
    if layer_index >= LAYER_COUNT {
        return None;
    }
    let value_kind = if matches!(field, "algorithmStep" | "build.listenTo") {
        TargetValueKind::Enum
    } else if let Some(field) = field.strip_prefix("build.") {
        let (behavior_id, field) = field.split_once('.')?;
        super::super::behavior_settings::behavior_setting_kind(behavior_id, field)?
    } else {
        let field = field.strip_prefix("link.")?;
        super::super::link_fields::bindable_link_field_kind(field)?
    };
    Some((
        value_kind,
        TargetMode::Discrete,
        Endpoint::LayerControl {
            layer_index,
            key: field.into(),
        },
    ))
}

fn classify_instrument_key(
    index: usize,
    field: &str,
) -> Option<(TargetValueKind, TargetMode, Endpoint)> {
    if index >= INSTRUMENT_COUNT {
        return None;
    }
    let (value_kind, mode) = super::target_table::instrument_field_target(field)?;
    let endpoint = if matches!(field, "mixer.volume" | "mixer.pan") {
        Endpoint::InstrumentMixer { index }
    } else {
        Endpoint::InstrumentParameter {
            index,
            field: field.into(),
        }
    };
    Some((value_kind, mode, endpoint))
}

fn classify_bus_key(index: usize, field: &str) -> Option<(TargetValueKind, TargetMode, Endpoint)> {
    if index >= BUS_COUNT {
        return None;
    }
    if matches!(field, "volume" | "pan") {
        return Some((
            TargetValueKind::Numeric,
            TargetMode::Numeric,
            Endpoint::FxBusMixer { index },
        ));
    }
    let (slot, value_kind, mode) = if let Some((slot, "type")) = parse_fx_slot_field(field) {
        (slot, TargetValueKind::Enum, TargetMode::Discrete)
    } else {
        let (slot, field) = parse_fx_slot_field(field)?;
        let (value_kind, mode) = typed_fx_field_target(field, is_valid_fx_bus_slot_type)?;
        (slot, value_kind, mode)
    };
    Some((
        value_kind,
        mode,
        Endpoint::FxBusSlot {
            bus_index: index,
            slot,
        },
    ))
}

fn classify_global_fx_key(
    index: usize,
    field: &str,
) -> Option<(TargetValueKind, TargetMode, Endpoint)> {
    if index >= GLOBAL_FX_SLOT_COUNT {
        return None;
    }
    let (value_kind, mode) = if field == "type" {
        (TargetValueKind::Enum, TargetMode::Discrete)
    } else {
        typed_fx_field_target(field, is_valid_global_fx_slot_type)?
    };
    Some((value_kind, mode, Endpoint::GlobalFxSlot { slot: index }))
}

fn classify_play_key(key: &str) -> Option<(TargetValueKind, TargetMode)> {
    if key == "play.fx.type" || key == "play.fx.target" {
        return Some((TargetValueKind::Enum, TargetMode::Discrete));
    }
    let param = super::super::play_fx::config::play_fx_param_at(key)?;
    let value_kind = match param.names_one {
        true => TargetValueKind::Named,
        false => TargetValueKind::Numeric,
    };
    Some((value_kind, super::target_table::play_field_mode(param.key)))
}

/// The target of an FX slot field `<type>.<param>`, when `is_valid` takes the type and the type
/// has the param.
fn typed_fx_field_target(
    field: &str,
    is_valid: fn(&str) -> bool,
) -> Option<(TargetValueKind, TargetMode)> {
    let (fx_type, param) = field.split_once('.')?;
    if fx_type == "none" || !is_valid(fx_type) || !fx_type_has_field(fx_type, param) {
        return None;
    }
    super::target_table::fx_field_target(param)
}

fn parse_fx_slot_field(field: &str) -> Option<(usize, &str)> {
    let (slot, field) = field.split_once('.')?;
    let slot = match slot {
        "slot1" => 0,
        "slot2" => 1,
        "slot3" => 2,
        _ => return None,
    };
    Some((slot, field))
}

/// `prefix` then a plain index then the field: `linkLfos.2.depthPct` is `(2, "depthPct")`.
pub(super) fn indexed_key<'a>(key: &'a str, prefix: &str) -> Option<(usize, &'a str)> {
    let rest = key.strip_prefix(prefix)?;
    let (index, field) = rest.split_once('.')?;
    let parsed = index.parse::<usize>().ok()?;
    (index == parsed.to_string()).then_some((parsed, field))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification_is_closed_world_and_endpoint_aware() {
        let volume = classify_key("instruments.0.mixer.volume").unwrap();
        let pan = classify_key("instruments.0.mixer.pan").unwrap();
        assert_eq!(volume.1, TargetMode::Numeric);
        assert_eq!(volume.2, pan.2);
        assert_eq!(
            classify_key("mixer.buses.0.slot1.delay.feedback")
                .unwrap()
                .2,
            classify_key("mixer.buses.0.slot1.delay.mixPct").unwrap().2
        );
        assert_eq!(
            classify_key("mixer.buses.0.slot1.delay.timeMs").unwrap().1,
            TargetMode::Discrete
        );
        for key in [
            "unknown.target",
            "instruments.0.unknown",
            "instruments.99.mixer.volume",
            "layers.0.link.unknown",
            "layers.0.build.life.unknown",
            "layers.0.build.behaviorConfig.randomTickInterval",
            "layers.0.build.brain.randomTickInterval",
            "mixer.buses.0.slot1.reverb.feedback",
            "mixer.buses.0.slot1.params.feedback",
            "mixer.master.slots.0.delay.feedback",
        ] {
            assert!(classify_key(key).is_none(), "{key} must be unsupported");
        }
    }
}
