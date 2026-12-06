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
        format!("B1 Reverb Mix: {}", bus_mix_value(&runner))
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
        format!("B1 Reverb Mix: {}", bus_mix_value(&runner))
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
    assert_eq!(toast(&runner), "Trn-2: Bound B1 Reverb Mix");
}

#[test]
fn an_fx_target_names_its_slot_by_effect_or_by_number_while_empty() {
    let runner = board_runner();
    for (key, label) in [
        ("mixer.buses.0.slot1.params.mixPct", "B1 Delay Mix"),
        ("mixer.buses.2.slot1.params.mixPct", "B3 Delay Mix"),
        ("mixer.buses.3.slot2.type", "B4 Slot 2 Type"),
        ("instruments.0.synth.filter.cutoffHz", "I1 Cutoff"),
    ] {
        assert_eq!(runner.aux_key_label_with_target(key), label, "{key}");
    }
}

#[test]
fn a_long_fx_turn_toast_shows_its_value_at_once_on_the_oled() {
    let mut runner = bus_mix_runner();
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux2", "delta": 1 }),
    );
    let message = toast(&runner);
    let width = crate::oled_frame::TOAST_RECT.columns();
    assert!(message.chars().count() > width, "{message}");
    let shown = runner.snapshot().unwrap()["display"]["toast"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(shown.chars().count(), width);
    assert!(
        shown.starts_with("..") && message.ends_with(&shown[2..]),
        "{shown}"
    );
}
