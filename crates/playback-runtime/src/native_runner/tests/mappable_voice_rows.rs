//! Instrument rows a mapping may take: each follows a CC and a bound Aux turn like the rows in
//! `mappable_rows`, and a modulated number reaches the engine as a live parameter, never as a
//! slot reload; a mapped choice reloads the slot as its menu edit does.

use super::mappable_rows::{
    assert_aux_turn_steps_row, assert_cc_moves_row_to_both_ends, MappableRow,
};
use super::numeric_row_bindings::modulate_to_max;
use super::*;
use crate::native_menu::NativeMenuValue;

const ENV_FIELDS: [&str; 4] = ["attackMs", "decayMs", "sustainPct", "releaseMs"];

fn instrument_row(field: &str, setup: fn(&mut NativeRunner)) -> MappableRow {
    let key: &'static str = Box::leak(format!("instruments.0.{field}").into_boxed_str());
    MappableRow {
        key,
        row: key,
        setup,
    }
}

/// The Vel Sens, filter and envelope rows a voice shares, under `voice` (`fm`), with `extra`.
fn shaping_fields(voice: &str, envs: &[&str], extra: &[&str]) -> Vec<String> {
    let mut fields = [
        "amp.velocitySensitivityPct",
        "filter.envAmountPct",
        "filter.keyTrackingPct",
        "filter.type",
    ]
    .iter()
    .chain(extra)
    .map(|field| format!("{voice}.{field}"))
    .collect::<Vec<_>>();
    for env in envs {
        fields.extend(ENV_FIELDS.map(|field| format!("{voice}.{env}.{field}")));
    }
    fields
}

pub(super) fn assert_rows_follow_cc_and_aux(fields: &[String], setup: fn(&mut NativeRunner)) {
    for field in fields {
        let row = instrument_row(field, setup);
        assert_cc_moves_row_to_both_ends(&row);
        assert_aux_turn_steps_row(&row);
    }
}

/// A number row modulated to its top sends the engine that value on `path`, with no slot
/// reload; LFOs take only the live ones. A choice row reloads the slot.
pub(super) fn assert_modulated_rows_reach_the_engine(
    fields: &[String],
    setup: fn(&mut NativeRunner),
) {
    for field in fields {
        let key = format!("instruments.0.{field}");
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        setup(&mut runner);
        runner.rebuild_menu();
        let value = runner.menu.item_for_key(&key).map(|item| item.value);
        let commands = match value {
            Some(NativeMenuValue::Number { min, max, .. }) => {
                let mut deltas = std::collections::BTreeMap::new();
                runner.apply_param_binding_value(&key, json!(min), &mut deltas);
                modulate_to_max(
                    &mut runner,
                    numeric_binding(&key, f64::from(min), f64::from(max)),
                )
            }
            Some(NativeMenuValue::Enum { options, .. }) => {
                let mut binding = numeric_binding(&key, 0.0, (options.len() - 1) as f64);
                binding.kind = "enum".into();
                binding.options = options;
                let commands = modulate_to_max(&mut runner, binding);
                assert!(
                    commands.iter().any(|command| matches!(
                        command,
                        RuntimeAudioCommand::SetInstrumentSlot { .. }
                    )),
                    "{key} reloads its slot: {commands:?}"
                );
                continue;
            }
            other => panic!("{key}: {other:?}"),
        };
        let reloads = commands.iter().any(|command| {
            matches!(
                command,
                RuntimeAudioCommand::SetInstrumentSlot { .. }
                    | RuntimeAudioCommand::SetAudioConfig { .. }
            )
        });
        assert!(!reloads, "{key}: {commands:?}");
        let sent = commands.iter().any(|command| match command {
            RuntimeAudioCommand::SetFmParam { path, .. }
            | RuntimeAudioCommand::SetPluckParam { path, .. }
            | RuntimeAudioCommand::SetDrumParam { path, .. }
            | RuntimeAudioCommand::SetSampleBankParam { path, .. } => {
                path.rsplit('.').next() == field.rsplit('.').next()
            }
            _ => false,
        });
        assert!(sent, "{key}: {commands:?}");
        assert!(commands
            .iter()
            .all(|command| pi_audio_command_rejection(command).is_none()));
    }
}

fn fm(runner: &mut NativeRunner) {
    runner.instruments[0].kind = InstrumentType::Fm;
}

fn drum(runner: &mut NativeRunner) {
    runner.instruments[0].kind = InstrumentType::Drum;
}

/// A Drum kit's rows it shares with FM and Plucked.
fn drum_shared_fields() -> Vec<String> {
    [
        "amp.velocitySensitivityPct",
        "filter.envAmountPct",
        "filter.keyTrackingPct",
    ]
    .map(|field| format!("drum.{field}"))
    .to_vec()
}

/// A Drum kit's own rows: Filter Type, then the selected voice's Edit rows.
fn drum_fields() -> Vec<String> {
    ["filter.type"]
        .into_iter()
        .chain(
            [
                "tuneSemis",
                "sweepSemis",
                "sweepMs",
                "noiseMixPct",
                "levelPct",
            ]
            .map(|field| Box::leak(format!("voices.0.{field}").into_boxed_str()) as &str),
        )
        .map(|field| format!("drum.{field}"))
        .collect()
}

const DRUM_VEL_LEVELS: [&str; 3] = [
    "drum.velocityLevels.high",
    "drum.velocityLevels.medium",
    "drum.velocityLevels.low",
];

fn pluck(runner: &mut NativeRunner) {
    runner.instruments[0].kind = InstrumentType::Pluck;
}

fn fm_fields() -> Vec<String> {
    shaping_fields("fm", &["ampEnv", "filterEnv", "indexEnv"], &[])
}

fn pluck_fields() -> Vec<String> {
    shaping_fields("pluck", &["ampEnv", "filterEnv"], &["pickDepthPct"])
}

#[test]
fn fm_and_plucked_shape_rows_follow_cc_and_aux_turns() {
    assert_rows_follow_cc_and_aux(&fm_fields(), fm);
    assert_rows_follow_cc_and_aux(&pluck_fields(), pluck);
    assert_rows_follow_cc_and_aux(&drum_shared_fields(), drum);
}

#[test]
fn modulated_fm_and_plucked_shape_rows_reach_the_engine_live() {
    assert_modulated_rows_reach_the_engine(&fm_fields(), fm);
    assert_modulated_rows_reach_the_engine(&pluck_fields(), pluck);
    assert_modulated_rows_reach_the_engine(&drum_shared_fields(), drum);
    for field in fm_fields().iter().chain(&pluck_fields()) {
        let key = format!("instruments.0.{field}");
        assert!(
            !crate::native_runner::is_live_link_lfo_target_for_picker(&key),
            "{key}: envelopes, Vel Sens, Env Amount, Key Tracking and Filter Type are no LFO targets"
        );
    }
}

#[test]
fn drum_filter_type_voice_sweeps_noise_level_and_vel_levels_follow_cc_and_aux_turns() {
    let levels = DRUM_VEL_LEVELS.map(String::from);
    assert_rows_follow_cc_and_aux(&drum_fields(), drum);
    assert_rows_follow_cc_and_aux(&levels, drum);
    assert_modulated_rows_reach_the_engine(&drum_fields(), drum);
}

#[test]
fn modulated_drum_vel_levels_stay_in_the_runner() {
    for field in DRUM_VEL_LEVELS {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        drum(&mut runner);
        runner.rebuild_menu();
        let commands = modulate_to_max(
            &mut runner,
            numeric_binding(&format!("instruments.0.{field}"), 1.0, 127.0),
        );
        let level = field.rsplit('.').next().unwrap();
        assert_eq!(
            runner.instruments[0].drum_config["velocityLevels"][level],
            127
        );
        assert!(
            !commands.iter().any(|command| matches!(
                command,
                RuntimeAudioCommand::SetInstrumentSlot { .. }
                    | RuntimeAudioCommand::SetAudioConfig { .. }
            )),
            "{field}: {commands:?}"
        );
    }
}

fn sampler(runner: &mut NativeRunner) {
    runner.instruments[0].kind = InstrumentType::Sampler;
}

const SAMPLER_FOLLOWS: [&str; 2] = ["sample.followTranspose", "sample.followPitch"];
const SAMPLER_SLOT_ROWS: [&str; 2] = ["sample.slots.0.startPct", "sample.slots.0.loop"];

#[test]
fn sampler_follows_and_slot_start_and_loop_follow_cc_and_aux_turns() {
    let fields = SAMPLER_FOLLOWS
        .iter()
        .chain(&SAMPLER_SLOT_ROWS)
        .map(|field| field.to_string())
        .collect::<Vec<_>>();
    assert_rows_follow_cc_and_aux(&fields, sampler);
}

#[test]
fn modulated_sampler_follows_stay_in_the_runner_and_slot_rows_go_live_to_the_bank() {
    for field in SAMPLER_FOLLOWS.iter().chain(&SAMPLER_SLOT_ROWS) {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        sampler(&mut runner);
        runner.rebuild_menu();
        let key = format!("instruments.0.{field}");
        let mut binding = numeric_binding(&key, 0.0, 1.0);
        match runner.menu.item_for_key(&key).map(|item| item.value) {
            Some(NativeMenuValue::Bool { .. }) => binding.kind = "bool".into(),
            Some(NativeMenuValue::Enum { options, .. }) => {
                binding.kind = "enum".into();
                binding.max = Some((options.len() - 1) as f64);
                binding.options = options;
            }
            Some(NativeMenuValue::Number { min, max, .. }) => {
                binding.min = Some(f64::from(min));
                binding.max = Some(f64::from(max));
            }
            other => panic!("{key}: {other:?}"),
        }
        let commands = modulate_to_max(&mut runner, binding);
        let reloads = commands
            .iter()
            .any(|command| matches!(command, RuntimeAudioCommand::SetInstrumentSlot { .. }));
        assert!(!reloads, "{key}: {commands:?}");
        let live = commands.iter().any(|command| {
            matches!(command, RuntimeAudioCommand::SetSampleBankParam { path, .. } if path == *field)
        });
        assert_eq!(
            live,
            field.starts_with("sample.slots."),
            "{key}: {commands:?}"
        );
        assert!(commands
            .iter()
            .all(|command| pi_audio_command_rejection(command).is_none()));
    }
    for (field, value) in [
        ("sample.slots.0.startPct", "40"),
        ("sample.slots.0.loop", "pingpong"),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        sampler(&mut runner);
        runner.rebuild_menu();
        runner.outbox.drain_audio_commands();
        let key = format!("instruments.0.{field}");
        match value.parse::<i32>() {
            Ok(number) => assert!(runner.menu.set_number_value_for_key(&key, number)),
            Err(_) => assert!(runner.menu.set_enum_value_for_key(&key, value)),
        }
        runner.apply_or_schedule_menu_key(&key).unwrap();
        let commands = runner.outbox.drain_audio_commands();
        assert!(
            matches!(&commands[..], [RuntimeAudioCommand::SetSampleBankParam { path, .. }] if path == field),
            "a menu or Aux turn on {key} goes live too: {commands:?}"
        );
    }
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    sampler(&mut runner);
    runner.rebuild_menu();
    let mut deltas = std::collections::BTreeMap::new();
    runner.apply_param_binding_value(
        "instruments.0.sample.slots.0.loop",
        json!("forward"),
        &mut deltas,
    );
    assert_eq!(
        runner.instruments[0].sample_playback[0].loop_mode,
        "forward"
    );
    assert!(runner
        .menu
        .item_for_key("instruments.0.sample.slots.0.loopFadeMs")
        .is_some());
}

/// A Loop only loops in Note Mode hold: in oneshot a menu edit and a mapping both send the bank
/// `off` (0) while the slot keeps the chosen mode; in hold they send the mode.
#[test]
fn a_live_sample_loop_sends_off_unless_the_note_mode_is_hold() {
    use platform_core::NoteBehavior;
    let key = "instruments.0.sample.slots.0.loop";
    let sent = |commands: &[RuntimeAudioCommand]| {
        commands.iter().find_map(|command| match command {
            RuntimeAudioCommand::SetSampleBankParam { path, value, .. }
                if path == "sample.slots.0.loop" =>
            {
                Some(*value)
            }
            _ => None,
        })
    };
    for (mode, expected) in [(NoteBehavior::Oneshot, 0.0), (NoteBehavior::Hold, 2.0)] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        sampler(&mut runner);
        runner.instruments[0].note_behavior = mode;
        runner.rebuild_menu();
        runner.outbox.drain_audio_commands();
        assert!(runner.menu.set_enum_value_for_key(key, "pingpong"));
        runner.apply_or_schedule_menu_key(key).unwrap();
        let commands = runner.outbox.drain_audio_commands();
        assert_eq!(
            sent(&commands),
            Some(expected),
            "{mode:?} edit: {commands:?}"
        );
        assert_eq!(
            runner.instruments[0].sample_playback[0].loop_mode,
            "pingpong"
        );

        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        sampler(&mut runner);
        runner.instruments[0].note_behavior = mode;
        runner.rebuild_menu();
        let mut binding = numeric_binding(key, 0.0, 2.0);
        binding.kind = "enum".into();
        binding.options = vec!["off".into(), "forward".into(), "pingpong".into()];
        let commands = modulate_to_max(&mut runner, binding);
        assert_eq!(
            sent(&commands),
            Some(expected),
            "{mode:?} mapping: {commands:?}"
        );
        assert_eq!(
            runner.instruments[0].sample_playback[0].loop_mode,
            "pingpong"
        );
    }
}
/// Bus 1's first slot a delay in note mode.
fn note_delay(runner: &mut NativeRunner) {
    let mut deltas = std::collections::BTreeMap::new();
    for (key, value) in [
        ("mixer.buses.0.slot1.type", json!("delay")),
        ("mixer.buses.0.slot1.params.timeMode", json!("note")),
    ] {
        runner.apply_param_binding_value(key, value, &mut deltas);
    }
}

#[test]
fn delay_time_mode_and_time_note_follow_cc_and_aux_turns() {
    for key in [
        "mixer.buses.0.slot1.params.timeMode",
        "mixer.buses.0.slot1.params.timeNote",
    ] {
        let row = MappableRow {
            key,
            row: key,
            setup: note_delay,
        };
        assert_cc_moves_row_to_both_ends(&row);
        assert_aux_turn_steps_row(&row);
    }
}

#[test]
fn a_mapped_delay_time_note_reaches_the_delay_as_its_live_time() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    note_delay(&mut runner);
    runner.rebuild_menu();
    let key = "mixer.buses.0.slot1.params.timeNote";
    let Some(NativeMenuValue::Enum { options, .. }) =
        runner.menu.item_for_key(key).map(|item| item.value)
    else {
        panic!("{key} is no choice row");
    };
    let mut binding = numeric_binding(key, 0.0, (options.len() - 1) as f64);
    binding.kind = "enum".into();
    binding.options = options.clone();
    let commands = modulate_to_max(&mut runner, binding);
    let params = &runner.fx_buses[0].slots[0].params;
    assert_eq!(params["timeNote"], json!(options.last().unwrap()));
    let time_ms = params["timeMs"].as_f64().unwrap() as f32;
    assert!(
        commands.iter().any(|command| matches!(
            command,
            RuntimeAudioCommand::SetFxBusParam { bus_index: 0, slot_index: 0, param, value, .. }
                if *param == realtime_engine::synth::FxParamId::TimeMs && *value == time_ms
        )),
        "{commands:?}"
    );
    assert!(
        !commands
            .iter()
            .any(|command| matches!(command, RuntimeAudioCommand::SetFxBusSlot { .. })),
        "{commands:?}"
    );
}

#[test]
fn sampler_filter_and_envelope_rows_follow_cc_and_aux_turns_and_reach_the_bank_live() {
    let fields = shaping_fields("sample", &["ampEnv", "filterEnv"], &[]);
    assert_rows_follow_cc_and_aux(&fields, sampler);
    assert_modulated_rows_reach_the_engine(&fields, sampler);
    for field in fields.iter().filter(|field| !field.ends_with(".type")) {
        let key = format!("instruments.0.{field}");
        assert!(
            !crate::native_runner::is_live_link_lfo_target_for_picker(&key),
            "{key}"
        );
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        sampler(&mut runner);
        runner.rebuild_menu();
        runner.outbox.drain_audio_commands();
        let Some(NativeMenuValue::Number {
            value, min, max, ..
        }) = runner.menu.item_for_key(&key).map(|item| item.value)
        else {
            panic!("{key}");
        };
        let edited = if value == max { min } else { max };
        assert!(runner.menu.set_number_value_for_key(&key, edited));
        runner.apply_or_schedule_menu_key(&key).unwrap();
        let commands = runner.outbox.drain_audio_commands();
        assert!(
            matches!(&commands[..], [RuntimeAudioCommand::SetSampleBankParam { path, value, .. }]
                if path == field && *value == edited as f32),
            "a menu edit of {key} goes live too: {commands:?}"
        );
    }
}
