use super::*;
use crate::native_menu::{NativeMenuItem, NativeMenuValue};

fn bind_to_aux1(runner: &mut NativeRunner, key: &str) {
    assert!(runner.menu.focus_item_key(key), "{key}");
    device_input(runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    device_input(runner, json!({ "type": "button_fn", "pressed": false }));
    assert_eq!(
        runner.aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.turn_key.as_deref()),
        Some(key)
    );
}

fn turn_aux1(runner: &mut NativeRunner, delta: i8) {
    device_input(
        runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": delta }),
    );
}

#[test]
fn an_aux_turn_sets_a_bool_by_its_direction() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    bind_to_aux1(&mut runner, "layers.0.link.notePreview");

    for (delta, on) in [(1, true), (1, true), (-1, false), (-1, false), (1, true)] {
        let was = runner.layers[0].link.note_preview;
        runner.mark_config_clean();
        turn_aux1(&mut runner, delta);
        assert_eq!(runner.layers[0].link.note_preview, on, "turn {delta}");
        assert_eq!(runner.config_dirty, was != on, "turn {delta}");
    }
}

#[test]
fn an_aux_turn_on_a_behavior_enum_stops_at_its_ends() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[2].behavior_id = "brain".into();
    let key = "layers.2.algorithmStep";
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some(key.into()),
        press_action: None,
    });
    let selected = |runner: &NativeRunner| match runner.generated_behavior_target_item(key) {
        Some(NativeMenuItem {
            value: NativeMenuValue::Enum { options, selected },
            ..
        }) => (selected, options.len()),
        _ => panic!("{key} is not an enum"),
    };

    let (_, len) = selected(&runner);
    for _ in 0..len {
        turn_aux1(&mut runner, 1);
    }
    assert_eq!(selected(&runner), (len - 1, len));
    runner.mark_config_clean();
    turn_aux1(&mut runner, 1);
    assert_eq!(selected(&runner), (len - 1, len));
    assert!(!runner.config_dirty, "a turn held at the end edits nothing");
    for _ in 0..len {
        turn_aux1(&mut runner, -1);
    }
    assert_eq!(selected(&runner), (0, len));
}
