use super::*;

#[test]
pub(crate) fn shift_grid_param_mod_mapping_cycles_slots() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let binding = number_binding("instruments.0.mixer.volume", "Volume", 0, 100, 1);

    assert!(runner.apply_param_mod_mapping(0, 0, binding.clone()));
    assert_eq!(
        runner.layers[0].param_mods.slots(ModulationAxis::X)[0]
            .as_ref()
            .unwrap()
            .key,
        binding.key
    );
    assert_eq!(
        runner.layers[0].param_mods.slots(ModulationAxis::Y)[0]
            .as_ref()
            .unwrap()
            .key,
        binding.key
    );
    assert!(
        !runner.layers[0].param_mods.slots(ModulationAxis::X)[0]
            .as_ref()
            .unwrap()
            .invert
    );
    assert!(runner.config_dirty);

    assert!(runner.apply_param_mod_mapping(0, 0, binding.clone()));
    assert!(
        runner.layers[0].param_mods.slots(ModulationAxis::X)[0]
            .as_ref()
            .unwrap()
            .invert
    );
    assert!(
        runner.layers[0].param_mods.slots(ModulationAxis::Y)[0]
            .as_ref()
            .unwrap()
            .invert
    );

    assert!(runner.apply_param_mod_mapping(0, 0, binding.clone()));
    assert!(runner.layers[0].param_mods.slots(ModulationAxis::X)[0].is_none());
    assert!(runner.layers[0].param_mods.slots(ModulationAxis::Y)[0].is_none());

    assert!(runner.apply_param_mod_mapping(2, 1, binding.clone()));
    assert_eq!(
        runner.layers[0].param_mods.slots(ModulationAxis::X)[1]
            .as_ref()
            .unwrap()
            .key,
        binding.key
    );
    assert!(runner.layers[0].param_mods.slots(ModulationAxis::Y)[1].is_none());

    assert!(runner.apply_param_mod_mapping(1, 4, binding.clone()));
    assert_eq!(
        runner.layers[0].param_mods.slots(ModulationAxis::Y)[1]
            .as_ref()
            .unwrap()
            .key,
        binding.key
    );

    assert!(runner.apply_param_mod_mapping(1, 1, binding));
    assert!(
        runner.layers[0].param_mods.slots(ModulationAxis::X)[1]
            .as_ref()
            .unwrap()
            .invert
    );
    assert!(
        runner.layers[0].param_mods.slots(ModulationAxis::Y)[1]
            .as_ref()
            .unwrap()
            .invert
    );
}

#[test]
pub(crate) fn shift_grid_param_mod_overlay_marks_lanes_and_combined_tiles() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let binding = number_binding("instruments.0.mixer.volume", "Volume", 0, 100, 1);
    let mut inverted = binding.clone();
    inverted.invert = true;
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(binding);
    runner.layers[0].param_mods.slots_mut(ModulationAxis::Y)[1] = Some(inverted);

    runner.menu.turn(2);
    runner.menu.press();
    runner.menu.press();
    runner.menu.turn(6);
    runner.menu.press();
    runner.menu.turn(1);
    runner.display.ui.shift_held = true;

    let snapshot = runner.snapshot().unwrap();
    let tiles = led_tiles(&snapshot);

    assert_eq!(
        tiles[display_index(3, 0)],
        led_rgb(platform_core::palette::GREEN)
    );
    assert_eq!(
        tiles[display_index(1, 3)],
        led_rgb(platform_core::palette::MAGENTA)
    );
    assert_eq!(
        tiles[display_index(3, 1)],
        led_rgb(dim_rgb(platform_core::palette::GRAY, 8))
    );
    assert_eq!(
        tiles[display_index(0, 0)],
        led_rgb(platform_core::palette::WHITE)
    );
    assert_eq!(
        tiles[display_index(1, 1)],
        json!({ "r": 255, "g": 255, "b": 255 })
    );
}

#[test]
pub(crate) fn a_menu_edit_keeps_the_key_until_the_layer_axis_moves() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(number_binding(
        "instruments.0.mixer.volume",
        "Volume",
        0,
        100,
        1,
    ));
    let tap = |runner: &mut NativeRunner, x: usize, y: usize| {
        grid_tap(runner, x, y);
        runner.instruments[0].volume
    };
    assert_eq!(tap(&mut runner, 7, 3), 100);

    assert!(runner
        .menu
        .set_number_value_for_key("instruments.0.mixer.volume", 40));
    runner
        .apply_or_schedule_menu_key("instruments.0.mixer.volume")
        .unwrap();
    assert_eq!(tap(&mut runner, 7, 5), 40, "same column: the edit plays");
    assert_eq!(
        tap(&mut runner, 0, 5),
        0,
        "another column takes the key back"
    );
}
