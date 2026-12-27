use super::audio_restart_persistence::{back, press, turn};
use super::*;
use crate::native_menu::{NativeMenuPick, NativeMenuValue};
use std::collections::BTreeSet;

struct Row {
    key: Option<String>,
    label: String,
    opens: bool,
}

/// The open page's rows, without those a Build page hides.
fn rows(runner: &NativeRunner) -> Vec<Row> {
    let siblings = runner.menu.current_siblings();
    let shown = runner.menu.shown_rows().map(Iterator::collect);
    shown
        .unwrap_or_else(|| (0..siblings.len()).collect::<Vec<_>>())
        .into_iter()
        .map(|index| &siblings[index])
        .map(|item| Row {
            key: item.key.clone(),
            label: item.label.clone(),
            opens: matches!(item.value, NativeMenuValue::Group)
                && !item.children.is_empty()
                && matches!(item.pick, NativeMenuPick::None),
        })
        .collect()
}

fn select(runner: &mut NativeRunner, index: usize) {
    turn(runner, -(rows(runner).len() as i32) - 4);
    assert_eq!(runner.menu.state.cursor, 0, "the rewind reaches row 0");
    turn(runner, index as i32);
}

/// Walks every level by encoder turns, presses and Back alone: each row's key must be the one the
/// cursor lands on, and each group that has rows must open when pressed.
fn walk(
    runner: &mut NativeRunner,
    path: &str,
    reached: &mut BTreeSet<String>,
    problems: &mut Vec<String>,
) {
    let level = rows(runner);
    let depth = runner.menu.state.stack.len();
    for (index, row) in level.iter().enumerate() {
        select(runner, index);
        let here = format!("{path}/{}", row.label);
        if let Some(key) = &row.key {
            if runner.menu.current_key() == Some(key.as_str()) {
                reached.insert(key.clone());
            } else {
                problems.push(format!("{here}: cursor is not on `{key}`"));
            }
        }
        if !row.opens {
            continue;
        }
        press(runner);
        if runner.menu.state.stack.len() != depth + 1 {
            problems.push(format!("{here}: pressing does not open the group"));
            continue;
        }
        walk(runner, &here, reached, problems);
        back(runner);
        if runner.menu.state.stack.len() != depth {
            problems.push(format!("{here}: Back does not leave the group"));
            return;
        }
    }
}

#[test]
fn every_keyed_row_is_reachable_by_encoder_turns_and_presses_from_the_menu_root() {
    let mut factory = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    factory
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    let mut default = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let (mut reached, mut problems) = (BTreeSet::new(), Vec::new());
    for runner in [&mut default, &mut factory] {
        assert!(runner.test_menu_at_root());
        walk(runner, "", &mut reached, &mut problems);
    }
    assert!(problems.is_empty(), "{problems:#?}");
    for key in [
        "play.transpose.bendGlideMs",
        "play.launch.launchAt",
        "play.xy.smoothingMs",
        "play.faders.actionCols",
    ] {
        assert!(reached.contains(key), "{key} was not reached");
    }
}
