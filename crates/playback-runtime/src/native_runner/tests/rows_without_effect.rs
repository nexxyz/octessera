//! A menu row that does nothing with what the rows beside it hold is hidden, keeps its value and
//! comes back with it; the row being turned never moves.

use super::bound_behavior_actions::select_layer;
use super::hdmi::hdmi_runner;
use super::in_place_menu_rows::runner_with_instrument;
use super::*;

fn shown_keys(runner: &NativeRunner) -> Vec<String> {
    let siblings = runner.menu.current_siblings();
    let keys = |index: usize| siblings[index].key.clone().unwrap_or_default();
    match runner.menu.shown_rows() {
        Some(shown) => shown.map(keys).collect(),
        None => (0..siblings.len()).map(keys).collect(),
    }
}

fn saved(runner: &NativeRunner) -> Value {
    runner.config_payload()["runtimeConfig"].take()
}

fn press(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
}

fn value(runner: &NativeRunner, key: &str) -> Option<String> {
    let number = || {
        runner
            .menu
            .number_for_key(key)
            .map(|value| value.to_string())
    };
    runner.menu.value_for_key(key).or_else(number)
}

/// Turns `decider`'s row in fine steps with the knob until the menu holds `wanted`, staying on it,
/// and returns the rows its page then shows.
fn turned_to(runner: &mut NativeRunner, decider: &str, wanted: &str) -> Vec<String> {
    assert!(runner.menu.focus_item_key(decider), "{decider}");
    press(runner);
    assert!(runner.menu.state.editing, "{decider}");
    for delta in [-1, 1] {
        for _ in 0..300 {
            if value(runner, decider).as_deref() == Some(wanted) {
                break;
            }
            held(runner, "button_fn", |runner| {
                device_input(
                    runner,
                    json!({ "type": "encoder_turn", "id": "main", "delta": delta }),
                );
            });
            assert_eq!(runner.menu.current_key(), Some(decider));
            assert!(runner.menu.state.editing, "{decider}");
        }
    }
    assert_eq!(value(runner, decider).as_deref(), Some(wanted));
    press(runner);
    shown_keys(runner)
}

/// Each `rows` shows only while `decider` holds something else than `off`; `on` brings it back
/// with the value it had, which stays saved in between.
fn assert_hides(runner: &mut NativeRunner, decider: &str, [off, on]: [&str; 2], rows: &[&str]) {
    let shown = turned_to(runner, decider, on);
    for row in rows {
        assert!(
            shown.iter().any(|key| key == row),
            "{row} at {on}: {shown:?}"
        );
    }
    let values = rows.iter().map(|row| value(runner, row));
    let values = values.collect::<Vec<_>>();
    let saved_before = saved(runner);
    let shown = turned_to(runner, decider, off);
    for row in rows {
        assert!(
            !shown.iter().any(|key| key == row),
            "{row} at {off}: {shown:?}"
        );
    }
    let shown = turned_to(runner, decider, on);
    for (row, before) in rows.iter().zip(values) {
        assert!(shown.iter().any(|key| key == row), "{row} back at {on}");
        assert_eq!(value(runner, row), before, "{row}");
    }
    assert_eq!(saved(runner), saved_before, "{decider}");
}

fn awake_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner
}

#[test]
fn an_event_without_an_instrument_hides_what_it_plays_there() {
    let mut runner = awake_runner();
    for event in ["activate", "stable", "deactivate"] {
        let row = |field: &str| format!("layers.0.link.mapping.{event}.{field}");
        let picked = value(&runner, &row("slot")).unwrap();
        assert_hides(
            &mut runner,
            &row("slot"),
            ["none", &picked],
            &[&row("action")],
        );
    }
    let shown = shown_keys(&runner);
    assert!(shown.contains(&"layers.0.link.notePreview".to_string()));
}

#[test]
fn a_behavior_that_spawns_nothing_hides_its_step() {
    for (behavior, interval) in [
        ("ant", "autoSpawnInterval"),
        ("brain", "seedInterval"),
        ("ink", "autoDropInterval"),
        ("raindrops", "autoDropInterval"),
        ("reaction_diffusion", "seedInterval"),
        ("wave", "autoImpulseInterval"),
        ("shapes", "autoPulseInterval"),
        ("dla", "spawnInterval"),
        ("bounce", "spawnInterval"),
        ("bubbles", "spawnInterval"),
        ("life", "gliderSpawnInterval"),
    ] {
        let mut runner = awake_runner();
        select_behavior(&mut runner, behavior);
        let row = |field: &str| format!("layers.0.build.{behavior}.{field}");
        assert_hides(
            &mut runner,
            &row(interval),
            ["0", "3"],
            &[&row("spawnStep")],
        );
    }
    let mut runner = awake_runner();
    select_behavior(&mut runner, "crystal_growth");
    let row = |field: &str| format!("layers.0.build.crystal_growth.{field}");
    assert_hides(
        &mut runner,
        &row("seedInterval"),
        ["0", "3"],
        &[&row("seedStep")],
    );
}

#[test]
fn life_shows_its_step_while_random_tiles_or_gliders_spawn() {
    let mut runner = awake_runner();
    select_behavior(&mut runner, "life");
    let row = |field: &str| format!("layers.0.build.life.{field}");
    turned_to(&mut runner, &row("gliderSpawnInterval"), "0");
    turned_to(&mut runner, &row("randomTickInterval"), "2");
    let count = row("randomCellsPerTick");
    assert_hides(&mut runner, &count, ["0", "4"], &[&row("spawnStep")]);
    let interval = row("randomTickInterval");
    assert_hides(&mut runner, &interval, ["0", "2"], &[&row("spawnStep")]);
}

#[test]
fn a_sequencer_of_one_page_hides_what_moves_between_pages() {
    let mut runner = awake_runner();
    select_behavior(&mut runner, "sequencer");
    let row = |field: &str| format!("layers.0.build.sequencer.{field}");
    for (count, page) in [("pagesX", "pageX"), ("pagesY", "pageY")] {
        let rows = [
            row(page),
            row("prepare"),
            row("advanceSteps"),
            row("clearAllPages"),
        ];
        let rows = rows.each_ref().map(String::as_str);
        assert_hides(&mut runner, &row(count), ["1", "2"], &rows);
        turned_to(&mut runner, &row(count), "1");
    }
}

#[test]
fn seeded_shows_for_the_behaviors_that_draw_random_numbers() {
    for (behavior, layers) in [
        ("none", [false, false]),
        ("keys", [false, false]),
        ("looper", [false, false]),
        ("sequencer", [false, false]),
        ("life", [true, true]),
        ("clave", [true, true]),
        ("pong", [true, true]),
    ] {
        let mut runner = awake_runner();
        select_behavior(&mut runner, behavior);
        let shown =
            |runner: &NativeRunner| runner.menu.item_for_key("layers.0.build.seeded").is_some();
        let active = shown(&runner);
        select_layer(&mut runner, 1);
        assert_eq!([active, shown(&runner)], layers, "{behavior}");
    }
}

#[test]
fn link_rows_without_effect_hide() {
    let mut runner = awake_runner();
    let link = |field: &str| format!("layers.0.link.{field}");
    assert_hides(
        &mut runner,
        &link("arp.mode"),
        ["none", "up"],
        &[
            &link("arp.speed"),
            &link("arp.timing"),
            &link("arp.gatePct"),
            &link("arp.octaveSpread"),
        ],
    );
    let probability = link("triggerProbabilityMode");
    let rolls = [
        link("triggerProbabilityLowPct"),
        link("triggerProbabilityHighPct"),
    ];
    for off in ["zero", "full"] {
        let rows = rolls.each_ref().map(String::as_str);
        assert_hides(&mut runner, &probability, [off, "custom"], &rows);
    }
    let shown = turned_to(&mut runner, &probability, "full");
    assert!(shown.contains(&link("triggerProbability.map")));
    assert!(shown.contains(&link("alwaysNoteOff")));
}

#[test]
fn shape_rows_without_effect_hide() {
    let mut runner = runner_with_instrument("synth");
    runner.skip_startup_splash();
    for osc in ["osc1", "osc2"] {
        let row = |field: &str| format!("instruments.0.synth.{osc}.{field}");
        assert_hides(
            &mut runner,
            &row("waveform"),
            ["saw", "pulse"],
            &[&row("pulseWidthPct")],
        );
    }
    let row = |field: &str| format!("instruments.0.{field}");
    assert_hides(
        &mut runner,
        &row("unison.voices"),
        ["1", "2"],
        &[&row("unison.detuneCents")],
    );
    // An LFO on Time glides also while the setting is Off.
    let shown = turned_to(&mut runner, &row("glide.timeMs"), "0");
    assert!(shown.contains(&row("glide.mode")), "{shown:?}");
    let shown = turned_to(&mut runner, &row("vibrato.enabled"), "true");
    let rows = shown[1..].iter().map(String::as_str).collect::<Vec<_>>();
    assert!(rows.len() >= 3, "{rows:?}");
    assert_hides(
        &mut runner,
        &row("vibrato.enabled"),
        ["false", "true"],
        &rows,
    );
}

#[test]
fn system_rows_without_effect_hide() {
    let mut runner = hdmi_runner();
    runner.skip_startup_splash();
    assert_hides(
        &mut runner,
        "midi.notesIn",
        ["false", "true"],
        &["midi.notesThru", "midi.notesInTranspose"],
    );
    assert_hides(
        &mut runner,
        "hdmi.mode",
        ["terminal", "live-grid"],
        &["hdmi.showGridlines"],
    );
}

#[test]
fn action_cols_hides_the_faders_it_covers_and_the_empty_tile_map() {
    let mut runner = awake_runner();
    let labels = |runner: &NativeRunner| {
        let rows = runner.menu.current_siblings();
        let shown = runner.menu.shown_rows().unwrap();
        shown.map(|row| rows[row].label.clone()).collect::<Vec<_>>()
    };
    let cols = "play.faders.actionCols";
    for count in [0, 1, 3, 8] {
        turned_to(&mut runner, cols, &count.to_string());
        let mut wanted = vec!["Action Cols".to_string()];
        wanted.extend((count > 0).then(|| "Tile Map".to_string()));
        wanted.extend((1..=8 - count).map(|fader| format!("Fader {fader}")));
        assert_eq!(labels(&runner), wanted);
    }
}

/// A target picked with the knob brings its Invert, and `(none)` takes it away.
#[test]
fn invert_shows_with_its_target() {
    for (picker, invert) in [
        ("play.faders.0.target", "play.faders.0.invert"),
        ("play.faders.0.shiftTarget", "play.faders.0.shiftInvert"),
        ("midiCc.0.target", "midiCc.0.invert"),
        ("param:0:x:1", "layers.0.paramMods.x.1.invert"),
        (
            "param:0:intensity:0",
            "layers.0.paramMods.intensity.0.invert",
        ),
    ] {
        let mut runner = awake_runner();
        for bound in [false, true, false] {
            let target = picker.into();
            let binding = runner.menu.binding_spec_for_key("transport.bpm").unwrap();
            let action = match bound {
                true => NativeMenuAction::SetParamBinding { target, binding },
                false => NativeMenuAction::ClearParamBinding { target },
            };
            runner.execute_menu_action(action).unwrap();
            assert!(runner.menu.focus_item_key(picker), "{picker}");
            let shown = shown_keys(&runner);
            assert_eq!(shown.contains(&invert.to_string()), bound, "{invert}");
        }
    }
}

#[test]
fn an_lfo_that_is_off_hides_its_period_and_depth() {
    let mut runner = awake_runner();
    let binding = runner.menu.binding_spec_for_key("transport.bpm").unwrap();
    let target = "linkLfos.0.target".into();
    runner
        .execute_menu_action(NativeMenuAction::SetParamBinding { target, binding })
        .unwrap();
    assert_hides(
        &mut runner,
        "linkLfos.0.enabled",
        ["false", "true"],
        &["linkLfos.0.period", "linkLfos.0.depthPct"],
    );
}

/// Stamp mode shows Scale and Root while a Custom Arp's degrees read them.
#[test]
fn a_custom_arp_brings_scale_and_root_to_stamp_mode() {
    let mut runner = awake_runner();
    let link = |field: &str| format!("layers.0.link.{field}");
    turned_to(&mut runner, &link("pitch.mode"), "stamp");
    for (mode, degrees, rows) in [
        ("none", None, [false, false]),
        ("custom", Some("layer_key"), [true, true]),
        ("custom", Some("note_key"), [true, false]),
        ("custom", Some("chromatic"), [false, false]),
        ("custom", Some("layer_key"), [true, true]),
        ("up", None, [false, false]),
    ] {
        turned_to(&mut runner, &link("arp.mode"), mode);
        if let Some(degrees) = degrees {
            turned_to(&mut runner, &link("arp.degrees"), degrees);
        }
        assert!(runner.menu.focus_item_key(&link("pitch.mode")));
        let shown = shown_keys(&runner);
        let has = ["pitch.scale", "pitch.root"].map(|row| shown.contains(&link(row)));
        assert_eq!(has, rows, "{mode} {degrees:?}");
    }
    turned_to(&mut runner, &link("arp.mode"), "custom");
    turned_to(&mut runner, &link("pitch.root"), "D");
    assert_eq!(runner.layers[0].link.root, "D");
}

/// A knob bound to the decider hides the row open for editing only once that edit ends: turns still
/// reach it, and Main or Back then leaves the cursor on the next row shown.
#[test]
fn a_row_a_bound_knob_hides_stays_until_its_edit_ends() {
    for end in [
        json!({ "type": "encoder_press", "id": "main" }),
        json!({ "type": "button_a", "pressed": true }),
    ] {
        let mut runner = awake_runner();
        select_behavior(&mut runner, "raindrops");
        let row = |field: &str| format!("layers.0.build.raindrops.{field}");
        turned_to(&mut runner, &row("autoDropInterval"), "1");
        held(&mut runner, "button_fn", |runner| {
            device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
        });
        let step = row("spawnStep");
        assert!(runner.menu.focus_item_key(&step));
        press(&mut runner);
        device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "id": "aux1", "delta": -1 }),
        );
        assert_eq!(value(&runner, &row("autoDropInterval")).unwrap(), "0");
        let before = value(&runner, &step);
        turn_main(&mut runner, 1);
        assert!(runner.menu.state.editing);
        assert_eq!(runner.menu.current_key(), Some(step.as_str()));
        assert!(shown_keys(&runner).contains(&step));
        assert_ne!(value(&runner, &step), before);

        device_input(&mut runner, end);
        runner.snapshot().unwrap();
        assert!(!runner.menu.state.editing);
        assert!(!shown_keys(&runner).contains(&step));
        let next = row("splashRadius");
        assert_eq!(runner.menu.current_key(), Some(next.as_str()));
    }
}
