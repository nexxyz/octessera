use super::audio_restart_persistence::{back, enter_edit, turn};
use super::in_place_menu_rows::runner_with_instrument;
use super::*;

fn bind_aux1_turn(runner: &mut NativeRunner, key: &str) {
    assert!(runner.menu.focus_item_key(key), "{key}");
    held(runner, "button_fn", |runner| {
        device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    });
    assert_eq!(
        runner.aux_bindings[0].as_ref().unwrap().turn_key.as_deref(),
        Some(key)
    );
}

fn turn_aux1(runner: &mut NativeRunner, delta: i32) {
    device_input(
        runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": delta }),
    );
}

fn runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner
}

#[test]
fn an_aux_turn_on_a_structural_key_leaves_the_cursor_and_its_edit_on_another_page() {
    for key in [
        "instruments.0.type",
        "instruments.0.mixer.route",
        "instruments.0.noteBehavior",
        "play.fx.type",
        "instruments.0.sample.selectedSlot",
    ] {
        let mut runner = runner_with_instrument("sampler");
        runner.skip_startup_splash();
        bind_aux1_turn(&mut runner, key);
        let before = runner.menu.value_for_key(key);
        enter_edit(&mut runner, "algorithmStep");
        let page = runner.menu.current_group_path();
        turn_aux1(&mut runner, 1);
        assert_ne!(runner.menu.value_for_key(key), before, "{key}");
        assert_eq!(runner.menu.current_group_path(), page, "{key}");
        assert_eq!(runner.menu.current_key(), Some("algorithmStep"), "{key}");
        assert!(runner.menu.state.editing, "{key}");
        let bound = runner.menu.value_for_key(key);
        turn(&mut runner, 1);
        assert_eq!(runner.menu.value_for_key(key), bound, "{key}");
    }
}

#[test]
fn an_aux_turn_on_an_instrument_type_keeps_the_cursor_on_its_row_of_that_instrument() {
    let mut runner = runner();
    bind_aux1_turn(&mut runner, "instruments.0.type");
    assert!(runner.menu.focus_item_key("instruments.0.noteBehavior"));
    turn_aux1(&mut runner, 1);
    assert_eq!(
        runner.menu.current_key(),
        Some("instruments.0.noteBehavior")
    );
}

#[test]
fn a_local_instrument_type_edit_stays_on_type_in_edit_mode() {
    let mut runner = runner();
    enter_edit(&mut runner, "instruments.0.type");
    let before = runner.menu.value_for_key("instruments.0.type");
    turn(&mut runner, 1);
    assert_ne!(runner.menu.value_for_key("instruments.0.type"), before);
    assert_eq!(runner.menu.current_key(), Some("instruments.0.type"));
    assert!(runner.menu.state.editing);
}

#[test]
fn an_aux_turn_that_removes_the_open_group_closes_it_onto_the_instrument_page() {
    let mut runner = runner();
    bind_aux1_turn(&mut runner, "instruments.0.type");
    enter_edit(&mut runner, "instruments.0.synth.filter.cutoffHz");
    let page = runner.menu.current_group_path();
    while runner.instruments[0].kind != InstrumentType::Midi {
        turn_aux1(&mut runner, 1);
    }
    assert!(runner
        .menu
        .item_for_key("instruments.0.synth.filter.cutoffHz")
        .is_none());
    assert!(!runner.menu.state.editing);
    assert_ne!(runner.menu.current_group_path(), page);
    assert_eq!(
        runner.menu.current_group_path(),
        "Menu > Shape > Instrument 1"
    );
    assert_eq!(runner.menu.current_label(), Some("MIDI Inst."));
    back(&mut runner);
    assert_eq!(runner.menu.current_group_path(), "Menu > Shape");
}

#[test]
fn an_aux_turn_on_sections_keeps_the_cursor_on_the_row_below_mapping() {
    let mut runner = runner();
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.rebuild_menu();
    let mapping = "layers.0.link.scanMapping";
    bind_aux1_turn(&mut runner, "layers.0.link.scanSections");
    enter_edit(&mut runner, "layers.0.link.scanLanes");
    for (delta, shown) in [(1, true), (-1, false)] {
        turn_aux1(&mut runner, delta);
        assert_eq!(runner.menu.item_for_key(mapping).is_some(), shown);
        assert_eq!(runner.menu.current_key(), Some("layers.0.link.scanLanes"));
        assert!(runner.menu.state.editing);
    }
}

#[test]
fn an_aux_type_change_inside_a_voice_group_the_new_type_lacks_closes_it() {
    let mut runner = runner_with_instrument("pluck");
    runner.skip_startup_splash();
    bind_aux1_turn(&mut runner, "instruments.0.type");
    let preset = &crate::instrument_presets::instrument_presets("pluck")[0].id;
    assert!(runner
        .menu
        .focus_item_key(&format!("pluck.preset.0.{preset}")));
    turn_aux1(&mut runner, -1);
    assert_eq!(runner.instruments[0].kind, InstrumentType::Fm);
    assert_eq!(
        runner.menu.current_group_path(),
        "Menu > Shape > Instrument 1"
    );
    assert_eq!(runner.menu.current_label(), Some("FM"));
}

#[test]
fn an_aux_sample_slot_change_moves_an_edit_row_to_the_new_slot() {
    let mut runner = runner_with_instrument("sampler");
    runner.skip_startup_splash();
    bind_aux1_turn(&mut runner, "instruments.0.sample.selectedSlot");
    enter_edit(&mut runner, "instruments.0.sample.slots.0.startPct");
    turn_aux1(&mut runner, 1);
    assert_eq!(
        runner.menu.current_key(),
        Some("instruments.0.sample.slots.1.startPct")
    );
    assert!(runner.menu.state.editing);
}

#[test]
fn a_cc_in_type_change_leaves_the_cursor_and_its_edit_on_its_row() {
    let start = || {
        let mut runner = runner();
        runner.test_set_midi_enabled(true);
        super::in_place_menu_actions::press_key(&mut runner, "midiCc.0.target.instruments.0.type");
        runner
    };
    let to_sampler = |runner: &mut NativeRunner| {
        runner
            .send(
                crate::MidiControlChange::parse(&[0xB0, 1, 40])
                    .unwrap()
                    .into(),
            )
            .unwrap();
        runner.catch_up_menu();
        assert_eq!(runner.instruments[0].kind, InstrumentType::Sampler);
    };
    let mut runner = start();
    enter_edit(&mut runner, "algorithmStep");
    to_sampler(&mut runner);
    assert_eq!(runner.menu.current_key(), Some("algorithmStep"));
    assert!(runner.menu.state.editing);

    let mut runner = start();
    assert!(runner
        .menu
        .focus_item_key("instruments.0.synth.osc1.levelPct"));
    back(&mut runner);
    assert_eq!(runner.menu.current_label(), Some("Osc 1"));
    to_sampler(&mut runner);
    assert_eq!(
        runner.menu.current_group_path(),
        "Menu > Shape > Instrument 1"
    );
    assert_eq!(runner.menu.current_label(), Some("Signal"));
}

#[test]
fn an_aux_type_change_keeps_an_edit_on_a_row_the_new_type_moves() {
    let mut runner = runner();
    let name = "instruments.0.autoName";
    bind_aux1_turn(&mut runner, "instruments.0.type");
    enter_edit(&mut runner, name);
    let synth_place = runner.menu.state.cursor;
    while runner.instruments[0].kind != InstrumentType::Drum {
        turn_aux1(&mut runner, 1);
    }
    assert_ne!(runner.menu.state.cursor, synth_place);
    assert_eq!(runner.menu.current_key(), Some(name));
    assert!(runner.menu.state.editing);
}

#[test]
fn a_faders_press_on_a_route_leaves_the_menu_where_it_is() {
    let mut runner = runner();
    let route = "instruments.0.mixer.route";
    super::in_place_menu_actions::press_key(&mut runner, &format!("play.faders.0.target.{route}"));
    held(&mut runner, "button_fn", |runner| {
        grid_tap(runner, GRID_WIDTH - 1, 5)
    });
    let page = runner.menu.current_group_path();
    let row = runner.menu.current_key().map(str::to_owned);
    let before = runner.menu.value_for_key(route);
    grid_tap(&mut runner, 0, 7);
    assert_ne!(runner.menu.value_for_key(route), before);
    assert_eq!(runner.menu.current_group_path(), page);
    assert_eq!(runner.menu.current_key(), row.as_deref());
}

#[test]
fn a_cc_in_bus_slot_type_change_shows_the_new_type_rows_and_keeps_the_cursor() {
    use super::in_place_menu_rows::assert_matches_fresh_build;
    let slot_type = "mixer.buses.0.slot1.type";
    let mut runner = runner();
    runner.test_set_midi_enabled(true);
    super::in_place_menu_actions::press_key(&mut runner, &format!("midiCc.0.target.{slot_type}"));
    let options = runner.midi_cc_mappings[0]
        .target
        .as_ref()
        .unwrap()
        .options
        .clone();
    let cc_for = |fx: &str| {
        let index = options.iter().position(|option| option == fx).unwrap();
        u8::try_from(index * 127 / (options.len() - 1)).unwrap()
    };
    let send = |runner: &mut NativeRunner, value: u8| {
        let change = crate::MidiControlChange::parse(&[0xB0, 1, value]).unwrap();
        runner.send(change.into()).unwrap();
        runner.catch_up_menu();
    };
    send(&mut runner, cc_for("delay"));
    assert_eq!(runner.fx_buses[0].slot(0).unwrap().0, "delay");
    assert!(runner.menu.focus_item_key(slot_type));
    let rebuilds = runner.menu.rebuild_count;
    send(&mut runner, cc_for("reverb"));
    assert_eq!(runner.fx_buses[0].slot(0).unwrap().0, "reverb");
    assert_matches_fresh_build(&runner, rebuilds);
    assert_eq!(runner.menu.current_key(), Some(slot_type));
    assert!(runner.menu.current_group_path().ends_with("Reverb"));
}

#[test]
fn a_cc_in_note_mode_route_or_play_fx_type_change_shows_the_new_rows_in_place() {
    use super::in_place_menu_rows::assert_matches_fresh_build;
    for (target, row) in [
        ("play.fx.type", "play.fx.target"),
        ("instruments.0.noteBehavior", "instruments.0.mixer.volume"),
        ("instruments.0.mixer.route", "instruments.0.mixer.volume"),
    ] {
        let mut runner = runner();
        runner.test_set_midi_enabled(true);
        super::in_place_menu_actions::press_key(&mut runner, &format!("midiCc.0.target.{target}"));
        enter_edit(&mut runner, row);
        let rebuilds = runner.menu.rebuild_count;
        let mut seen = vec![runner.menu.value_for_key(target)];
        for value in [127, 0] {
            let change = crate::MidiControlChange::parse(&[0xB0, 1, value]).unwrap();
            runner.send(change.into()).unwrap();
            runner.catch_up_menu();
            assert_matches_fresh_build(&runner, rebuilds);
            assert_eq!(runner.menu.current_key(), Some(row), "{target}");
            assert!(runner.menu.state.editing, "{target}");
            seen.push(runner.menu.value_for_key(target));
        }
        seen.dedup();
        assert!(seen.len() >= 2, "{target}: {seen:?}");
    }
}

/// The instrument rows a CC In change of a Sample Slot, Vel Levels or MIDI channel shows match
/// a fresh build; the edit stays on its row, on the new slot's row for a Sample Slot.
#[test]
fn a_cc_in_sampler_or_midi_channel_change_shows_the_new_rows_in_place() {
    use super::in_place_menu_rows::assert_matches_fresh_build;
    for (kind, target, value, row, lands_on) in [
        (
            "sampler",
            "sample.selectedSlot",
            18,
            "sample.slots.0.startPct",
            "sample.slots.1.startPct",
        ),
        (
            "sampler",
            "sample.velocityLevelsEnabled",
            0,
            "mixer.volume",
            "mixer.volume",
        ),
        ("midi", "midi.channel", 127, "midi.channel", "midi.channel"),
    ] {
        let mut runner = runner_with_instrument(kind);
        runner.skip_startup_splash();
        runner.test_set_midi_enabled(true);
        let target = format!("instruments.0.{target}");
        super::in_place_menu_actions::press_key(&mut runner, &format!("midiCc.0.target.{target}"));
        enter_edit(&mut runner, &format!("instruments.0.{row}"));
        let rebuilds = runner.menu.rebuild_count;
        let before = runner.config_payload();
        let change = crate::MidiControlChange::parse(&[0xB0, 1, value]).unwrap();
        runner.send(change.into()).unwrap();
        runner.catch_up_menu();
        assert_ne!(runner.config_payload(), before, "{target}");
        assert_matches_fresh_build(&runner, rebuilds);
        let lands_on = format!("instruments.0.{lands_on}");
        assert_eq!(runner.menu.current_key(), Some(lands_on.as_str()));
        assert!(runner.menu.state.editing, "{target}");
    }
}
