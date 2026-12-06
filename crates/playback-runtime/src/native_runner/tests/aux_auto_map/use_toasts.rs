use super::*;
use crate::native_menu::format_values::format_display_value;
use crate::native_menu::PlatformAction;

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
        format!("B1 Mix: {}", bus_mix_value(&runner))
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
        format!("B1 Mix: {}", bus_mix_value(&runner))
    );
}

#[test]
fn an_aux_click_toast_names_its_action_not_the_encoder() {
    let mut runner = bus_mix_runner();
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux2" }),
    );
    assert_eq!(toast(&runner), "MIDI Panic");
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
    assert_eq!(toast(&runner), "Trn-2: Bound B1 Mix");
}
