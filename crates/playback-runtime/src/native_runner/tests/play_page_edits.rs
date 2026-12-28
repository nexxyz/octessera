//! Every Play page and grid shortcut that sets a menu row does so as a turn of that row: a CC, the
//! XY pad or a mapping slot that holds the row lets go, and the row stays where the press put it.

use super::midi_note_in::press_play;
use super::step_landing::pulse_by_pulse;
use super::tempo_modulation::{map_cc, set_menu_enum};
use super::*;
use crate::native_runner::modulation::source::{ModulationAxis, ModulationSourceId};
use PlayMode::{Launch, Lfo, Mix, Pan, Rate, Route, Tempo, TriggerGate};

const L2_GATE: &str = "layers.1.link.triggerProbabilityMode";
const FX_SOURCE: &str = "mixer.buses.0.slot1.duck.source";
const SHIFT: &[&str] = &["button_shift"];
const SHIFT_FN: &[&str] = &["button_shift", "button_fn"];

/// What is held, the page in view, the tile, the row it sets, where in its range a source holds the
/// row before, and where the press puts it.
type Press = (
    &'static [&'static str],
    PlayMode,
    (usize, usize),
    &'static str,
    f64,
    &'static str,
);

const PRESSES: &[Press] = &[
    (&[], Mix, (0, 7), "instruments.0.mixer.volume", 0.2, "100"),
    (SHIFT, Mix, (0, 7), "mixer.buses.0.volume", 0.2, "100"),
    (&[], Pan, (0, 0), "instruments.0.mixer.pan", 1.0, "0"),
    (&[], Pan, (0, 1), "mixer.buses.0.pan", 1.0, "0"),
    (
        &[],
        Route,
        (0, 0),
        "instruments.0.mixer.route",
        1.0,
        "direct",
    ),
    (
        &[],
        Route,
        (1, 4),
        "instruments.1.mixer.route",
        0.0,
        "fx_bus_4",
    ),
    (&[], Route, (2, 7), FX_SOURCE, 1.0, "I3"),
    (&[], Tempo, (7, 6), "transport.bpm", 1.0, "120"),
    (&[], Tempo, (0, 1), "transport.swingA", 1.0, "1"),
    (&[], Tempo, (0, 0), "transport.swingB", 1.0, "1"),
    (&[], Lfo, (0, 0), "linkLfos.0.enabled", 0.0, "true"),
    (&[], Lfo, (3, 0), "linkLfos.0.period", 1.0, "1/2"),
    (SHIFT, Lfo, (1, 0), "linkLfos.0.depthPct", 1.0, "15"),
    (&[], Rate, (2, 0), "algorithmStep", 1.0, "1/16"),
    (&[], Rate, (2, 1), "layers.1.algorithmStep", 1.0, "1/16"),
    (SHIFT, Rate, (2, 0), "layers.0.link.scanUnit", 1.0, "1/16"),
    (
        &[],
        Launch,
        (5, 0),
        "layers.0.link.scanDirection",
        1.0,
        "forward",
    ),
    (&[], TriggerGate, (2, 1), L2_GATE, 0.0, "full"),
    (&[], TriggerGate, (0, 1), L2_GATE, 1.0, "zero"),
    (&[], TriggerGate, (7, 0), L2_GATE, 0.0, "full"),
    (SHIFT, TriggerGate, (2, 0), L2_GATE, 0.0, "full"),
    (SHIFT_FN, Mix, (0, 1), L2_GATE, 0.0, "full"),
    (SHIFT_FN, Mix, (0, 1), L2_GATE, 1.0, "zero"),
];

/// What the menu row `key` holds, a number or a choice.
fn shown(runner: &NativeRunner, key: &str) -> Option<String> {
    let number = || {
        runner
            .menu
            .number_for_key(key)
            .map(|value| value.to_string())
    };
    runner.menu.value_for_key(key).or_else(number)
}

fn runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    for slot in 0..3 {
        set_menu_enum(&mut runner, &format!("instruments.{slot}.type"), "synth");
    }
    runner.select_layer_behavior(0, "sequencer").unwrap();
    runner.select_layer_behavior(1, "life").unwrap();
    for layer in 2..LAYER_COUNT {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    runner.rebuild_menu();
    set_menu_enum(&mut runner, "layers.0.link.scanMode", "scanning");
    set_menu_enum(&mut runner, "layers.0.link.changeAt", "step");
    set_menu_enum(&mut runner, "layers.1.link.changeAt", "step");
    set_menu_enum(&mut runner, "instruments.1.mixer.route", "fx_bus_1");
    set_menu_enum(&mut runner, "mixer.buses.0.slot1.type", "duck");
    set_menu_enum(&mut runner, "play.launch.launchAt", "step");
    runner.catch_up_menu();
    runner
}

#[test]
fn a_press_takes_a_held_row_over_and_it_stays_as_pressed() {
    let sources = [
        ModulationSourceId::midi_cc(0).unwrap(),
        ModulationSourceId::play_x(),
        ModulationSourceId::layer_axis(7, ModulationAxis::X, 0).unwrap(),
    ];
    for &(buttons, page, (x, y), key, held_at, pressed) in PRESSES {
        for (index, source) in sources.into_iter().enumerate() {
            let case = format!("{buttons:?} {page:?} ({x}, {y}) under source {index}");
            let mut runner = runner();
            if key.starts_with("linkLfos") {
                super::in_place_menu_actions::press_key(
                    &mut runner,
                    "linkLfos.0.target.instruments.3.mixer.volume",
                );
            }
            // The selected layer's Step Rate row is mapped under its layer's own key.
            let mapped = match key {
                "algorithmStep" => "layers.0.algorithmStep",
                _ => key,
            };
            map_cc(&mut runner, 0, mapped);
            let binding = runner.midi_cc_mappings[0].target.clone().unwrap();
            match index {
                0 => {}
                1 => runner.xy.x_binding = Some(binding.clone()),
                _ => {
                    runner.layers[7].param_mods.x[0] = Some(binding.clone());
                }
            }
            runner.set_runtime_source_input(source, binding, held_at);
            runner.process_dirty_modulation_step(true).unwrap();
            runner.catch_up_menu();
            assert!(runner.modulation_process.has_source(source), "{case}");
            assert_ne!(
                shown(&runner, key).as_deref(),
                Some(pressed),
                "{case}: held"
            );

            runner.active_play_mode = ActivePlayMode::Page(page);
            for button in buttons {
                device_input(&mut runner, json!({ "type": button, "pressed": true }));
            }
            grid_tap(&mut runner, x, y);
            for button in buttons {
                device_input(&mut runner, json!({ "type": button, "pressed": false }));
            }
            let stays = |runner: &mut NativeRunner, when: &str| {
                runner.catch_up_menu();
                let now = shown(runner, key);
                assert_eq!(now.as_deref(), Some(pressed), "{case}: {when}");
            };
            stays(&mut runner, "pressed");
            assert!(!runner.modulation_process.has_source(source), "{case}");
            runner.process_modulation_step(true).unwrap();
            stays(&mut runner, "recomposed");
            press_play(&mut runner);
            pulse_by_pulse(&mut runner, 200);
            stays(&mut runner, "played");
            press_play(&mut runner);
            press_play(&mut runner);
            stays(&mut runner, "paused and played");
        }
    }
}
