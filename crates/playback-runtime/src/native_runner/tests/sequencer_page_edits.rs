use super::*;

fn edit_page_setting(runner: &mut NativeRunner, field: &str, delta: i32) {
    let key = format!("layers.0.build.behaviorConfig.{field}");
    assert!(runner.menu.focus_item_key(&key), "{key}");
    runner.menu.state.editing = true;
    turn_main(runner, delta);
    runner.menu.state.editing = false;
}

#[test]
fn shrinking_the_canvas_to_one_page_and_back_keeps_the_other_pages() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.rebuild_menu();
    edit_page_setting(&mut runner, "pagesX", 1);
    edit_page_setting(&mut runner, "pageX", 1);
    grid_tap(&mut runner, 0, 0);
    for (field, delta) in [("pageX", -1), ("pagesX", -1), ("pagesX", 1), ("pageX", 1)] {
        edit_page_setting(&mut runner, field, delta);
    }
    let state = runner.serialized_state_for_layer(0).unwrap();
    assert_eq!(state["pageX"], json!(2), "{state}");
    assert_eq!(state["tiles"][0], json!(true), "{state}");
}
