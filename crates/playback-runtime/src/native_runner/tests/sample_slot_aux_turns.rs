//! An Aux turn bound to a Sampler slot's Start or Loop turns that slot whichever slot the
//! Sampler shows, and its toast names the slot.

use super::tempo_modulation::set_menu_enum;
use super::*;
use crate::native_runner::toast::text::fitted_turn_toast;

#[test]
fn an_aux_turn_on_a_slot_start_or_loop_turns_that_slot_while_another_is_shown() {
    for (field, label) in [("startPct", "I1 S1 Start"), ("loop", "I1 S1 Loop")] {
        let key = format!("instruments.0.sample.slots.0.{field}");
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.instruments[0].kind = InstrumentType::Sampler;
        runner.rebuild_menu();
        assert!(runner.menu.focus_item_key(&key), "{key}");
        device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
        device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "aux1" }),
        );
        device_input(
            &mut runner,
            json!({ "type": "button_fn", "pressed": false }),
        );
        assert_eq!(runner.aux_key_label_with_target(&key), label);
        let mut offered = Vec::new();
        offered_bindings(
            &runner.menu.item_for_key("midiCc.0.target").unwrap(),
            &mut offered,
        );
        let picked = offered.iter().find(|binding| binding.key == key).unwrap();
        assert_eq!(picked.label.as_deref(), label.strip_prefix("I1 "));

        set_menu_enum(&mut runner, "instruments.0.sample.selectedSlot", "3");
        assert!(runner.menu.item_for_key(&key).is_none(), "{key}");
        let playback = |runner: &NativeRunner| {
            let slot = &runner.instruments[0].sample_playback[0];
            (slot.start_pct, slot.loop_mode)
        };
        let before = playback(&runner);
        let messages = device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
        );
        let toast = runner.display.toast.as_ref().unwrap().message.clone();
        let (_, value) = toast.rsplit_once(": ").unwrap();
        assert_eq!(toast, fitted_turn_toast(&format!("{label}: "), value));
        assert_ne!(playback(&runner), before, "{key}");
        let path = format!("sample.slots.0.{field}");
        let commands = messages
            .iter()
            .flat_map(|message| match message {
                RunnerMessage::AudioCommands { commands } => commands.clone(),
                _ => Vec::new(),
            })
            .collect::<Vec<_>>();
        assert!(
            commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetVoiceParam { param, .. } if *param == voice_param(&path)
            )),
            "{key} goes live to the bank: {commands:?}"
        );
        assert_eq!(runner.instruments[0].selected_sample_slot, 2);
        assert!(runner.aux_gauge(&key).is_some(), "{key}");
    }
}
