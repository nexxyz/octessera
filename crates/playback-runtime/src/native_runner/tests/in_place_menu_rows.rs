use super::audio_restart_persistence::{enter_edit, press, turn};
use super::*;
use crate::native_menu::{NativeMenuItem, NativeMenuModel, NativeMenuValue};

pub(super) fn assert_matches_fresh_build(runner: &NativeRunner, rebuilds: usize) {
    assert_eq!(runner.menu.rebuild_count, rebuilds);
    let mut fresh = NativeMenuModel::new(runner.menu_config());
    for (target, binding) in runner.bound_pickers(|_| true) {
        fresh.show_param_binding(&target, Some(&binding));
    }
    assert_eq!(
        without_text_cursors(runner.menu.browsable_root()),
        fresh.browsable_root()
    );
    assert_focus_on_open_page(&runner.menu);
}

/// A text row's cursor is edit state; a fresh build starts it at 0.
fn without_text_cursors(mut item: NativeMenuItem) -> NativeMenuItem {
    if let NativeMenuValue::Text { cursor, .. } = &mut item.value {
        *cursor = 0;
    }
    item.children = item
        .children
        .into_iter()
        .map(without_text_cursors)
        .collect();
    item
}

fn assert_focus_on_open_page(menu: &NativeMenuModel) {
    let state = &menu.state;
    let mut page = &*menu.root;
    for index in &state.stack {
        page = page
            .children
            .get(*index)
            .filter(|next| !next.children.is_empty())
            .unwrap_or_else(|| panic!("menu stack {:?} leaves the open pages", state.stack));
    }
    let focused = page
        .children
        .get(state.cursor)
        .unwrap_or_else(|| panic!("menu cursor {} is past its page", state.cursor));
    assert!(
        !state.editing
            || !matches!(
                focused.value,
                NativeMenuValue::Group | NativeMenuValue::Action(_)
            ),
        "editing {}",
        focused.label
    );
}

fn assert_detents_match_fresh_build(runner: &mut NativeRunner, key: &str, deltas: &[i32]) {
    let rebuilds = runner.menu.rebuild_count;
    enter_edit(runner, key);
    for delta in deltas {
        turn(runner, *delta);
        assert_matches_fresh_build(runner, rebuilds);
        assert_eq!(runner.menu.current_key(), Some(key));
        assert!(runner.menu.state.editing);
    }
    press(runner);
    assert_matches_fresh_build(runner, rebuilds);
}

pub(super) fn runner_with_instrument(kind: &str) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::from_wire_name(kind).unwrap();
    runner.rebuild_menu();
    runner
}

fn send_sample_list(runner: &mut NativeRunner, dir: &str, entries: Vec<SampleEntry>) {
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::SampleListResult {
                instrument_slot: 0,
                sample_slot: 0,
                dir: dir.into(),
                entries,
            },
        })
        .unwrap();
}

fn sample_entry(name: &str, path: &str, is_dir: bool) -> SampleEntry {
    SampleEntry {
        name: name.into(),
        path: path.into(),
        is_dir,
    }
}

#[test]
fn binding_range_detents_update_their_rows_in_place() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.xy.x_binding = Some(number_binding(
        "instruments.0.mixer.volume",
        "Volume",
        0.0,
        100.0,
        1.0,
    ));
    runner.rebuild_menu();

    assert_detents_match_fresh_build(&mut runner, "xy:x.rangeMin", &[10, 10, 20]);
    assert_detents_match_fresh_build(&mut runner, "xy:x.rangeMax", &[-30, -40, -20]);
    let binding = runner.xy.x_binding.as_ref().unwrap();
    assert!(binding.user_min.is_some() && binding.user_max.is_some());
}

#[test]
fn play_fx_type_detents_update_their_rows_in_place() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    assert_detents_match_fresh_build(&mut runner, "play.fx.type", &[1, 1, 1, 1, -4, 2]);
    let release = format!("play.fx.{}.releaseMs", runner.play_fx_selected.fx_type);
    assert!(runner.menu.focus_item_key(&release), "{release}");
}

#[test]
fn drum_voice_and_sound_detents_update_their_rows_in_place() {
    let mut runner = runner_with_instrument("drum");

    assert_detents_match_fresh_build(&mut runner, "instruments.0.drum.voice", &[1, 1, 3, -2]);
    assert_eq!(runner.drum_selected_voices[0], 3);
    let sound = runner.instruments[0].drum_config["voices"][3]["sound"].clone();
    assert_detents_match_fresh_build(
        &mut runner,
        "instruments.0.drum.voices.3.sound",
        &[1, 2, -1],
    );
    assert_ne!(
        runner.instruments[0].drum_config["voices"][3]["sound"],
        sound
    );
}

#[test]
fn sampler_slot_and_velocity_level_detents_update_their_rows_in_place() {
    let mut runner = runner_with_instrument("sampler");

    assert_detents_match_fresh_build(&mut runner, "instruments.0.sample.selectedSlot", &[1, 2]);
    assert_eq!(runner.instruments[0].selected_sample_slot, 3);
    assert_detents_match_fresh_build(
        &mut runner,
        "instruments.0.sample.velocityLevelsEnabled",
        &[1, -1, 1],
    );
    assert!(runner.instruments[0].sample_velocity_levels_enabled);
}

#[test]
fn sampler_field_detents_apply_only_their_field() {
    let mut runner = runner_with_instrument("sampler");
    let before = runner.instruments[0].sample_amp_env.clone();

    assert_detents_match_fresh_build(&mut runner, "instruments.0.sample.ampEnv.attackMs", &[3, 3]);
    assert_detents_match_fresh_build(
        &mut runner,
        "instruments.0.sample.filter.envAmountPct",
        &[-5],
    );
    assert_detents_match_fresh_build(&mut runner, "instruments.0.sample.baseVelocity", &[-7]);

    assert_ne!(
        runner.instruments[0].sample_amp_env["attackMs"],
        before["attackMs"]
    );
    assert_eq!(
        runner.instruments[0].sample_amp_env["releaseMs"],
        before["releaseMs"]
    );
    assert!(runner.instruments[0].sample_filter["envAmountPct"].as_i64() < Some(0));
    assert!(runner.instruments[0].sample_base_velocity < 100);
}

#[test]
fn link_scan_mode_detents_update_their_rows_in_place() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    assert_detents_match_fresh_build(&mut runner, "layers.0.link.scanMode", &[1, -1, 1]);
    assert!(runner.menu.focus_item_key("layers.0.link.scanAxis"));
}

#[test]
fn link_axis_enabled_detents_update_their_rows_in_place() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    assert_detents_match_fresh_build(&mut runner, "layers.0.link.x.velocity.enabled", &[1, -1, 1]);
    assert!(runner.menu.focus_item_key("layers.0.link.x.velocity.from"));
}

#[test]
fn x_steps_detents_across_off_show_and_hide_x_restart_in_place() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    assert_detents_match_fresh_build(&mut runner, "layers.0.link.pitch.xSteps", &[1, -1]);
}

#[test]
fn an_xy_binding_moving_sections_across_1_shows_and_hides_mapping_in_place() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    runner.xy.smoothing_ms = 0;
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.xy.x_binding = Some(NativeParamBinding {
        kind: "enum".into(),
        options: ["1", "2", "4", "8"].map(String::from).to_vec(),
        ..number_binding("layers.0.link.scanSections", "Sections", 0.0, 1.0, 1.0)
    });
    runner.rebuild_menu();
    let rebuilds = runner.menu.rebuild_count;
    let mapping = "layers.0.link.scanMapping";
    for (x, sections, shown) in [(7, 8, true), (0, 1, false), (7, 8, true)] {
        device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": 0 }));
        device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": x, "y": 0 }),
        );
        assert_eq!(runner.layers[0].link.scan_sections, sections);
        assert_eq!(runner.menu.item_for_key(mapping).is_some(), shown, "x {x}");
        assert_matches_fresh_build(&runner, rebuilds);
    }
}

#[test]
fn sample_browser_steps_update_only_the_browser_rows() {
    let mut runner = runner_with_instrument("sampler");
    let rebuilds = runner.menu.rebuild_count;

    assert!(runner.menu.focus_item_key("sample.choose:0:0"));
    press(&mut runner);
    assert_matches_fresh_build(&runner, rebuilds);
    assert_eq!(runner.menu.current_key(), Some("sample.up.0.0"));

    send_sample_list(
        &mut runner,
        "",
        vec![
            sample_entry("Drums", "Drums", true),
            sample_entry("pad.wav", "pad.wav", false),
        ],
    );
    assert_matches_fresh_build(&runner, rebuilds);

    assert!(runner.menu.focus_item_key("sample.enter.0.0.Drums"));
    press(&mut runner);
    assert_matches_fresh_build(&runner, rebuilds);
    send_sample_list(
        &mut runner,
        "Drums",
        vec![sample_entry("kick.wav", "Drums/kick.wav", false)],
    );
    assert_matches_fresh_build(&runner, rebuilds);
    assert!(runner.menu.focus_item_key("sample.pick.0.0.Drums/kick.wav"));

    assert!(runner.menu.focus_item_key("sample.up.0.0"));
    press(&mut runner);
    assert_matches_fresh_build(&runner, rebuilds);
    assert!(runner
        .menu
        .current_group_path()
        .ends_with("> Sampler > Edit > S1 Browse"));

    send_sample_list(
        &mut runner,
        "",
        vec![sample_entry("pad.wav", "pad.wav", false)],
    );
    assert!(runner.menu.focus_item_key("sample.pick.0.0.pad.wav"));
    press(&mut runner);
    assert_matches_fresh_build(&runner, rebuilds);
    assert_eq!(runner.menu.current_key(), Some("sample.choose:0:0"));
    assert!(runner.sample_browser.is_none());
}

#[test]
fn fx_slot_type_detents_update_their_picker_copies_in_place() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();

    assert_detents_match_fresh_build(&mut runner, "mixer.buses.1.slot2.type", &[1, 2, -1]);
    assert_detents_match_fresh_build(&mut runner, "mixer.master.slots.0.type", &[1, 1, -1]);
    assert_ne!(runner.fx_buses[1].slots[1].fx_type, "none");
}
