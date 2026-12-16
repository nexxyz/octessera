pub(in crate::native_runner) fn parse_link_binding_key(key: &str) -> Option<(usize, String)> {
    let rest = key.strip_prefix("layers.")?;
    let (index, field) = rest.split_once(".link.")?;
    Some((index.parse::<usize>().ok()?, field.into()))
}

pub(in crate::native_runner) fn parse_fx_bus_binding_key(key: &str) -> Option<(usize, &str, &str)> {
    let rest = key.strip_prefix("mixer.buses.")?;
    let (index, field) = rest.split_once('.')?;
    let field = if let Some(field) = field.strip_prefix("slot1.") {
        ("slot1", field)
    } else if let Some(field) = field.strip_prefix("slot2.") {
        ("slot2", field)
    } else if let Some(field) = field.strip_prefix("slot3.") {
        ("slot3", field)
    } else {
        return Some((index.parse::<usize>().ok()?, "bus", field));
    };
    Some((index.parse::<usize>().ok()?, field.0, field.1))
}

pub(in crate::native_runner) fn parse_global_fx_binding_key(key: &str) -> Option<(usize, &str)> {
    let rest = key.strip_prefix("mixer.master.slots.")?;
    let (index, field) = rest.split_once('.')?;
    Some((index.parse::<usize>().ok()?, field))
}

pub(in crate::native_runner) fn parse_instrument_binding_key(key: &str) -> Option<(usize, &str)> {
    let rest = key.strip_prefix("instruments.")?;
    let (index, field) = rest.split_once('.')?;
    Some((index.parse::<usize>().ok()?, field))
}

/// A behavior setting key `layers.N.build.<behaviorId>.<field>`: the layer, the behavior and the
/// field.
pub(in crate::native_runner) fn parse_behavior_setting_key(
    key: &str,
) -> Option<(usize, &str, &str)> {
    let (index, rest) = key.strip_prefix("layers.")?.split_once(".build.")?;
    let (behavior_id, field) = rest.split_once('.')?;
    platform_core::get_native_behavior(behavior_id).filter(|_| behavior_id != "none")?;
    Some((index.parse::<usize>().ok()?, behavior_id, field))
}
