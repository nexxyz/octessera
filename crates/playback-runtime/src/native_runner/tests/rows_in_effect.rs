//! Sets what a hidden menu row waits for, so a test can edit any row on the device.

use super::*;
use crate::native_menu::{NativeMenuItem, NativeMenuPick, NativeMenuValue};
use platform_core::ShownWhile;

/// Sets the rows beside `key`'s row, and beside the groups it is in, to what shows it.
pub(super) fn bring_into_effect(runner: &mut NativeRunner, key: &str) {
    let chain = runner.menu.item_chain_for_key(key);
    let chain = chain.unwrap_or_else(|| panic!("no row {key}"));
    let waits = chain
        .windows(2)
        .filter_map(|levels| match levels[1].pick {
            NativeMenuPick::ShownWhile(condition) => {
                Some(edits(condition, levels[1], &levels[0].children))
            }
            _ => None,
        })
        .flatten()
        .collect::<Vec<_>>();
    for (key, wanted) in waits {
        assert!(runner.menu.focus_item_key(&key), "{key}");
        runner.menu.state.editing = !matches!(wanted, Wanted::Target);
        match wanted {
            Wanted::Number(value) => {
                runner.menu.set_number_value_for_key(&key, value);
            }
            Wanted::Option(option) => {
                runner.menu.set_enum_value_for_key(&key, &option);
            }
            Wanted::On => {
                if let Some(lfo) = key.strip_suffix(".enabled") {
                    bind_bpm_where_empty(runner, format!("{lfo}.target"));
                }
                runner.menu.set_bool_value_for_key(&key, true);
            }
            Wanted::Target => {
                bind_bpm_where_empty(runner, key);
                continue;
            }
        }
        runner.apply_menu_key_at_edit_end(&key).unwrap();
        runner.menu.state.editing = false;
    }
}

enum Wanted {
    Number(i32),
    Option(String),
    On,
    Target,
}

fn edits(
    condition: ShownWhile,
    item: &NativeMenuItem,
    siblings: &[NativeMenuItem],
) -> Vec<(String, Wanted)> {
    let beside = |field: &str| {
        siblings
            .iter()
            .find(|row| {
                let key = row.key.as_deref().unwrap_or_default();
                key.ends_with(&format!(".{field}"))
            })
            .unwrap()
    };
    let edit = |field: &str, wanted| (beside(field).key.clone().unwrap(), wanted);
    match condition {
        ShownWhile::Picked { field, option } => vec![edit(field, Wanted::Option(option.into()))],
        ShownWhile::PickedOther { field, option } => {
            let NativeMenuValue::Enum { options, selected } = &beside(field).value else {
                panic!("{field} is no choice");
            };
            if options[*selected] != option {
                return vec![];
            }
            let other = options.iter().find(|other| *other != option).unwrap();
            vec![edit(field, Wanted::Option(other.clone()))]
        }
        ShownWhile::On(field) => vec![edit(field, Wanted::On)],
        ShownWhile::AnyAbove { limit, groups } => {
            let above = |field: &&str| edit(field, Wanted::Number(limit + 1));
            groups[0].iter().map(above).collect()
        }
        ShownWhile::Below { field, limit } => vec![edit(field, Wanted::Number(limit - 1))],
        ShownWhile::TargetPicked => {
            let place = siblings.iter().position(|row| std::ptr::eq(row, item));
            let picker = &siblings[place.unwrap() - 1];
            vec![(picker.key.clone().unwrap(), Wanted::Target)]
        }
    }
}

fn bind_bpm_where_empty(runner: &mut NativeRunner, target: String) {
    let Some(picker) = runner.menu.item_for_key(&target) else {
        return;
    };
    if picker.label.ends_with("(none)") {
        let binding = runner.menu.binding_spec_for_key("transport.bpm").unwrap();
        runner
            .execute_menu_action(NativeMenuAction::SetParamBinding { target, binding })
            .unwrap();
    }
}
