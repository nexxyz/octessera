use super::{
    NativeMenuAction, NativeMenuItem, NativeMenuPick, NativeMenuValue, NumberCurve, PlatformAction,
};
use platform_core::ShownWhile;
use realtime_engine::synth::SignalSource;

pub(in crate::native_menu) fn group(
    label: impl Into<String>,
    children: Vec<NativeMenuItem>,
) -> NativeMenuItem {
    NativeMenuItem {
        label: label.into(),
        breadcrumb: None,
        key: None,
        value: NativeMenuValue::Group,
        children,
        pick: NativeMenuPick::None,
    }
}

pub(in crate::native_menu) fn keyed_group(
    label: impl Into<String>,
    key: impl Into<String>,
    children: Vec<NativeMenuItem>,
) -> NativeMenuItem {
    NativeMenuItem {
        label: label.into(),
        breadcrumb: None,
        key: Some(key.into()),
        value: NativeMenuValue::Group,
        children,
        pick: NativeMenuPick::None,
    }
}

pub(in crate::native_menu) fn enum_item(
    label: impl Into<String>,
    key: impl Into<String>,
    options: Vec<&str>,
    selected: usize,
) -> NativeMenuItem {
    NativeMenuItem {
        label: label.into(),
        breadcrumb: None,
        key: Some(key.into()),
        value: NativeMenuValue::Enum {
            options: options.into_iter().map(String::from).collect(),
            selected,
        },
        children: vec![],
        pick: NativeMenuPick::None,
    }
}

/// An enum row over every value of a saved value set, selecting `value`.
pub(in crate::native_menu) fn wire_enum_item<T: Copy + PartialEq, const N: usize>(
    label: impl Into<String>,
    key: impl Into<String>,
    values: [T; N],
    wire_name: fn(T) -> &'static str,
    value: T,
) -> NativeMenuItem {
    let selected = values.iter().position(|candidate| *candidate == value);
    enum_item(
        label,
        key,
        values.map(wire_name).to_vec(),
        selected.unwrap_or(0),
    )
}

pub(in crate::native_menu) fn number_item(
    label: impl Into<String>,
    key: impl Into<String>,
    value: i32,
    min: i32,
    max: i32,
    step: i32,
) -> NativeMenuItem {
    let key = key.into();
    NativeMenuItem {
        label: label.into(),
        breadcrumb: None,
        key: Some(key.clone()),
        value: NativeMenuValue::Number {
            value,
            min,
            max,
            step,
            curve: number_curve_for_key(&key),
        },
        children: vec![],
        pick: NativeMenuPick::None,
    }
}

/// `item`, shown while the rows beside it hold what `condition` names.
pub(in crate::native_menu) fn shown_while(
    condition: ShownWhile,
    item: NativeMenuItem,
) -> NativeMenuItem {
    NativeMenuItem {
        pick: NativeMenuPick::ShownWhile(condition),
        ..item
    }
}

pub(in crate::native_menu) fn bool_item(
    label: impl Into<String>,
    key: impl Into<String>,
    value: bool,
) -> NativeMenuItem {
    NativeMenuItem {
        label: label.into(),
        breadcrumb: None,
        key: Some(key.into()),
        value: NativeMenuValue::Bool { value },
        children: vec![],
        pick: NativeMenuPick::None,
    }
}

pub(in crate::native_menu) fn text_item(
    label: impl Into<String>,
    key: impl Into<String>,
    value: impl Into<String>,
    max_len: usize,
) -> NativeMenuItem {
    NativeMenuItem {
        label: label.into(),
        breadcrumb: None,
        key: Some(key.into()),
        value: NativeMenuValue::Text {
            value: value.into(),
            max_len,
            cursor: 0,
        },
        children: vec![],
        pick: NativeMenuPick::None,
    }
}

pub(in crate::native_menu) fn action_item(
    label: impl Into<String>,
    key: impl Into<String>,
    action: NativeMenuAction,
) -> NativeMenuItem {
    NativeMenuItem {
        label: label.into(),
        breadcrumb: None,
        key: Some(key.into()),
        value: NativeMenuValue::Action(action),
        children: vec![],
        pick: NativeMenuPick::None,
    }
}

/// A Shape page's Signal row, keyed `signal.*`, which opens the view of `source`.
pub(in crate::native_menu) fn signal_item(key: String, source: SignalSource) -> NativeMenuItem {
    action_item(
        "Signal",
        key,
        NativeMenuAction::PlatformEffect(PlatformAction::Signal(source)),
    )
}

pub(in crate::native_menu) fn selected_index(options: &[&str], value: &str) -> usize {
    options
        .iter()
        .position(|option| *option == value)
        .unwrap_or(0)
}

pub(in crate::native_menu) fn slot_option_selected(slot: usize, option_count: usize) -> usize {
    if slot == usize::MAX {
        0
    } else {
        (slot + 1).min(option_count.saturating_sub(1))
    }
}

pub(in crate::native_menu) fn enum_item_from_strings(
    label: impl Into<String>,
    key: impl Into<String>,
    options: Vec<String>,
    selected: usize,
) -> NativeMenuItem {
    NativeMenuItem {
        label: label.into(),
        breadcrumb: None,
        key: Some(key.into()),
        value: NativeMenuValue::Enum { options, selected },
        children: vec![],
        pick: NativeMenuPick::None,
    }
}

/// Millisecond keys step like times and frequency keys by ratio; instrument cutoffs are already a
/// logarithmic 0..255 index, so they stay linear.
pub(crate) fn number_curve_for_key(key: &str) -> NumberCurve {
    if key.ends_with("Ms") {
        NumberCurve::Time { units_per_ms: 1 }
    } else if key.ends_with("Hz") && !key.ends_with("cutoffHz") {
        NumberCurve::Ratio
    } else {
        NumberCurve::Linear
    }
}

/// Makes a group open its children as a list to pick from.
pub(in crate::native_menu) fn pick_list(mut item: NativeMenuItem) -> NativeMenuItem {
    item.pick = NativeMenuPick::List;
    item
}

/// Marks the list entries `is_active` picks and the folders that hold them; whether any is.
pub(crate) fn mark_active(
    items: &mut [NativeMenuItem],
    is_active: &dyn Fn(&NativeMenuItem) -> bool,
) -> bool {
    let mut any = false;
    for item in items {
        let active = if item.children.is_empty() {
            is_active(item)
        } else {
            mark_active(&mut item.children, is_active)
        };
        if active {
            item.pick = NativeMenuPick::Active;
        } else if item.pick == NativeMenuPick::Active {
            item.pick = NativeMenuPick::None;
        }
        any |= active;
    }
    any
}
