use super::*;

#[test]
pub(crate) fn contextual_help_scrolls_and_back_closes() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.select_label("System");
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": true }),
    );
    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    if let Some(help) = &mut runner.display.help_popup {
        help.lines = vec!["build", "link", "l3", "l4", "l5", "l6", "l7", "l8", "l9"]
            .into_iter()
            .map(String::from)
            .collect();
    }

    let scrolled = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 2, "id": "main" }),
    );
    assert_eq!(runner.display.help_popup.as_ref().unwrap().scroll, 2);
    assert!(snapshot_from(&scrolled)["display"]["lines"]
        .as_array()
        .unwrap()[0]
        .as_str()
        .unwrap()
        .contains("l3"));

    let closed = device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    assert!(runner.display.help_popup.is_none());
    assert_eq!(
        snapshot_from(&closed)["display"]["title"],
        runner.active_layer_title()
    );
}

#[test]
fn the_sample_root_lists_folders_then_other_favorites_with_one_separator() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        sample_builtin_favourite_dirs: vec![String::new(), "sd-card/octessera/samples".into()],
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("sample.choose:0:0"));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let _ = runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SampleListResult {
                instrument_slot: 0,
                sample_slot: 0,
                dir: String::new(),
                entries: vec![SampleEntry {
                    name: "Drums".into(),
                    path: "Drums".into(),
                    is_dir: true,
                }],
            },
        })
        .unwrap();
    runner.menu.open_labels(&[
        "Shape",
        "I1: Sampler direct",
        "Sampler",
        "Edit",
        "S1 Browse",
    ]);

    let labels = runner
        .menu
        .current_siblings()
        .iter()
        .map(|item| item.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(labels, ["..", "[Drums]", "[★ SD card]", "", "Built-in fav"]);
}
