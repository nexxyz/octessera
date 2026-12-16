use super::*;
use crate::native_menu::format_values::format_display_value;
use crate::native_menu::PlatformAction;
use crate::native_runner::toast::text::fitted_turn_toast;
use crate::oled_frame::OledAuxCap;

const BUS_MIX: &str = "mixer.buses.0.slot2.params.mixPct";

fn board_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    runner
}

fn bus_mix_runner() -> NativeRunner {
    let mut runner = board_runner();
    let binding = Some(NativeAuxBinding {
        turn_key: Some(BUS_MIX.into()),
        press_action: Some(NativeMenuAction::PlatformEffect(PlatformAction::MidiPanic)),
    });
    runner.aux_bindings[1] = binding.clone();
    runner.shift_aux_bindings[1] = binding;
    runner
}

fn toast(runner: &NativeRunner) -> String {
    runner.display.toast.as_ref().unwrap().message.clone()
}

fn bus_mix_value(runner: &NativeRunner) -> String {
    let value = runner.menu.number_for_key(BUS_MIX).unwrap();
    format_display_value(Some(BUS_MIX), value.to_string())
}

#[test]
fn an_aux_turn_toast_names_its_target_and_value_not_the_encoder() {
    let mut runner = bus_mix_runner();
    let before = bus_mix_value(&runner);
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux2", "delta": 1 }),
    );
    assert_ne!(bus_mix_value(&runner), before);
    assert_eq!(
        toast(&runner),
        format!("B1 Rvb Mix: {}", bus_mix_value(&runner))
    );
}

#[test]
fn a_shifted_aux_turn_toast_names_its_target_without_the_bank() {
    let mut runner = bus_mix_runner();
    runner.display.ui.shift_held = true;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux2", "delta": 1 }),
    );
    assert_eq!(
        toast(&runner),
        format!("B1 Rvb Mix: {}", bus_mix_value(&runner))
    );
}

#[test]
fn an_aux_click_toast_names_its_action_not_the_encoder() {
    let mut runner = bus_mix_runner();
    runner.aux_bindings[1].as_mut().unwrap().press_action =
        Some(NativeMenuAction::ResetLayerBehavior { layer_index: 0 });
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux2" }),
    );
    assert_eq!(toast(&runner), "L1 Reset");
}

#[test]
fn an_aux_rename_apply_without_a_picked_preset_writes_no_preset() {
    let mut runner = board_runner();
    runner.patch_store.preset_names = vec!["Other".into()];
    runner.patch_store.preset_draft_name = "Other".into();
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: None,
        press_action: Some(NativeMenuAction::PlatformEffect(
            PlatformAction::PresetRenameApply,
        )),
    });
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );
    assert!(runner.display.confirm_dialog.is_none());
    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects } if effects.iter().any(|effect| matches!(
            effect,
            RuntimePlatformEffect::StoreSavePreset { .. }
                | RuntimePlatformEffect::StoreRenamePreset { .. }
        ))
    )));
    assert_eq!(toast(&runner), "No preset picked");
}

#[test]
fn binding_an_aux_turn_toasts_the_encoder_and_its_full_target() {
    let mut runner = board_runner();
    assert!(runner.menu.focus_item_key(BUS_MIX));
    runner.display.ui.fn_held = true;
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux2" }),
    );
    assert_eq!(toast(&runner), "Trn-2: Bound B1 Rvb Mix");
}

#[test]
fn an_fx_target_names_its_slot_by_short_effect_or_by_number() {
    let mut payload = crate::pi_default_config();
    for slot in ["slot1", "slot3"] {
        payload["runtimeConfig"]["mixer"]["buses"][3][slot] =
            json!({ "type": "delay", "params": {} });
    }
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    for (key, label) in [
        ("mixer.buses.0.slot1.params.mixPct", "B1 Dly Mix"),
        ("mixer.buses.2.slot1.params.mixPct", "B3 Dly Mix"),
        ("mixer.buses.0.slot1.params.timeMs", "B1 Dly Time"),
        ("mixer.buses.3.slot2.type", "B4 S2 Type"),
        ("mixer.buses.0.slot2.type", "B1 S2 Type"),
        ("instruments.0.synth.filter.cutoffHz", "I1 Cutoff"),
    ] {
        assert_eq!(runner.aux_key_label_with_target(key), label, "{key}");
    }
    for (key, name) in [
        ("mixer.buses.3.slot1.params.mixPct", "Dly1"),
        ("mixer.buses.3.slot3.params.mixPct", "Dly3"),
        ("mixer.buses.3.slot2.params.mixPct", "S2"),
        ("mixer.master.slots.0.params.thresholdDb", "Cmp"),
        ("mixer.buses.3.pan", ""),
    ] {
        assert_eq!(
            runner.aux_fx_slot_name(key).unwrap_or_default(),
            name,
            "{key}"
        );
    }
}

#[test]
fn a_stale_fx_turn_names_the_slot_by_number_not_the_effect_it_lacks() {
    let mut runner = board_runner();
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("mixer.buses.0.slot1.type".into()),
        press_action: None,
    });
    runner.aux_bindings[1] = Some(NativeAuxBinding {
        turn_key: Some("mixer.buses.0.slot1.params.timeNote".into()),
        press_action: None,
    });
    for aux in ["aux1", "aux2"] {
        runner.display.aux_turn_toast_cooldown_until = None;
        device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "id": aux, "delta": 1 }),
        );
    }
    assert_eq!(runner.fx_buses[0].slots[0].fx_type, "vibrato");
    let message = toast(&runner);
    assert!(
        message.starts_with("B1 S1 ") && message.ends_with(" not active"),
        "{message}"
    );
}

#[test]
fn an_fx_slot_type_turn_names_the_slot_by_number_while_its_effect_changes() {
    let mut runner = board_runner();
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("mixer.buses.0.slot2.type".into()),
        press_action: None,
    });
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    let value = runner
        .menu
        .value_for_key("mixer.buses.0.slot2.type")
        .unwrap();
    assert_ne!(value, "reverb");
    assert_eq!(
        toast(&runner),
        format!(
            "B1 S2 Typ: {}",
            format_display_value(Some("mixer.buses.0.slot2.type"), value)
        )
    );
}

#[test]
fn a_short_fx_turn_toast_fits_the_oled_whole() {
    let mut runner = bus_mix_runner();
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux2", "delta": 1 }),
    );
    let message = toast(&runner);
    assert!(message.chars().count() <= crate::oled_frame::TOAST_RECT.columns());
    assert_eq!(runner.snapshot().unwrap()["display"]["toast"], message);
}

#[test]
fn the_aux_map_popup_shows_a_turned_target_as_its_toast_did() {
    let mut runner = board_runner();
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("mixer.buses.0.slot2.type".into()),
        press_action: None,
    });
    runner.aux_bindings[1] = Some(NativeAuxBinding {
        turn_key: Some(BUS_MIX.into()),
        press_action: None,
    });
    let mut toasts = Vec::new();
    for aux in ["aux1", "aux2"] {
        runner.display.aux_turn_toast_cooldown_until = None;
        device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "id": aux, "delta": 1 }),
        );
        toasts.push(toast(&runner));
    }
    runner.skip_startup_splash();
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    let popup = runner.display.help_popup.as_ref().unwrap();
    for (encoder, shown) in [1, 2].into_iter().zip(&toasts) {
        let at = popup
            .caps
            .iter()
            .position(|cap| {
                *cap == Some(OledAuxCap {
                    encoder,
                    shift: false,
                })
            })
            .unwrap();
        let target = popup.lines[at..]
            .iter()
            .take_while(|line| !line.starts_with("Clk "))
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        let (head, value) = target
            .strip_prefix("Trn ")
            .unwrap()
            .rsplit_once(": ")
            .unwrap();
        assert_eq!(
            fitted_turn_toast(&format!("{head}: "), value),
            *shown,
            "Aux {encoder}"
        );
    }
}

#[test]
fn a_long_turn_toast_shows_the_footer_hints_short_form_with_its_whole_value() {
    let mut runner = board_runner();
    let from = "layers.0.link.y.filterCutoff.from";
    assert!(runner
        .menu
        .set_bool_value_for_key("layers.0.link.y.filterCutoff.enabled", true));
    runner
        .apply_or_schedule_menu_key("layers.0.link.y.filterCutoff.enabled")
        .unwrap();
    runner.aux_bindings[1] = Some(NativeAuxBinding {
        turn_key: Some(from.into()),
        press_action: None,
    });
    assert_eq!(runner.aux_key_label_with_target(from), "L1 Y Cutoff From");
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux2", "delta": 1 }),
    );
    let message = toast(&runner);
    assert!(message.starts_with("L1 Y Ctff Frm: "), "{message}");
    assert!(
        message.chars().count() <= crate::oled_frame::TOAST_RECT.columns(),
        "{message}"
    );
    assert_eq!(runner.snapshot().unwrap()["display"]["toast"], message);
}

#[test]
fn repeated_turns_keep_the_short_head_their_toast_shows() {
    let mut runner = board_runner();
    let head = "L1 Y Cutoff From: ".to_string();
    runner.show_or_queue_aux_turn_toast(head.clone(), "64".into());
    assert_eq!(toast(&runner), "L1 Y Ctff Frm: 64");
    runner.show_or_queue_aux_turn_toast(head.clone(), "5".into());
    assert_eq!(toast(&runner), "L1 Y Ctff Frm: 5");
    runner.show_or_queue_aux_turn_toast(head, "127".into());
    assert_eq!(toast(&runner), "L1 Y Ctff Frm: 127");
}
