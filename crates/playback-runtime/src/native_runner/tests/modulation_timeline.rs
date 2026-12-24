//! Every modulation source at once on the factory patch: LFOs on a synth, mixer, bus, bus FX,
//! global FX and tempo parameter, two LFOs on one key, a CC riding one LFO's key, CCs on a mixer,
//! bus FX and behavior setting, a layer axis and the XY pad, with LFOs retargeted, reshaped and
//! switched off and on mid-run. Pins what the engine hears pulse by pulse and what the patch and
//! menu hold after.

use super::factory_timeline::assert_pinned;
use super::in_place_menu_actions::press_key;
use super::*;
use std::fmt::Write;
use std::time::{Duration, Instant};

const PULSES: u32 = 96;
const BEHAVIOR_KEY: &str = "layers.2.build.looper.lengthSteps";
const WATCHED_KEYS: [&str; 10] = [
    "instruments.0.synth.osc2.pulseWidthPct",
    "instruments.0.synth.filter.cutoffHz",
    "mixer.buses.0.slot1.delay.mixPct",
    "transport.bpm",
    "instruments.1.mixer.volume",
    "instruments.2.mixer.pan",
    "instruments.3.mixer.volume",
    "mixer.buses.0.slot1.delay.feedback",
    "mixer.buses.0.volume",
    BEHAVIOR_KEY,
];

/// Points LFO `slot` at `key` and sets it going through its menu rows, as the hardware does.
fn lfo(runner: &mut NativeRunner, slot: usize, key: &str, period: &str) {
    press_key(runner, &format!("linkLfos.{slot}.target.{key}"));
    assert_eq!(
        runner.link_lfos[slot]
            .target
            .as_ref()
            .map(|target| target.key.as_str()),
        Some(key)
    );
    let mut out = String::new();
    edit(
        runner,
        &mut out,
        "",
        &format!("linkLfos.{slot}.period"),
        json!(period),
    );
    edit(
        runner,
        &mut out,
        "",
        &format!("linkLfos.{slot}.depthPct"),
        json!(60),
    );
    edit(
        runner,
        &mut out,
        "",
        &format!("linkLfos.{slot}.enabled"),
        json!(true),
    );
    assert!(runner.link_lfos[slot].enabled, "LFO {slot}");
}

fn map_cc(runner: &mut NativeRunner, slot: usize, binding: NativeParamBinding) {
    let mapping = &mut runner.midi_cc_mappings[slot];
    mapping.cc = 20 + slot as u8;
    mapping.channel = 0;
    mapping.target = Some(binding);
}

fn cc(runner: &mut NativeRunner, slot: usize, value: u8) -> Vec<RunnerMessage> {
    runner
        .send(HostMessage::MidiControlChange {
            channel: 0,
            controller: 20 + slot as u8,
            value,
            detail: 0,
        })
        .unwrap()
}

/// Edits menu row `key` to `value` as a turn and press would, and records what it sends.
fn edit(runner: &mut NativeRunner, out: &mut String, label: &str, key: &str, value: Value) {
    runner.catch_up_menu();
    match value {
        Value::Number(number) => {
            runner
                .menu
                .set_number_value_for_key(key, number.as_i64().unwrap() as i32);
        }
        Value::Bool(on) => {
            runner.menu.set_bool_value_for_key(key, on);
        }
        Value::String(option) => {
            runner.menu.set_enum_value_for_key(key, &option);
        }
        _ => unreachable!(),
    }
    runner.apply_or_schedule_menu_key(key).unwrap();
    record(out, label, runner.messages_without_snapshot().unwrap());
}

fn record(out: &mut String, label: &str, messages: Vec<RunnerMessage>) {
    let commands = messages
        .into_iter()
        .filter_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => Some(commands),
            _ => None,
        })
        .flatten()
        .map(|command| match command {
            RuntimeAudioCommand::SetAudioConfig { revision, .. } => {
                format!("SetAudioConfig {revision}")
            }
            command => format!("{command:?}"),
        })
        .collect::<Vec<_>>();
    if !commands.is_empty() {
        writeln!(out, "{label}: {}", commands.join(" | ")).unwrap();
    }
}

fn modulation_timeline() -> String {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    runner.midi.enabled = true;
    runner.xy.smoothing_ms = 0;
    lfo(&mut runner, 1, "instruments.1.mixer.volume", "1/16");
    lfo(
        &mut runner,
        2,
        "mixer.master.slots.0.compressor.mixPct",
        "1/4",
    );
    lfo(&mut runner, 3, "mixer.buses.0.volume", "1/2");
    lfo(&mut runner, 4, "transport.bpm", "1/1");
    lfo(&mut runner, 5, "mixer.buses.0.slot1.delay.mixPct", "1/8");
    lfo(&mut runner, 6, "instruments.1.mixer.volume", "1/2");
    map_cc(
        &mut runner,
        0,
        number_binding(
            "instruments.0.synth.osc2.pulseWidthPct",
            "Pulse Width",
            5.0,
            95.0,
            1.0,
        ),
    );
    map_cc(
        &mut runner,
        1,
        numeric_binding("instruments.2.mixer.pan", 0.0, 32.0),
    );
    map_cc(
        &mut runner,
        2,
        fx_binding("mixer.buses.0.slot1.delay.feedback", 0.0, 95.0, 1.0),
    );
    map_cc(&mut runner, 3, numeric_binding(BEHAVIOR_KEY, 1.0, 64.0));
    runner.layers[0].param_mods.x[0] =
        Some(numeric_binding("instruments.3.mixer.volume", 0.0, 100.0));
    runner.xy.x_binding = Some(numeric_binding("instruments.1.mixer.volume", 0.0, 100.0));
    let _ = runner.outbox.drain_audio_commands();

    let mut out = String::new();
    let start = Instant::now();
    runner.display.transients.set_test_now(start);
    for pressed in [true, false] {
        let messages = device_input(
            &mut runner,
            json!({ "type": "button_s", "pressed": pressed }),
        );
        record(&mut out, "play", messages);
    }
    let pulse_time = Duration::from_secs_f64(60.0 / (runner.transport.bpm * 24.0));
    let mut bpm = runner.clock_bpm();
    for pulse in 0..PULSES {
        for step in 0..4 {
            let now = start + pulse_time * pulse + pulse_time * step / 4;
            runner.display.transients.set_test_now(now);
            let messages = internal_pulses(&mut runner, u32::from(step == 0));
            record(&mut out, &format!("{pulse}.{step}"), messages);
            if runner.clock_bpm() != bpm {
                bpm = runner.clock_bpm();
                writeln!(out, "{pulse}.{step} bpm {bpm}").unwrap();
            }
        }
        match pulse {
            8 | 40 => {
                for slot in 0..4 {
                    let messages = cc(&mut runner, slot, (pulse as u8 * 3 + slot as u8 * 29) % 128);
                    record(&mut out, &format!("{pulse} cc{slot}"), messages);
                }
            }
            20 => {
                runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
                let messages =
                    device_input(&mut runner, json!({ "type": "grid_press", "x": 6, "y": 2 }));
                record(&mut out, "20 xy", messages);
            }
            30 => edit(
                &mut runner,
                &mut out,
                "30 edit",
                "instruments.0.synth.osc2.pulseWidthPct",
                json!(33),
            ),
            50 => {
                press_key(
                    &mut runner,
                    "linkLfos.2.target.instruments.0.synth.filter.cutoffHz",
                );
                record(
                    &mut out,
                    "50 retarget",
                    runner.messages_without_snapshot().unwrap(),
                );
                edit(
                    &mut runner,
                    &mut out,
                    "50 depth",
                    "linkLfos.2.depthPct",
                    json!(90),
                );
                edit(
                    &mut runner,
                    &mut out,
                    "50 period",
                    "linkLfos.2.period",
                    json!("1/8"),
                );
            }
            55 => edit(
                &mut runner,
                &mut out,
                "55 off",
                "linkLfos.5.enabled",
                json!(false),
            ),
            65 => edit(
                &mut runner,
                &mut out,
                "65 on",
                "linkLfos.5.enabled",
                json!(true),
            ),
            70 => edit(
                &mut runner,
                &mut out,
                "70 edit",
                "mixer.buses.0.volume",
                json!(80),
            ),
            60 => {
                let messages = device_input(
                    &mut runner,
                    json!({ "type": "grid_release", "x": 6, "y": 2 }),
                );
                record(&mut out, "60 xy", messages);
            }
            _ => {}
        }
    }
    let messages = runner.send(HostMessage::TransportStop).unwrap();
    record(&mut out, "stop", messages);
    let patch = runner.patch_payload().unwrap();
    for key in WATCHED_KEYS {
        writeln!(
            out,
            "menu {key} = {:?} saved {}",
            runner.menu.number_for_key(key),
            patch_value(&patch, key)
        )
        .unwrap();
    }
    out
}

/// The patch value at a dotted modulation key, read through the patch's own layout.
fn patch_value(patch: &Value, key: &str) -> Value {
    let config = &patch["runtimeConfig"];
    let parts = key.split('.').collect::<Vec<_>>();
    let found = match parts.as_slice() {
        ["layers", index, "build", behavior, field] => {
            &config["layers"][index.parse::<usize>().unwrap()]["build"][*behavior][*field]
        }
        ["transport", field] => &config["transport"][*field],
        ["mixer", "buses", index, "volume"] => {
            &config["mixer"]["buses"][index.parse::<usize>().unwrap()]["volumePct"]
        }
        ["mixer", "buses", index, rest @ ..] => rest.iter().fold(
            &config["mixer"]["buses"][index.parse::<usize>().unwrap()],
            |value, part| &value[*part],
        ),
        ["instruments", index, rest @ ..] => rest.iter().fold(
            &config["instruments"][index.parse::<usize>().unwrap()],
            |value, part| &value[*part],
        ),
        _ => &Value::Null,
    };
    found.clone()
}

#[test]
fn every_modulation_source_plays_its_pinned_timeline() {
    assert_pinned(
        &modulation_timeline(),
        include_str!("fixtures/modulation_timeline.txt"),
    );
}
