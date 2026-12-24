//! A source flips a mode inside a step and another source moves a row that mode shows, hides or
//! replaces: what the row's setting plays, what an Aux turn on it answers, and what the menu shows
//! after the next frame, recorded in `mode_flips_golden.txt`.

use super::*;
use crate::native_runner::binding_specs::native_binding_from_spec;
use crate::native_runner::modulation::process_audio::audio_base_value;
use std::collections::BTreeMap;
use std::fmt::Write;

const GOLDEN: &str = include_str!("mode_flips_golden.txt");

type Settings = &'static [(&'static str, &'static str)];

/// The settings a case starts from, the mode X flips and the row Y moves.
const CASES: &[(Settings, &str, &str)] = &[
    (
        &[],
        "instruments.0.vibrato.rateMode",
        "instruments.0.vibrato.rateHz",
    ),
    (&[], "instruments.0.noteBehavior", "instruments.0.gateMs"),
    (
        &[],
        "instruments.0.type",
        "instruments.0.synth.ampEnv.releaseMs",
    ),
    (&[], "instruments.0.type", "instruments.0.glide.timeMs"),
    (&[], "instruments.0.mixer.route", "instruments.0.mixer.pan"),
    (
        &[("instruments.0.type", "sampler")],
        "instruments.0.sample.selectedSlot",
        "instruments.0.sample.slots.0.startPct",
    ),
    (
        &[("instruments.0.type", "sampler")],
        "instruments.0.sample.velocityLevelsEnabled",
        "instruments.0.sample.velocityLevels.low",
    ),
    (
        &[("instruments.0.type", "sampler")],
        "instruments.0.type",
        "instruments.0.sample.filterEnv.decayMs",
    ),
    (
        &[("instruments.0.type", "drum")],
        "instruments.0.drum.voice",
        "instruments.0.drum.voices.0.decayMs",
    ),
    (
        &[("mixer.buses.0.slot1.type", "delay")],
        "mixer.buses.0.slot1.type",
        "mixer.buses.0.slot1.delay.feedback",
    ),
    (
        &[("mixer.buses.0.slot1.type", "delay")],
        "mixer.buses.0.slot1.delay.timeMode",
        "mixer.buses.0.slot1.delay.timeMs",
    ),
    (
        &[
            ("mixer.buses.0.slot1.type", "tremolo"),
            ("mixer.buses.0.slot1.tremolo.rateMode", "note"),
        ],
        "mixer.buses.0.slot1.tremolo.phaseLock",
        "mixer.buses.0.slot1.tremolo.phaseDeg",
    ),
    (
        &[("mixer.master.slots.0.type", "eq")],
        "mixer.master.slots.0.type",
        "mixer.master.slots.0.eq.midQ",
    ),
    (
        &[("play.fx.type", "stutter")],
        "play.fx.type",
        "play.fx.stutter.rateHz",
    ),
    (
        &[("play.fx.type", "stutter")],
        "play.fx.stutter.rateMode",
        "play.fx.stutter.rateHz",
    ),
    (&[], "layers.0.link.scanMode", "layers.0.link.scanSections"),
    (
        &[],
        "layers.0.link.arp.mode",
        "layers.0.link.arp.octaveSpread",
    ),
    (
        &[],
        "layers.0.link.pitch.xSteps",
        "layers.0.link.pitch.xRestartEachSection",
    ),
    (
        &[("layers.0.link.x.velocity.enabled", "true")],
        "layers.0.link.x.velocity.enabled",
        "layers.0.link.x.velocity.from",
    ),
];

fn runner_in(settings: Settings) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        behavior_config: json!({ "quantize": "step" }),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.skip_startup_splash();
    for (key, value) in settings {
        if matches!(*value, "true" | "false") {
            runner.menu.set_bool_value_for_key(key, *value == "true");
        } else {
            runner.menu.set_enum_value_for_key(key, value);
        }
        runner.apply_or_schedule_menu_key(key).unwrap();
    }
    runner.rebuild_menu();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner
}

fn offered(runner: &NativeRunner) -> BTreeMap<String, NativeParamBinding> {
    let mut offered = Vec::new();
    offered_bindings(&runner.menu.browsable_root(), &mut offered);
    offered
        .into_iter()
        .map(|binding| (binding.key.clone(), native_binding_from_spec(binding)))
        .collect()
}

/// Taps the tile, which sounds with the next step, and plays up to and with that step.
fn play_tile(runner: &mut NativeRunner, (x, y): (usize, usize)) {
    let input = |kind| HostMessage::DeviceInput {
        input: json!({ "type": kind, "x": x, "y": y }),
        request_snapshot: Some(false),
    };
    runner.send_music_first(input("grid_press")).unwrap();
    for _ in 0..runner.step_pulses_for_layer(0) {
        internal_pulses(runner, 1);
    }
    runner.send_music_first(input("grid_release")).unwrap();
}

fn text(runner: &NativeRunner, key: &str) -> String {
    let row = runner.menu_row_value(key);
    row.unwrap_or_else(|| "no row".into())
}

fn trace_case((settings, mode, moved): &(Settings, &str, &str), text_out: &mut String) {
    // Both to the far end, the row alone, the mode back with the row, the row alone.
    let tiles = [(7, 5), (7, 2), (0, 4), (0, 3)];
    writeln!(text_out, "{mode} / {moved}").unwrap();
    for steps in 1..=tiles.len() {
        let played = || {
            let mut runner = runner_in(settings);
            let offered = offered(&runner);
            let binding = |key: &str| Some(offered.get(key).expect(key).clone());
            runner.layers[0].param_mods.x[0] = binding(mode);
            runner.layers[0].param_mods.y[0] = binding(moved);
            for tile in &tiles[..steps] {
                play_tile(&mut runner, *tile);
            }
            runner
        };
        let mut runner = played();
        let plays = audio_base_value(&runner, moved);
        let mut turned = played();
        turned.aux_bindings[0] = Some(NativeAuxBinding {
            turn_key: Some((*moved).into()),
            press_action: None,
        });
        turned.display.toast = None;
        device_input(
            &mut turned,
            json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
        );
        let answer = turned.display.toast.map(|toast| toast.message);
        runner.capture_display_scene().unwrap();
        writeln!(
            text_out,
            "  {steps}: plays {plays:?}, Aux {answer:?}, mode {}, row {}",
            text(&runner, mode),
            text(&runner, moved)
        )
        .unwrap();
    }
}

#[test]
fn a_row_moved_around_a_mode_flip_plays_answers_and_shows_as_recorded() {
    let mut actual = String::new();
    for case in CASES {
        trace_case(case, &mut actual);
    }
    assert_eq!(actual, GOLDEN.replace("\r\n", "\n"), "{actual}");
}
