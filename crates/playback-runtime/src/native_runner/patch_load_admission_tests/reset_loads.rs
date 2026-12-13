use super::*;

fn confirm_reset_load(runner: &mut NativeRunner, key: &str) -> Vec<RunnerMessage> {
    assert!(runner.menu.focus_item_key(key));
    let opened = press_main(runner);
    let lines = snapshot_from(&opened)["display"]["lines"].clone();
    let text = lines
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|line| line.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        text.contains("replaces your saved patch"),
        "{key} confirmation should warn about Auto Save: {text}"
    );
    let _ = turn_main(runner, 1);
    press_main(runner)
}

#[test]
fn empty_and_factory_patch_wait_for_the_save_like_other_loads() {
    for key in ["system.clearAll", "factory.load"] {
        let mut runner = preset_runner();
        runner.auto_save_default = true;
        runner.mark_config_dirty();
        let confirmed = confirm_reset_load(&mut runner, key);
        assert!(runner.display.confirm_dialog.is_none());
        assert_eq!(toast(&runner), Some("Saving, then loading"), "{key}");
        assert!(runner.pending.patch_load_after_save.is_some());
        assert!(runner.pending.factory_load_due_at.is_none());
        assert!(!effects(&confirmed).iter().any(is_load));

        let _ = finish_manual_default_save(&mut runner);
        assert!(runner.pending.patch_load_after_save.is_none(), "{key}");
        if key == "factory.load" {
            assert!(runner.pending.factory_load_due_at.is_some());
        } else {
            assert_eq!(toast(&runner), Some("Empty patch"));
        }
    }
}
