use super::*;

/// A setting changed since the config was saved, here Gravity Dir flipped by Invert Gravity,
/// is what Restart Layer keeps, and the Gravity Dir row shows it.
#[test]
fn restart_layer_keeps_a_setting_flipped_by_an_action() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .execute_menu_action(NativeMenuAction::SelectBehavior("gravity".into()))
        .unwrap();
    let dir =
        |runner: &NativeRunner| runner.serialized_state_for_layer(0).unwrap()["gravityDir"].clone();
    let before = dir(&runner);
    runner
        .execute_menu_action(NativeMenuAction::BehaviorAction("invertGravity".into()))
        .unwrap();
    let flipped = dir(&runner);
    assert_ne!(flipped, before);
    let row = "layers.0.build.gravity.gravityDir";
    assert_eq!(runner.menu.value_for_key(row).as_deref(), flipped.as_str());

    runner
        .execute_menu_action(NativeMenuAction::RestartActiveLayer)
        .unwrap();

    assert_eq!(dir(&runner), flipped);
    assert_eq!(runner.layer_behavior_config(0)["gravityDir"], flipped);
    runner.rebuild_menu();
    assert_eq!(
        runner
            .menu
            .value_for_key("layers.0.build.gravity.gravityDir")
            .map(serde_json::Value::from),
        flipped.as_str().map(serde_json::Value::from)
    );
}

/// A count set but not yet stepped in (Lava Lamp Blob Count, Physarum Agent Count, Pong Paddle
/// Size) is a setting like any other: Restart Layer keeps it, in the config and in the new world.
#[test]
fn restart_layer_keeps_a_count_set_before_the_next_step() {
    for (behavior, key, value) in [
        ("lava_lamp", "blobCount", 7),
        ("physarum", "agentCount", 7),
        ("pong", "paddleSize", 4),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, behavior);
        runner
            .apply_layer_behavior_config_deltas(0, &[(key.into(), json!(value))])
            .unwrap();

        runner
            .execute_menu_action(NativeMenuAction::RestartActiveLayer)
            .unwrap();

        assert_eq!(
            runner.layer_behavior_config(0)[key],
            value,
            "{behavior} config"
        );
        assert_eq!(
            runner.serialized_state_for_layer(0).unwrap()[key],
            value,
            "{behavior} world"
        );
    }
}

fn factory_runner() -> NativeRunner {
    factory_runner_with(|_| {})
}

fn factory_runner_with(edit: impl FnOnce(&mut Value)) -> NativeRunner {
    let documents = split_system_patch_documents(&crate::pi_default_config()).unwrap();
    let mut patch = documents.patch;
    edit(&mut patch);
    super::system_boot_load::booted_runner(
        super::system_boot_load::board_config(),
        documents.system,
        patch,
    )
}

fn menu_number(runner: &NativeRunner, layer: usize, field: &str) -> i32 {
    runner
        .menu
        .number_for_key(&runner.behavior_setting_key(layer, field))
        .unwrap()
}

/// The shipped patch holds its layers' settings in their blocks and saved worlds; Restart Layer
/// starts a layer over with the values its menu shows.
#[test]
fn restart_layer_on_a_factory_layer_keeps_the_values_the_menu_shows() {
    let mut runner = factory_runner();
    assert_eq!(runner.layers[5].behavior_id, "raindrops");
    runner.rebuild_menu();
    assert_eq!(menu_number(&runner, 5, "autoDropInterval"), 5);
    assert_eq!(menu_number(&runner, 5, "splashRadius"), 0);

    runner.active_layer_index = 5;
    runner
        .execute_menu_action(NativeMenuAction::RestartActiveLayer)
        .unwrap();

    runner.rebuild_menu();
    assert_eq!(menu_number(&runner, 5, "autoDropInterval"), 5);
    assert_eq!(menu_number(&runner, 5, "splashRadius"), 0);
    let world = runner.serialized_state_for_layer(5).unwrap();
    assert_eq!(
        (
            world["autoDropInterval"].as_i64(),
            world["splashRadius"].as_i64()
        ),
        (Some(5), Some(0))
    );
}

/// A row that restarts the world rebuilds it from the config, so the factory layer's other rows
/// stay as the menu showed them.
#[test]
fn a_restart_row_on_a_factory_layer_keeps_the_other_rows() {
    let mut runner = factory_runner_with(|patch| {
        let build = &mut patch["runtimeConfig"]["layers"][4]["build"];
        build["twinkle"]["density"] = json!(5);
        build["savedState"]["density"] = json!(5);
    });
    assert_eq!(runner.layers[4].behavior_id, "twinkle");
    runner.rebuild_menu();
    let before = menu_number(&runner, 4, "density");
    assert_eq!(before, 5);
    let pattern = menu_number(&runner, 4, "pattern");

    let rebuilds = runner.layer_behavior_rebuilds;
    runner
        .apply_layer_behavior_config_deltas(4, &[("pattern".into(), json!(pattern + 1))])
        .unwrap();

    assert_eq!(
        runner.layer_behavior_rebuilds,
        rebuilds + 1,
        "pattern restarts the world"
    );
    runner.rebuild_menu();
    assert_eq!(menu_number(&runner, 4, "density"), before);
    assert_eq!(
        runner.serialized_state_for_layer(4).unwrap()["density"],
        before
    );
}

/// Boids and Orbit keep their count in the world as `activeCount`; with no config the row shows
/// that count, and Restart Layer starts the world over with it.
#[test]
fn a_layer_with_no_config_shows_and_resets_to_its_boids_and_orbit_count() {
    for (behavior, key, default, count) in [
        ("boids", "flockSize", 12, 5),
        ("orbit", "particleCount", 8, 3),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, behavior);
        runner.set_layer_behavior_config(0, json!({}));
        runner.rebuild_menu();
        assert_eq!(menu_number(&runner, 0, key), default, "{behavior} row");

        let behavior_kind = platform_core::get_native_behavior(behavior).unwrap();
        runner
            .replace_layer_engine_with_config(
                0,
                behavior_kind,
                json!({}),
                Some(json!({ "activeCount": count })),
            )
            .unwrap();
        runner.set_layer_behavior_config(0, json!({}));
        runner.rebuild_menu();
        assert_eq!(
            menu_number(&runner, 0, key),
            count,
            "{behavior} row, saved world"
        );

        runner
            .execute_menu_action(NativeMenuAction::RestartActiveLayer)
            .unwrap();

        runner.rebuild_menu();
        assert_eq!(
            menu_number(&runner, 0, key),
            count,
            "{behavior} row after Restart Layer"
        );
        assert_eq!(
            runner.serialized_state_for_layer(0).unwrap()["activeCount"],
            count,
            "{behavior} world after Restart Layer"
        );
    }
}

pub(super) fn shift_back(runner: &mut NativeRunner) {
    held(runner, "button_shift", |runner| {
        device_input(runner, json!({ "type": "button_a", "pressed": true }));
        device_input(runner, json!({ "type": "button_a", "pressed": false }));
    });
}

pub(super) fn restart_row(runner: &mut NativeRunner) {
    super::in_place_menu_actions::press_key(runner, "behavior.restart");
}

/// Restart Layer and Shift + Back are one action: on every layer of the shipped patch each keeps
/// the settings the menu shows and what the player drew or recorded, says so and saves it.
#[test]
fn restart_layer_and_shift_back_keep_every_factory_layers_settings_and_handmade_steps() {
    for restart in [restart_row, shift_back] {
        let mut runner = factory_runner();
        grid_layer_record(&mut runner, 2);
        for layer in 0..6 {
            super::bound_behavior_actions::select_layer(&mut runner, layer);
            let behavior = runner.layers[layer].engine.behavior();
            let settings = runner.behavior_setting_values(layer);
            let config = runner.layer_behavior_config(layer);
            let world = runner.serialized_state_for_layer(layer).unwrap();
            let marks = runner.fast_autosave_marks;
            let rebuilds = runner.layer_behavior_rebuilds;

            restart(&mut runner);

            let label = format!("L{} {}", layer + 1, behavior.id());
            assert_eq!(runner.layer_behavior_rebuilds, rebuilds + 1, "{label}");
            assert_eq!(runner.behavior_setting_values(layer), settings, "{label}");
            assert_eq!(runner.layer_behavior_config(layer), config, "{label}");
            assert_eq!(
                runner.display.toast.as_ref().unwrap().message,
                format!("L{} restarted", layer + 1)
            );
            assert!(runner.fast_autosave_marks > marks, "{label}");
            let restarted = runner.serialized_state_for_layer(layer).unwrap();
            for made in ["pages", "tiles", "levels", "steps"] {
                if ["sequencer", "looper"].contains(&behavior.id())
                    && !(behavior.id() == "looper" && made == "tiles")
                {
                    assert_eq!(restarted.get(made), world.get(made), "{label} {made}");
                }
            }
        }
        runner.rebuild_menu();
        assert_eq!(menu_number(&runner, 5, "autoDropInterval"), 5);
        assert_eq!(menu_number(&runner, 5, "spawnStep"), 0);
        assert_eq!(menu_number(&runner, 5, "splashRadius"), 0);
    }
}

fn grid_layer_record(runner: &mut NativeRunner, layer: usize) {
    super::bound_behavior_actions::select_layer(runner, layer);
    assert_eq!(runner.layers[layer].behavior_id, "looper");
    grid_tap(runner, 2, 2);
    let world = runner.serialized_state_for_layer(layer).unwrap();
    let steps = world["steps"].as_array().unwrap();
    let recorded = |step: &Value| !step.as_array().unwrap().is_empty();
    assert!(steps.iter().any(recorded), "the tap is recorded: {world}");
}

/// A restart hands over a recording or drawing as it is, however long, and never by way of a save.
#[test]
fn a_restart_keeps_a_recording_and_a_drawing_without_saving_them() {
    for behavior in ["looper", "sequencer"] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, behavior);
        for x in 0..GRID_WIDTH {
            grid_tap(&mut runner, x, 3);
            runner.layers[0].engine.tick().unwrap();
        }
        if behavior == "looper" {
            runner
                .trigger_layer_behavior_action_result(0, "setMode:play".into())
                .unwrap();
        }
        let world = runner.serialized_state_for_layer(0).unwrap();
        let saves = runner.behavior_state_serialization_calls.get();
        let config = runner.layer_behavior_config(0);

        runner.restart_layer_world(0, &config, |_| {}).unwrap();

        assert_eq!(runner.behavior_state_serialization_calls.get(), saves);
        assert_eq!(runner.serialized_state_for_layer(0).unwrap(), world);
    }
}

/// With Advance on, a Sequencer restarted while stopped starts its song from page 1, 1 with
/// every page kept, and its Page rows show it.
#[test]
fn a_restarted_sequencer_starts_from_its_first_page_with_every_page_kept() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_behavior(&mut runner, "sequencer");
    let set = |runner: &mut NativeRunner, key: &str, value: i32| {
        runner
            .apply_layer_behavior_config_deltas(0, &[(key.into(), json!(value))])
            .unwrap();
    };
    set(&mut runner, "pagesX", 2);
    grid_tap(&mut runner, 1, 1);
    set(&mut runner, "pageX", 2);
    grid_tap(&mut runner, 5, 5);
    set(&mut runner, "advanceSteps", 8);
    let pages = runner.serialized_state_for_layer(0).unwrap()["pages"].clone();
    assert_eq!(pages.as_array().map(Vec::len), Some(2));

    shift_back(&mut runner);

    let world = runner.serialized_state_for_layer(0).unwrap();
    assert_eq!(world["pages"], pages);
    assert_eq!(world["pageX"], 1);
    assert_eq!(menu_number(&runner, 0, "pageX"), 1);

    for _ in 0..10 {
        runner.layers[0].engine.tick().unwrap();
    }
    runner.transport.layer_clocks[0].behavior.ticks = 10;
    shift_back(&mut runner);
    assert_eq!(runner.layers[0].engine.interpretation_tick(), 0);
    runner.layers[0].engine.tick().unwrap();
    let page = playing_page(&runner, 0);
    assert_eq!(page, (1, 1), "stopped, it starts over whole");
}

#[test]
fn shift_back_on_a_layer_without_a_behavior_does_nothing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_behavior(&mut runner, "none");
    runner.display.toast = None;
    let marks = runner.fast_autosave_marks;
    shift_back(&mut runner);
    let toast = runner.display.toast.as_ref();
    assert!(toast.is_none_or(|toast| !toast.message.contains("restarted")));
    assert_eq!(runner.fast_autosave_marks, marks);
}

/// Plays a two-page Sequencer with Advance 8 for three passes and checks that every page turn
/// falls on the bar's first column.
fn assert_pages_turn_with_the_bar(runner: &mut NativeRunner, label: &str) {
    let page =
        |runner: &NativeRunner| runner.serialized_state_for_layer(0).unwrap()["pageX"].clone();
    let mut turns = 0;
    let mut shown = page(runner);
    for _ in 0..24 {
        super::looper::pulse_step(runner);
        let now = page(runner);
        if now != shown {
            turns += 1;
            let mut bar = runner.layers[0].engine.shown_scan_line();
            assert!(bar.all(|tile| tile % GRID_WIDTH == 0), "{label}: {now}");
        }
        shown = now;
    }
    assert_eq!(turns, 3, "{label}");
}

fn scan_columns(runner: &mut NativeRunner) {
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Columns;
    runner.layers[0].link.scan_unit = "1/8".into();
}

fn turn_two_pages(runner: &mut NativeRunner) {
    runner
        .apply_layer_behavior_config_deltas(
            0,
            &[
                ("pagesX".into(), json!(2)),
                ("advanceSteps".into(), json!(8)),
            ],
        )
        .unwrap();
}

/// A Sequencer restarted in the middle of the bar's pass keeps the page due and goes on
/// turning its pages where the bar starts over, as before the restart.
#[test]
fn a_sequencer_restarted_mid_pass_still_turns_its_pages_with_the_bar() {
    for restart in [restart_row, shift_back] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, "sequencer");
        scan_columns(&mut runner);
        turn_two_pages(&mut runner);
        super::midi_note_in::press_play(&mut runner);
        for _ in 0..11 {
            super::looper::pulse_step(&mut runner);
        }
        let bar = |runner: &NativeRunner| {
            let engine = &runner.layers[0].engine;
            engine.shown_scan_line().collect::<Vec<_>>()
        };
        let before = bar(&runner);
        assert!(before.iter().all(|tile| tile % GRID_WIDTH != 0));
        assert_eq!(menu_number(&runner, 0, "pageX"), 2);

        restart(&mut runner);

        assert_eq!(menu_number(&runner, 0, "pageX"), 2);
        assert_eq!(bar(&runner), before);
        assert_pages_turn_with_the_bar(&mut runner, "restarted");
    }
}

/// A Sequencer picked while the transport runs counts the song's steps too.
#[test]
fn a_sequencer_picked_mid_pass_turns_its_pages_with_the_bar() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    super::midi_note_in::press_play(&mut runner);
    for _ in 0..3 {
        super::looper::pulse_step(&mut runner);
    }
    runner.layers[0].link.scan_unit = "1/8".into();
    select_behavior(&mut runner, "sequencer");
    assert_eq!(runner.layers[0].link.scan_mode, ScanMode::Scanning);
    turn_two_pages(&mut runner);

    assert_pages_turn_with_the_bar(&mut runner, "picked");
}

/// With Link's Seeded on, Restart Layer and the Launch page's restart start the layer's dice over, so the
/// phrase after each repeats; with it off every start rolls its own.
#[test]
fn a_seeded_layer_repeats_its_phrase_at_each_restart_and_launch() {
    use crate::native_runner::launch::LaunchAction;
    use crate::native_runner::{TileProbability, TriggerProbabilityMode};
    let phrase = |runner: &mut NativeRunner| {
        (0..32)
            .map(|_| {
                let mut heard = musical_note_ons(&internal_pulses(runner, 12));
                heard.retain(|(channel, _)| *channel == 0);
                heard
            })
            .collect::<Vec<_>>()
    };
    for seeded in [true, false] {
        for launches in [false, true] {
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            select_behavior(&mut runner, "sequencer");
            for x in (0..GRID_WIDTH).step_by(2) {
                grid_tap(&mut runner, x, 2);
                grid_tap(&mut runner, x, 5);
            }
            let layer = &mut runner.layers[0];
            layer.link.scan_mode = ScanMode::Scanning;
            layer.link.scan_unit = "1/8".into();
            layer.link.seeded = seeded;
            layer.link.trigger_probability_mode = TriggerProbabilityMode::Custom;
            layer.link.trigger_probability_low_pct = 50;
            layer.trigger_probability_map = [TileProbability::Low; 64];
            runner.refresh_all_layer_links();
            super::midi_note_in::press_play(&mut runner);
            let [first, again] = [(); 2].map(|()| {
                if launches {
                    runner
                        .press_launch(LaunchAction::RestartLayer, 0, false)
                        .unwrap();
                    while runner.change_is_queued() {
                        internal_pulses(&mut runner, 1);
                    }
                } else {
                    restart_row(&mut runner);
                }
                phrase(&mut runner)
            });
            assert!(first.iter().any(|notes| !notes.is_empty()));
            assert_eq!(first == again, seeded, "launches {launches}: {first:?}");
        }
    }
}

/// A Seeded world repeats at each Restart Layer, though its Interval stays in time.
#[test]
fn a_seeded_world_repeats_at_each_restart() {
    for behavior in ["crystal_growth", "bounce", "raindrops"] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, behavior);
        runner.layers[0].seeded = true;
        super::midi_note_in::press_play(&mut runner);
        let mut world = || {
            let step = runner.step_pulses_for_layer(0);
            internal_pulses(&mut runner, step * 240);
            restart_row(&mut runner);
            (0..48)
                .map(|_| {
                    internal_pulses(&mut runner, step);
                    runner.layers[0].engine.model().unwrap().tiles
                })
                .collect::<Vec<_>>()
        };
        let first = world();
        assert!(first == world(), "{behavior}");
    }
}
