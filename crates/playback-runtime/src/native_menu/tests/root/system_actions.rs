use super::section_1::group_labels;
use super::*;

#[test]
fn system_actions_preserve_direct_effects_and_named_presets() {
    let menu = NativeMenuModel::new(config());
    assert!(matches!(
        menu.item_for_key("preset.load").map(|item| item.value),
        Some(NativeMenuValue::Group)
    ));
    assert!(matches!(
        menu.item_for_key("preset.load.none").map(|item| item.value),
        Some(NativeMenuValue::Action(NativeMenuAction::PlatformEffect(
            PlatformAction::PresetRefresh
        )))
    ));
    for key in [
        "midi.panic",
        "system.info",
        "system.controlsHelp",
        "system.reboot",
        "system.shutdown",
    ] {
        assert!(
            matches!(
                menu.item_for_key(key).map(|item| item.value),
                Some(NativeMenuValue::Action(NativeMenuAction::PlatformEffect(_)))
            ),
            "{key} should be a direct action"
        );
    }

    let mut named = config();
    named.preset_names = vec!["Alpha".into(), "Beta".into()];
    assert_eq!(
        group_labels(&named, "Presets > Load"),
        vec!["Alpha", "Beta"]
    );
    let named_menu = NativeMenuModel::new(named);
    assert!(matches!(
        named_menu
            .item_for_key("preset.load.Alpha")
            .map(|item| item.value),
        Some(NativeMenuValue::Action(NativeMenuAction::PlatformEffect(
            PlatformAction::PresetLoad(name)
        ))) if name == "Alpha"
    ));
}
