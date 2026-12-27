use super::menu_edit_dispatch::{configured_runner, edit_contexts, editable_keys};
use super::system_boot_load::{board_config, booted_runner};
use super::*;
use crate::native_runner::restart_settings::is_restart_setting;
use crate::native_runner::system_persistence::SystemPersistenceState;

/// Rows whose edit changes what they show but nothing of the config both documents split from:
/// the drum voice being edited and the Tile Map type being assigned; every `Bend` row is live
/// only and never saved.
const VIEW_ONLY: [&str; 2] = ["instruments.0.drum.voice", "play.faders.tile.type"];
const PARTS: usize = 4;

type Context = (NativeRunnerConfig, Box<dyn Fn(&mut NativeRunner)>);

/// The dispatch test's contexts on the desktop config, then a board, which visits only the rows
/// the desktop does not show.
fn contexts() -> Vec<Context> {
    let mut contexts: Vec<Context> = edit_contexts()
        .into_iter()
        .map(|configure| (NativeRunnerConfig::default(), configure))
        .collect();
    contexts.push((board_config(), Box::new(|_| {})));
    contexts
}

/// Every editable row once, with the first context that shows it. Perf. Mode, the restart
/// setting, saves only through its restart choice and applies after the restart, so
/// `apply_save_system_settings_writes_a_system_document_only` boots it again instead.
fn edit_cases(contexts: &[Context]) -> Vec<(usize, String)> {
    let mut seen = std::collections::BTreeSet::new();
    let mut cases = Vec::new();
    for (index, (config, configure)) in contexts.iter().enumerate() {
        let mut keys = Vec::new();
        editable_keys(
            &configured_runner(config, &**configure).menu.root,
            &mut keys,
        );
        cases.extend(
            keys.into_iter()
                .filter(|key| !is_restart_setting(key) && seen.insert(key.clone()))
                .map(|key| (index, key)),
        );
    }
    cases
}

/// What the device stores, the System and the default patch, loaded as boot loads them.
fn saved_and_rebooted(config: &NativeRunnerConfig, runner: &NativeRunner) -> NativeRunner {
    let system = SystemPersistenceState::document_for_ordinary_save(runner).unwrap();
    let patch = SystemPersistenceState::patch_document(runner).unwrap();
    booted_runner(config.clone(), system, patch)
}

fn shown(runner: &NativeRunner, key: &str) -> (Option<String>, Option<i32>) {
    (
        runner.menu.value_for_key(key),
        runner.menu.number_for_key(key),
    )
}

fn send(runner: &mut NativeRunner, input: Value) -> Result<(), String> {
    runner
        .send(HostMessage::DeviceInput {
            input,
            request_snapshot: None,
        })
        .map(|_| ())
}

/// One encoder step on `key` as the device makes it: press, turn, press. A picker row opens its
/// list instead, so the turn and press go on into the neighboring entry until one is chosen.
fn device_edit(runner: &mut NativeRunner, key: &str, delta: i8) -> Result<(), String> {
    assert!(runner.menu.focus_item_key(key), "{key} is not in the menu");
    let depth = runner.menu.state.stack.len();
    let before = shown(runner, key);
    let press = json!({ "type": "encoder_press", "id": "main" });
    send(runner, press.clone())?;
    send(
        runner,
        json!({ "type": "encoder_turn", "delta": delta, "id": "main" }),
    )?;
    send(runner, press.clone())?;
    for _ in 0..3 {
        if runner.menu.state.stack.len() <= depth || shown(runner, key) != before {
            break;
        }
        send(
            runner,
            json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        )?;
        send(runner, press.clone())?;
    }
    Ok(())
}

enum Edit {
    Survives,
    ViewOnly,
    Lost(String),
}

/// Edits `key` one step up, else one step down, then saves both documents and boots a fresh
/// runner from them.
fn saved_edit((config, configure): &Context, key: &str) -> Edit {
    let mut lost = format!("{key}: neither step changes the value the rebuilt menu shows");
    for delta in [1, -1] {
        let mut runner = configured_runner(config, &**configure);
        super::rows_in_effect::bring_into_effect(&mut runner, key);
        let before = shown(&runner, key);
        let config_before = runner.config_payload();
        if let Err(error) = device_edit(&mut runner, key, delta) {
            return Edit::Lost(format!("{key} {delta:+}: {error}"));
        }
        runner.rebuild_menu();
        let edited = shown(&runner, key);
        if edited == before {
            continue;
        }
        if runner.config_payload() == config_before {
            return Edit::ViewOnly;
        }
        let reloaded = shown(&saved_and_rebooted(config, &runner), key);
        if reloaded == edited {
            return Edit::Survives;
        }
        lost = format!("{key} {delta:+}: edited to {edited:?}, reloaded as {reloaded:?}");
    }
    Edit::Lost(lost)
}

/// Every `PARTS`th row from `part` on: edited through the encoder, saved and booted again.
fn assert_menu_edits_survive_a_reboot(part: usize) {
    let contexts = contexts();
    let (mut view_only, mut lost) = (Vec::new(), Vec::new());
    let cases = edit_cases(&contexts);
    let mut expected_view_only = Vec::new();
    for (_, (context, key)) in cases
        .iter()
        .enumerate()
        .filter(|(index, _)| index % PARTS == part)
    {
        if VIEW_ONLY.contains(&key.as_str()) || key.ends_with(".bend") {
            expected_view_only.push(key.clone());
        }
        match saved_edit(&contexts[*context], key) {
            Edit::Survives => {}
            Edit::ViewOnly => view_only.push(key.clone()),
            Edit::Lost(error) => lost.push(error),
        }
    }
    assert!(
        lost.is_empty(),
        "rows whose edit is refused, does not change what the rebuilt row shows, or is not \
         shown again after a reboot: {lost:#?}"
    );
    assert_eq!(
        view_only, expected_view_only,
        "rows whose edit leaves the saved config unchanged"
    );
}

#[test]
fn menu_edits_survive_a_reboot_part_1() {
    assert_menu_edits_survive_a_reboot(0);
}

#[test]
fn menu_edits_survive_a_reboot_part_2() {
    assert_menu_edits_survive_a_reboot(1);
}

#[test]
fn menu_edits_survive_a_reboot_part_3() {
    assert_menu_edits_survive_a_reboot(2);
}

#[test]
fn menu_edits_survive_a_reboot_part_4() {
    assert_menu_edits_survive_a_reboot(3);
}
