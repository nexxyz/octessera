use super::in_place_menu_actions::press_key;
use super::*;
use crate::native_menu::{FactoryLoadKind, PlatformAction};
use crate::native_runner::led_color::LedColor;

const VELOCITY: &str = "instruments.0.velocityScalePct";

fn grid_release(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }))
}

fn toast(runner: &NativeRunner) -> String {
    runner.display.toast.as_ref().unwrap().message.clone()
}

fn velocity(runner: &NativeRunner) -> u16 {
    runner.instruments[0].velocity_shape.scale_pct
}

fn high_prob(runner: &NativeRunner) -> u8 {
    runner.layers[0].link.trigger_probability_high_pct
}

/// Opens the Faders page the hardware way: Fn + the right column's row 5.
fn open_faders(runner: &mut NativeRunner) {
    held(runner, "button_fn", |runner| {
        grid_tap(runner, GRID_WIDTH - 1, 5)
    });
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::Faders)
    );
    assert_eq!(toast(runner), "Faders");
}

fn bind(runner: &mut NativeRunner, target: &str, key: &str) {
    press_key(runner, &format!("{target}.{key}"));
}

fn set_menu_number(runner: &mut NativeRunner, key: &str, value: i32) {
    assert!(runner.menu.set_number_value_for_key(key, value), "{key}");
    runner.apply_or_schedule_menu_key(key).unwrap();
}

fn switch_on(runner: &mut NativeRunner, key: &str) {
    press_key(runner, key);
    device_input(
        runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
}

fn faders_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    bind(&mut runner, "play.faders.0.target", VELOCITY);
    bind(
        &mut runner,
        "play.faders.0.shiftTarget",
        "layers.0.link.triggerProbabilityHighPct",
    );
    open_faders(&mut runner);
    runner
}

fn pulses(runner: &mut NativeRunner, steps: usize) {
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    for _ in 0..steps {
        internal_pulses(runner, 6);
    }
}

fn bar_top(runner: &mut NativeRunner, column: usize, color: LedColor) -> Option<usize> {
    let tiles = led_tiles(&runner.snapshot().unwrap());
    let lit = json!({ "r": color.r, "g": color.g, "b": color.b });
    (0..GRID_HEIGHT)
        .rev()
        .find(|y| tiles[display_index(column, *y)] == lit)
}

#[test]
fn a_press_sets_its_target_through_the_range_and_invert() {
    let mut runner = faders_runner();
    grid_tap(&mut runner, 0, 7);
    assert_eq!(velocity(&runner), 200);
    assert_eq!(toast(&runner), "F1: I1 Vel Scale 200%");
    assert_eq!(runner.menu.number_for_key(VELOCITY), Some(200));
    grid_tap(&mut runner, 0, 0);
    assert_eq!(velocity(&runner), 0);

    set_menu_number(&mut runner, "play.faders.0.target.rangeMin", 30);
    set_menu_number(&mut runner, "play.faders.0.target.rangeMax", 170);
    assert_eq!(velocity(&runner), 0, "a new range waits for the next press");
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    grid_tap(&mut runner, 0, 7);
    assert_eq!(velocity(&runner), 170);
    grid_tap(&mut runner, 0, 1);
    assert_eq!(velocity(&runner), 50);

    switch_on(&mut runner, "play.faders.0.invert");
    assert!(runner.faders.sliders[0][0].as_ref().unwrap().invert);
    assert_eq!(velocity(&runner), 50, "invert waits for the next press");
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    grid_tap(&mut runner, 0, 7);
    assert_eq!(velocity(&runner), 30);
}

#[test]
fn a_menu_edit_after_a_press_changes_the_value_and_it_stays() {
    let mut runner = faders_runner();
    grid_tap(&mut runner, 0, 5);
    assert_eq!(velocity(&runner), 145);
    set_menu_number(&mut runner, VELOCITY, 60);
    pulses(&mut runner, 16);
    assert_eq!(velocity(&runner), 60, "the fader does not hold its target");
}

#[test]
fn a_preset_load_keeps_the_preset_value() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    bind(
        &mut runner,
        "play.faders.0.target",
        "instruments.0.synth.filter.cutoffHz",
    );
    open_faders(&mut runner);
    grid_tap(&mut runner, 0, 7);
    assert_eq!(
        runner.instruments[0].synth_config["filter"]["cutoffHz"],
        20_000
    );
    runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(
            PlatformAction::FactoryInstrumentLoad {
                kind: FactoryLoadKind::SynthPreset,
                slot: 0,
                id: "acid_bass".into(),
            },
        ))
        .unwrap();
    pulses(&mut runner, 16);
    assert_eq!(
        runner.instruments[0].synth_config["filter"]["cutoffHz"],
        500
    );
}

#[test]
fn shift_presses_set_the_second_target_of_the_column() {
    let mut runner = faders_runner();
    grid_tap(&mut runner, 0, 3);
    let plain_velocity = velocity(&runner);

    held(&mut runner, "button_shift", |runner| grid_tap(runner, 0, 7));

    assert_eq!(high_prob(&runner), 100);
    assert_eq!(velocity(&runner), plain_velocity);
    assert_eq!(toast(&runner), "S+F1: L1 High Prob 100%");
}

#[test]
fn the_bar_follows_the_target_value_in_each_bank() {
    let mut runner = faders_runner();
    grid_tap(&mut runner, 0, 2);
    assert_eq!(bar_top(&mut runner, 0, LedColor::GREEN), Some(2));
    let off = json!({ "r": 0, "g": 0, "b": 0 });
    assert_eq!(
        led_tiles(&runner.snapshot().unwrap())[display_index(1, 0)],
        off
    );

    set_menu_number(&mut runner, VELOCITY, 171);
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    assert_eq!(
        bar_top(&mut runner, 0, LedColor::GREEN),
        Some(6),
        "a menu edit moves the bar"
    );

    set_menu_number(&mut runner, "layers.0.link.triggerProbabilityHighPct", 0);
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    runner.display.ui.shift_held = true;
    assert_eq!(bar_top(&mut runner, 0, LedColor::MAGENTA), Some(0));
}

#[test]
fn the_last_manual_source_owns_the_target_and_the_bar_shows_it() {
    let mut runner = faders_runner();
    runner.test_set_midi_enabled(true);
    press_key(
        &mut runner,
        "midiCc.0.target.instruments.0.velocityScalePct",
    );
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    let cc = |runner: &mut NativeRunner, value: u8| {
        runner
            .send(
                crate::MidiControlChange::parse(&[0xB0, 1, value])
                    .unwrap()
                    .into(),
            )
            .unwrap();
        runner.catch_up_menu();
    };

    cc(&mut runner, 127);
    assert_eq!(velocity(&runner), 200);
    assert_eq!(
        bar_top(&mut runner, 0, LedColor::GREEN),
        Some(7),
        "the bar shows the held CC value, not the menu row under it"
    );

    grid_tap(&mut runner, 0, 2);
    let pressed = velocity(&runner);
    assert_ne!(pressed, 200, "a fader press takes the target from the CC");
    assert_eq!(bar_top(&mut runner, 0, LedColor::GREEN), Some(2));

    cc(&mut runner, 0);
    assert_eq!(velocity(&runner), 0, "the next CC takes it back");
    set_menu_number(&mut runner, VELOCITY, 171);
    assert_eq!(velocity(&runner), 171, "so does a menu edit");
    pulses(&mut runner, 8);
    assert_eq!(velocity(&runner), 171);
}

#[test]
fn a_frequency_slider_follows_the_encoder_curve() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let center = "mixer.buses.0.slot1.wah.centerHz";
    runner
        .menu
        .set_enum_value_for_key("mixer.buses.0.slot1.type", "wah");
    runner
        .apply_or_schedule_menu_key("mixer.buses.0.slot1.type")
        .unwrap();
    runner.make_deferred_work_due_now();
    let _ = runner.flush_deferred_menu_apply().unwrap();
    bind(&mut runner, "play.faders.0.target", center);
    open_faders(&mut runner);

    let rows = [1, 4, 6].map(|row| {
        grid_tap(&mut runner, 0, row);
        runner.menu.number_for_key(center).unwrap()
    });
    assert!(rows[0] < 100, "row 1 is {} Hz, not a jump", rows[0]);
    assert!(rows[0] < rows[1] && rows[1] < rows[2], "{rows:?}");
    assert_eq!(bar_top(&mut runner, 0, LedColor::GREEN), Some(6));
}

#[test]
fn a_side_without_a_target_changes_nothing_and_toasts_no_binding() {
    let mut runner = faders_runner();
    let revision = runner.config_revision;
    let before = runner.config_payload();
    let toast = |runner: &NativeRunner| runner.display.toast.as_ref().unwrap().message.clone();
    grid_tap(&mut runner, 3, 6);
    assert_eq!(toast(&runner), "F4: No binding");
    held(&mut runner, "button_shift", |runner| grid_tap(runner, 3, 6));
    assert_eq!(toast(&runner), "S+F4: No binding");
    assert_eq!(runner.config_revision, revision);
    assert_eq!(runner.config_payload(), before);
}

#[test]
fn fn_and_shift_fn_presses_do_not_edit_the_page_and_releases_are_consumed() {
    let mut runner = faders_runner();
    grid_tap(&mut runner, 0, 2);
    let set = velocity(&runner);
    held(&mut runner, "button_fn", |runner| grid_tap(runner, 0, 6));
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::None,
        "Fn + left column picks a layer"
    );
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    held(&mut runner, "button_combined_modifier", |runner| {
        grid_tap(runner, 3, 6)
    });
    held(&mut runner, "button_fn", |runner| grid_tap(runner, 3, 6));
    assert_eq!(velocity(&runner), set);

    let revision = runner.config_revision;
    let released = grid_release(&mut runner, 0, 5);
    assert_eq!(
        runner.config_revision, revision,
        "the page consumes releases"
    );
    assert!(snapshot_from(&released).is_object());
}

#[test]
fn slider_targets_and_set_values_round_trip_through_a_saved_patch() {
    let mut runner = faders_runner();
    set_menu_number(&mut runner, "play.faders.0.target.rangeMax", 120);
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    grid_tap(&mut runner, 0, 4);
    held(&mut runner, "button_shift", |runner| grid_tap(runner, 0, 1));
    let expected_velocity = velocity(&runner);
    let expected_high_prob = high_prob(&runner);
    let saved = runner.config_payload();
    let slider = &saved["runtimeConfig"]["faders"]["sliders"][0];
    assert!(slider.get("position").is_none(), "{slider}");
    assert_eq!(slider["target"]["userMax"], json!(120));
    let payload = portable_patch_payload_for_save(&saved).unwrap();

    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadPresetResult {
                name: "Faders".into(),
                payload: Some(payload),
            },
        })
        .unwrap();

    assert_eq!(loaded.faders.sliders, runner.faders.sliders);
    assert_eq!(velocity(&loaded), expected_velocity);
    assert_eq!(high_prob(&loaded), expected_high_prob);
    assert!(loaded.menu.focus_item_key("play.faders.0.target"));
    assert_eq!(loaded.menu.current_label(), Some("Target: I1 Vel Scale"));
}

#[test]
fn a_saved_slider_position_is_rejected() {
    let runner = faders_runner();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["faders"]["sliders"][0]["position"] = json!(3);
    let error = crate::split_system_patch_documents(&payload).unwrap_err();
    assert!(error.contains("sliders[0].position"), "{error}");
}

#[test]
fn whole_binding_bounds_save_as_integers_and_older_float_saves_still_load() {
    let runner = faders_runner();
    let full = runner.config_payload();
    let target = &full["runtimeConfig"]["faders"]["sliders"][0]["target"];
    assert!(target["max"].is_u64(), "{target}");
    let documents = crate::split_system_patch_documents(&full).unwrap();
    assert_eq!(
        documents.patch["runtimeConfig"]["faders"]["sliders"][0]["target"]["max"],
        json!(200)
    );

    let mut older = full.clone();
    older["runtimeConfig"]["faders"]["sliders"][0]["target"]["max"] = json!(200.0);
    assert!(crate::split_system_patch_documents(&older).is_ok());
}

#[test]
fn a_slider_sets_a_behavior_row_of_an_inactive_layer() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_layer_behavior_selection(2, "brain").unwrap();
    runner.layers[2].behavior_config = json!({ "randomSeedCells": 4 });
    runner.rebuild_menu();
    bind(
        &mut runner,
        "play.faders.0.target",
        "layers.2.build.brain.randomSeedCells",
    );
    open_faders(&mut runner);

    grid_tap(&mut runner, 0, 7);
    assert_eq!(runner.layers[2].behavior_config["randomSeedCells"], 20);
    assert_eq!(toast(&runner), "F1: L3 Count 20");
    grid_tap(&mut runner, 0, 0);
    assert_eq!(runner.layers[2].behavior_config["randomSeedCells"], 0);
    assert_eq!(runner.active_layer_index, 0);
}

#[test]
fn a_slider_toast_shows_the_value_as_a_sibling_row_does() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.set_enum_value_for_key("play.fx.type", "wash");
    runner.apply_or_schedule_menu_key("play.fx.type").unwrap();
    runner.rebuild_menu();
    bind(
        &mut runner,
        "play.faders.0.target",
        "play.fx.wash.releaseMs",
    );
    open_faders(&mut runner);

    grid_tap(&mut runner, 0, 7);

    assert_eq!(toast(&runner), "F1: Release 8.0s");
}

/// A slider reaches the rows Aux and the fader tiles reach while the menu hides them: an
/// unselected Sampler slot's Start, and a bus Delay's Time in note mode (shown, not changed).
#[test]
fn a_slider_on_a_hidden_row_edits_it_like_aux_and_lights_its_bar() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].selected_sample_slot = 1;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params =
        json!({ "timeMode": 0, "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();
    bind(
        &mut runner,
        "play.faders.0.target",
        "instruments.0.sample.slots.1.startPct",
    );
    bind(
        &mut runner,
        "play.faders.1.target",
        "mixer.buses.0.slot1.delay.timeMs",
    );
    runner.instruments[0].selected_sample_slot = 0;
    runner.fx_buses[0].slots[0].params["timeMode"] = json!(1);
    runner.rebuild_menu();
    open_faders(&mut runner);

    grid_tap(&mut runner, 0, 7);
    assert_eq!(toast(&runner), "F1: I1 S2 Start 99%");
    assert_eq!(
        runner.instruments[0].sample_playback[1].start_pct, 99,
        "the hidden slot moved"
    );
    assert_eq!(bar_top(&mut runner, 0, LedColor::GREEN), Some(7));

    grid_tap(&mut runner, 1, 0);
    assert!(toast(&runner).ends_with(" 250ms"), "{}", toast(&runner));
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
    assert!(bar_top(&mut runner, 1, LedColor::GREEN).is_some());
}
