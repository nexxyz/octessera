use super::*;
use realtime_engine::synth::{normalize_audio_config, normalize_instrument_slot_config};

fn open_page(runner: &mut NativeRunner, row: usize, mode: &str) {
    let _ = device_input(runner, json!({ "type": "button_fn", "pressed": true }));
    grid_tap(runner, GRID_WIDTH - 1, row);
    let _ = device_input(runner, json!({ "type": "button_fn", "pressed": false }));
    assert_eq!(runner.active_play_mode.wire_name(), mode);
}

#[test]
fn mix_and_pan_presses_edit_their_menu_rows() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    open_page(&mut runner, 0, "mix");
    grid_tap(&mut runner, 2, 3);
    assert_eq!(runner.instruments[2].volume, 43);
    assert_eq!(
        runner.menu.number_for_key("instruments.2.mixer.volume"),
        Some(43)
    );

    open_page(&mut runner, 1, "pan");
    grid_tap(&mut runner, 0, 1);
    assert_eq!(runner.instruments[1].pan_pos, 0);
    assert_eq!(
        runner.menu.number_for_key("instruments.1.mixer.pan"),
        Some(0)
    );
}

#[test]
fn pan_on_a_bus_routed_instrument_edits_the_bus_row_and_keeps_its_own_pan() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let own_pan = runner.instruments[3].pan_pos;
    assert_ne!(own_pan, 32);
    assert!(runner
        .menu
        .set_enum_value_for_key("instruments.3.mixer.route", "fx_bus_2"));
    runner
        .apply_or_schedule_menu_key("instruments.3.mixer.route")
        .unwrap();
    open_page(&mut runner, 1, "pan");
    grid_tap(&mut runner, 7, 3);
    assert_eq!(runner.fx_buses[1].pan_pos, 32);
    assert_eq!(runner.menu.number_for_key("mixer.buses.1.pan"), Some(32));
    assert_eq!(runner.instruments[3].pan_pos, own_pan);

    runner.instruments[3].pan_pos = 3;
    runner.fx_buses[1].pan_pos = 28;
    let audio = normalize_audio_config(&runner.audio_snapshot_payload()).unwrap();
    let slot = normalize_instrument_slot_config(&runner.instrument_audio_config(3).unwrap());
    assert_eq!(
        (
            audio.instruments[3].slot.mixer.as_ref().unwrap().pan_pos,
            slot.unwrap().slot.mixer.unwrap().pan_pos,
            audio.mixer.unwrap().buses[1].pan_pos,
        ),
        (3, 3, 28)
    );
}

#[test]
fn mix_press_under_xy_modulation_moves_the_base_it_returns_to() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].volume = 30;
    runner.xy.touch = NativeXyTouch {
        x: 0.5,
        y: 0.5,
        display_x: 0.5,
        display_y: 0.5,
        active: true,
    };
    runner.xy.x_binding = Some(number_binding(
        "instruments.0.mixer.volume",
        "Volume",
        0.0,
        100.0,
        1.0,
    ));
    runner.refresh_xy_runtime_sources();
    runner.process_modulation_step(false).unwrap();
    open_page(&mut runner, 0, "mix");

    grid_tap(&mut runner, 0, 5);
    runner.set_param_binding_target("xy:x", None);

    assert_eq!(runner.instruments[0].volume, 71);
    assert_eq!(
        runner.menu.number_for_key("instruments.0.mixer.volume"),
        Some(71)
    );
}

#[test]
fn the_pan_row_ends_read_l16_and_r16() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner.menu.focus_item_key("instruments.0.mixer.pan"));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let value_after = |runner: &mut NativeRunner, delta: i32| {
        let _ = device_input(
            runner,
            json!({ "type": "encoder_turn", "id": "main", "delta": delta }),
        );
        let snapshot = runner.menu.snapshot();
        snapshot.rows[snapshot.selected_row.unwrap()]
            .as_ref()
            .unwrap()
            .value
            .clone()
    };

    assert_eq!(value_after(&mut runner, -40), "L16");
    assert_ne!(value_after(&mut runner, 1), "L16");
    assert_eq!(value_after(&mut runner, 40), "R16");
    assert_ne!(value_after(&mut runner, -1), "R16");
}

/// An Aux mapped to a slot's Pan keeps its binding while the slot plays through a bus; a turn
/// changes nothing and says the row is not active, as the bus takes the slot in mono.
#[test]
fn an_aux_on_a_bused_slots_pan_keeps_its_binding_and_changes_nothing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner
        .menu
        .set_enum_value_for_key("instruments.3.mixer.route", "fx_bus_2"));
    runner
        .apply_or_schedule_menu_key("instruments.3.mixer.route")
        .unwrap();
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("instruments.3.mixer.pan".into()),
        press_action: None,
    });
    runner.rebuild_menu();
    let _ = runner.messages_with_snapshot().unwrap();
    let (bus_pan, own_pan) = (runner.fx_buses[1].pan_pos, runner.instruments[3].pan_pos);
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 3 }),
    );
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("I4 pan not active")
    );
    assert_eq!(
        runner.aux_bindings[0].as_ref().unwrap().turn_key.as_deref(),
        Some("instruments.3.mixer.pan")
    );
    assert_eq!(
        (runner.fx_buses[1].pan_pos, runner.instruments[3].pan_pos),
        (bus_pan, own_pan)
    );
}
