use crate::behavior::{BehaviorConfigItem, BehaviorConfigItemType, ShownWhile};

pub(crate) fn number_item(
    key: &str,
    label: &str,
    min: i32,
    max: i32,
    step: i32,
) -> BehaviorConfigItem {
    BehaviorConfigItem {
        key: key.into(),
        label: label.into(),
        item_type: BehaviorConfigItemType::Number,
        min: Some(min),
        max: Some(max),
        step: Some(step),
        options: None,
        names_one: false,
        shown_while: None,
        asks_first: None,
    }
}

/// A number that names one of several things; see `BehaviorConfigItem::names_one`.
pub(crate) fn naming_item(key: &str, label: &str, min: i32, max: i32) -> BehaviorConfigItem {
    BehaviorConfigItem {
        names_one: true,
        ..number_item(key, label, min, max, 1)
    }
}

/// The step of its interval an automatic spawn falls on, shown while every number setting of one
/// of `intervals` is above 0.
pub(crate) fn spawn_step_item(
    key: &str,
    intervals: &'static [&'static [&'static str]],
) -> BehaviorConfigItem {
    BehaviorConfigItem {
        shown_while: Some(ShownWhile::AnyAbove {
            limit: 0,
            groups: intervals,
        }),
        ..number_item(key, "Step", 0, 63, 1)
    }
}

pub(crate) fn enum_item(key: &str, label: &str, options: &[&str]) -> BehaviorConfigItem {
    BehaviorConfigItem {
        key: key.into(),
        label: label.into(),
        item_type: BehaviorConfigItemType::Enum,
        min: None,
        max: None,
        step: None,
        options: Some(options.iter().map(|option| (*option).to_string()).collect()),
        names_one: false,
        shown_while: None,
        asks_first: None,
    }
}

pub(crate) fn bool_item(key: &str, label: &str) -> BehaviorConfigItem {
    BehaviorConfigItem {
        item_type: BehaviorConfigItemType::Bool,
        ..action_item(key, label)
    }
}

pub(crate) fn action_item(key: &str, label: &str) -> BehaviorConfigItem {
    BehaviorConfigItem {
        key: key.into(),
        label: label.into(),
        item_type: BehaviorConfigItemType::Action,
        min: None,
        max: None,
        step: None,
        options: None,
        names_one: false,
        shown_while: None,
        asks_first: None,
    }
}

/// The action every behavior that opts into Clear Grid lists; see `BehaviorWorld::clear_grid`.
pub(crate) const CLEAR_GRID: &str = "clearGrid";

pub(crate) fn clear_grid_item() -> BehaviorConfigItem {
    action_item(CLEAR_GRID, "Clear Grid")
}
