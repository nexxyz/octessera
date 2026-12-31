//! System > Audio > Audio Out, the desktop's output list, which no board shows, saves or acts on.
use super::audio_restart_persistence::press;
use super::*;

fn status(outputs: &[&str], picked: Option<&str>, playing: Option<&str>) -> HostMessage {
    HostMessage::RuntimeResult {
        result: RuntimeStoreResult::AudioOutputStatus {
            outputs: outputs.iter().map(|name| (*name).into()).collect(),
            picked: picked.map(Into::into),
            playing: playing.map(Into::into),
            message: None,
        },
    }
}

fn rows(runner: &NativeRunner) -> Vec<(String, bool)> {
    let group = runner.menu.item_for_key("audio.output.none").map(|_| ());
    group.expect("the Audio Out group");
    let mut rows = vec![("audio.output.none".to_owned(), "System Default".to_owned())];
    rows.extend(
        runner
            .audio_out
            .iter()
            .map(|(id, label, _)| (format!("audio.output.{id}"), label.clone())),
    );
    rows.into_iter()
        .map(|(key, label)| {
            let item = runner.menu.item_for_key(&key).unwrap();
            assert_eq!(item.label, label);
            (
                label,
                item.pick == crate::native_menu::NativeMenuPick::Active,
            )
        })
        .collect()
}

fn marked(rows: &[(&str, bool)]) -> Vec<(String, bool)> {
    rows.iter()
        .map(|(label, marked)| ((*label).into(), *marked))
        .collect()
}

fn open(runner: &mut NativeRunner, label: &str) -> Vec<RunnerMessage> {
    for _ in 0..40 {
        if runner.menu.current_label() == Some(label) {
            return press(runner);
        }
        super::audio_restart_persistence::turn(runner, 1);
    }
    panic!("no menu row {label}");
}

#[test]
fn opening_audio_out_lists_the_outputs_and_a_click_moves_the_sound() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    open(&mut runner, "System");
    open(&mut runner, "Audio");
    let messages = open(&mut runner, "Audio Out");
    assert_eq!(
        effects(&messages),
        vec![RuntimePlatformEffect::AudioOutputsRequest]
    );
    runner
        .send(status(&["Speakers", "USB DAC"], None, None))
        .unwrap();
    assert_eq!(
        rows(&runner),
        marked(&[
            ("System Default", true),
            ("Speakers", false),
            ("USB DAC", false)
        ])
    );

    let messages = open(&mut runner, "USB DAC");
    assert_eq!(
        effects(&messages),
        vec![RuntimePlatformEffect::AudioSelectOutput {
            id: Some("USB DAC".into())
        }]
    );
    let playing = Some("USB DAC");
    runner
        .send(status(&["Speakers", "USB DAC"], playing, playing))
        .unwrap();
    assert_eq!(runner.menu.current_label(), Some("USB DAC"));
    let expected = marked(&[
        ("System Default", false),
        ("Speakers", false),
        ("USB DAC", true),
    ]);
    assert_eq!(rows(&runner), expected);

    let payload = runner.config_payload();
    runner.apply_config_payload(payload).unwrap();
    assert_eq!(rows(&runner), expected, "a load keeps the list");
}

#[test]
fn a_picked_output_that_is_not_there_is_listed_as_missing_beside_the_marked_default() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .send(status(&["Speakers"], Some("USB DAC"), None))
        .unwrap();
    assert_eq!(
        rows(&runner),
        marked(&[
            ("System Default", true),
            ("Speakers", false),
            ("Missing: USB DAC", false)
        ])
    );
}

/// Orange, Raspberry Gadget and Raspberry Host: no menu row, no help target, and nothing saved,
/// also when a host status arrived.
#[test]
fn no_board_shows_or_saves_audio_out() {
    for (role_available, role) in [(false, "gadget"), (true, "gadget"), (true, "host")] {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            jack_audio_required: true,
            usb_data_role_available: role_available,
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        let mut payload = crate::pi_default_config();
        payload["runtimeConfig"]["usb"]["dataRole"] = json!(role);
        runner.apply_config_payload(payload).unwrap();
        let before = runner.config_payload();
        runner
            .send(status(&["Speakers"], Some("Speakers"), Some("Speakers")))
            .unwrap();
        for rebuilt in [false, true] {
            if rebuilt {
                runner.rebuild_menu();
            }
            assert!(runner.menu.item_for_key("audio.output.none").is_none());
            assert!(!runner
                .menu
                .help_targets()
                .iter()
                .any(|target| target.key.contains("action:audio.output")
                    || target.path.contains("Audio > Audio Out")));
        }
        assert_eq!(runner.config_payload(), before);
        let system =
            super::super::system_persistence::SystemPersistenceState::system_document(&runner)
                .unwrap();
        assert!(!system.to_string().contains("Speakers"));
    }
}

/// The desktop writes the board's System keys and nothing for its output, so its system document
/// loads on a board and saves back unchanged.
#[test]
fn a_desktop_system_document_carries_no_output_to_a_board() {
    let mut desktop = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    desktop
        .apply_config_payload(crate::desktop_default_config())
        .unwrap();
    desktop
        .send(status(&["Speakers"], Some("Speakers"), Some("Speakers")))
        .unwrap();
    let document = |runner: &NativeRunner| {
        super::super::system_persistence::SystemPersistenceState::system_document(runner).unwrap()
    };
    let saved = document(&desktop);
    assert!(!saved.to_string().contains("Speakers"));

    let mut board = NativeRunner::new(NativeRunnerConfig {
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    board
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    board
        .apply_system_document_preserving_patch(&saved)
        .unwrap();
    assert_eq!(document(&board), saved);
}

/// No picker offers an output, but a patch file can name one: a board loads such an Aux or Faders
/// tile click cleared.
#[test]
fn a_board_clears_a_patch_click_that_names_an_output() {
    let mut board = NativeRunner::new(NativeRunnerConfig {
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    board
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    let mut patch = split_system_patch_documents(&board.config_payload())
        .unwrap()
        .patch;
    let click = json!({ "kind": "platform_effect", "action": "audio.output:USB DAC" });
    let runtime = &mut patch["runtimeConfig"];
    for bank in ["auxBindings", "shiftAuxBindings"] {
        runtime[bank]["aux1"] = json!({ "turnKey": null, "pressAction": click });
    }
    let tile = &mut runtime["faders"]["tiles"][0];
    assert!(tile.is_object());
    tile["action"] = click.clone();
    tile["shiftAction"] = click;

    board
        .apply_store_result(RuntimeStoreResult::LoadDefaultResult {
            payload: Some(patch),
        })
        .unwrap();
    assert!(board.aux_bindings[0].is_none() && board.shift_aux_bindings[0].is_none());
    assert!(!board.config_payload().to_string().contains("audio.output"));
    let pressed = device_input(&mut board, json!({ "type": "encoder_press", "id": "aux1" }));
    let pressed = effects(&pressed);
    assert!(
        !pressed.iter().any(|effect| matches!(
            effect,
            RuntimePlatformEffect::AudioSelectOutput { .. }
                | RuntimePlatformEffect::AudioOutputsRequest
        )),
        "{pressed:?}"
    );
}
