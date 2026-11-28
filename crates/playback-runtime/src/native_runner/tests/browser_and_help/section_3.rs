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
