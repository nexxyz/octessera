use super::*;

mod interaction_driver;
mod play_fx_types;

use interaction_driver::*;

#[test]
pub(crate) fn behavior_selector_and_visible_params_are_usable() {
    let mut runner = runner();

    for behavior_id in ["keys", "looper", "none"] {
        select_behavior_via_menu_action(&mut runner, behavior_id);
        assert_eq!(runner.active_behavior().id(), behavior_id);
        assert_eq!(
            item_label_for_key(&runner.menu.root, "behaviorId"),
            Some(format!("Beh.: {behavior_id}"))
        );
        if behavior_id != "none" {
            edit_visible_params(
                &mut runner,
                &format!("layers.0.build.{behavior_id}"),
                behavior_param_is_safe,
            );
            assert_snapshot(grid_press(&mut runner, 2, 3));
            assert_snapshot(transport_step(&mut runner));
        }
    }
}

#[test]
pub(crate) fn link_scanning_params_and_scan_step_are_usable() {
    let mut runner = runner();

    edit_key_by_turns(&mut runner, "layers.0.link.scanMode", 1);
    assert_eq!(
        runner
            .menu
            .value_for_key("layers.0.link.scanMode")
            .as_deref(),
        Some("scanning")
    );
    assert!(runner
        .menu
        .value_for_key("layers.0.link.scanAxis")
        .is_some());
    assert!(runner
        .menu
        .value_for_key("layers.0.link.scanSections")
        .is_some());

    edit_visible_params(&mut runner, "layers.0.link", link_param_is_safe);
    assert_snapshot(grid_press(&mut runner, 1, 1));
    assert_snapshot(transport_step(&mut runner));
}

#[test]
pub(crate) fn sampler_slots_velocity_levels_browser_assignment_and_voice_types_are_usable() {
    let mut runner = runner();

    edit_key_by_turns(&mut runner, "instruments.0.type", 1);
    assert_eq!(
        runner.menu.value_for_key("instruments.0.type").as_deref(),
        Some("sampler")
    );
    assert!(runner
        .menu
        .value_for_key("instruments.0.sample.selectedSlot")
        .is_some());
    edit_visible_params(&mut runner, "instruments.0.sample", sample_param_is_safe);

    edit_key_to_value(&mut runner, "instruments.0.sample.selectedSlot", "2", 1);
    assert_eq!(
        runner
            .menu
            .value_for_key("instruments.0.sample.selectedSlot")
            .as_deref(),
        Some("2")
    );
    assert!(runner.menu.focus_item_key("sample.choose:0:1"));
    assert!(runner.menu.focus_item_key("sample.assign.0.1"));
    edit_key_to_value(&mut runner, "instruments.0.sample.selectedSlot", "8", 6);
    assert_eq!(
        runner
            .menu
            .value_for_key("instruments.0.sample.selectedSlot")
            .as_deref(),
        Some("8")
    );

    edit_key_by_turns(&mut runner, "instruments.0.sample.velocityLevelsEnabled", 1);
    assert!(runner
        .menu
        .number_for_key("instruments.0.sample.velocityLevels.high")
        .is_some());
    for key in [
        "instruments.0.sample.velocityLevels.high",
        "instruments.0.sample.velocityLevels.medium",
        "instruments.0.sample.velocityLevels.low",
    ] {
        edit_key_by_turns(&mut runner, key, 1);
    }

    pick_sample_for_selected_slot(&mut runner);
    assert_eq!(
        runner.instruments[0].sample_paths[7].as_deref(),
        Some("Drums/kick.wav")
    );
    assert!(runner.instruments[0].sample_paths[0].is_none());
    assign_selected_sample_and_use_tile(&mut runner);

    edit_key_to_value(&mut runner, "instruments.0.type", "synth", -1);
    assert!(runner
        .menu
        .number_for_key("instruments.0.synth.amp.gainPct")
        .is_some());
    edit_visible_params(&mut runner, "instruments.0.synth", synth_param_is_safe);

    edit_key_to_value(&mut runner, "instruments.0.type", "midi", 2);
    assert!(runner
        .menu
        .number_for_key("instruments.0.midi.channel")
        .is_some());
    edit_visible_params(&mut runner, "instruments.0.midi", midi_param_is_safe);
}

#[test]
pub(crate) fn fx_bus_and_global_slots_rematerialize_and_params_are_usable() {
    let mut runner = runner();

    edit_key_to_value(&mut runner, "mixer.buses.0.slot1.type", "delay", 2);
    assert_eq!(
        runner
            .menu
            .value_for_key("mixer.buses.0.slot1.type")
            .as_deref(),
        Some("delay")
    );
    assert!(runner
        .menu
        .number_for_key("mixer.buses.0.slot1.delay.feedback")
        .is_some());
    edit_visible_params(&mut runner, "mixer.buses.0.slot1.delay", fx_param_is_safe);

    edit_key_to_value(&mut runner, "mixer.buses.3.slot2.type", "tremolo", 1);
    assert_eq!(
        runner
            .menu
            .value_for_key("mixer.buses.3.slot2.type")
            .as_deref(),
        Some("tremolo")
    );
    edit_visible_params(&mut runner, "mixer.buses.3.slot2.tremolo", fx_param_is_safe);

    edit_key_to_value(&mut runner, "mixer.master.slots.0.type", "vinyl", 1);
    assert_eq!(
        runner
            .menu
            .value_for_key("mixer.master.slots.0.type")
            .as_deref(),
        Some("vinyl")
    );
    edit_visible_params(&mut runner, "mixer.master.slots.0.vinyl", fx_param_is_safe);

    edit_key_to_value(&mut runner, "mixer.master.slots.1.type", "compressor", 3);
    assert_eq!(
        runner
            .menu
            .value_for_key("mixer.master.slots.1.type")
            .as_deref(),
        Some("compressor")
    );
    edit_visible_params(
        &mut runner,
        "mixer.master.slots.1.compressor",
        fx_param_is_safe,
    );
}

#[test]
pub(crate) fn play_pages_fx_mapping_and_momentary_use_are_usable() {
    let mut runner = runner();

    for (key, mode) in [
        ("play.page.mix", "mix"),
        ("play.page.pan", "pan"),
        ("play.page.fx", "fx"),
        ("play.page.xy", "xy"),
    ] {
        assert!(runner.menu.focus_item_key(key), "missing {key}");
        assert_snapshot(press_main(&mut runner));
        assert_eq!(runner.active_play_mode.wire_name(), mode);
    }
    assert!(runner.menu.focus_item_key("play.page.fx"));
    let _ = press_main(&mut runner);
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Fx));
    edit_key_to_value(&mut runner, "play.fx.type", "stutter", 1);
    assert!(runner
        .menu
        .number_for_key("play.fx.stutter.rateHz")
        .is_some());
    edit_key_by_turns(&mut runner, "play.fx.target", 1);
    edit_visible_params(&mut runner, "play.fx.stutter", fx_param_is_safe);

    assert!(runner.menu.focus_item_key("play.fx.map"));
    let _ = press_main(&mut runner);
    assert!(runner.grid_assign == Some(GridAssign::PlayFx));
    assert_snapshot(grid_press(&mut runner, 2, 3));
    let _ = grid_release(&mut runner, 2, 3);
    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    device_input(&mut runner, json!({ "type": "button_a", "pressed": false }));
    let start = grid_press(&mut runner, 2, 3);
    assert!(contains_momentary_start(&start));
    let stop = grid_release(&mut runner, 2, 3);
    assert!(contains_momentary_stop(&stop));
}
