use super::audio_restart_persistence::{back, press, turn};
use super::in_place_menu_actions::press_key;
use super::*;
use crate::native_runner::modulation::source::ModulationSourceId;
use crate::{MidiControlChange, MidiControlChangeBatch};

const VELOCITY_TARGET: &str = "midiCc.0.target.instruments.0.velocityScalePct";
const MODE: &str = "layers.0.link.triggerProbabilityMode";

fn midi_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner
}

/// Sends incoming MIDI bytes the way a host drain does: parsed, then batched per tick.
fn send_cc_bytes(runner: &mut NativeRunner, messages: &[[u8; 3]]) {
    let mut batch = MidiControlChangeBatch::default();
    for bytes in messages {
        batch.push(MidiControlChange::parse(bytes).expect("a Control Change"));
    }
    for change in batch {
        runner.send(change.into()).unwrap();
    }
    runner.catch_up_menu();
}

fn toast(runner: &NativeRunner) -> String {
    runner.display.toast.as_ref().unwrap().message.clone()
}

fn velocity(runner: &NativeRunner) -> u16 {
    runner.instruments[0].velocity_shape.scale_pct
}

fn map_velocity_to_cc1(runner: &mut NativeRunner) {
    press_key(runner, VELOCITY_TARGET);
    assert_eq!(
        runner.midi_cc_mappings[0]
            .target
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("instruments.0.velocityScalePct")
    );
}

fn switch_on(runner: &mut NativeRunner, key: &str) {
    press_key(runner, key);
    turn(runner, 1);
    press(runner);
}

fn set_menu_number(runner: &mut NativeRunner, key: &str, value: i32) {
    assert!(runner.menu.set_number_value_for_key(key, value), "{key}");
    runner.apply_or_schedule_menu_key(key).unwrap();
}

#[test]
fn learn_takes_the_next_cc_and_its_channel() {
    let mut runner = midi_runner();
    press_key(&mut runner, "midiCc.2.learn");
    assert_eq!(toast(&runner), "CC3: send a CC");

    send_cc_bytes(&mut runner, &[[0xB4, 74, 99]]);

    assert_eq!(toast(&runner), "CC3: learned CC 74 ch 5");
    assert_eq!(runner.midi_cc_mappings[2].cc, 74);
    assert_eq!(runner.midi_cc_mappings[2].channel, 5);
    assert_eq!(runner.menu.number_for_key("midiCc.2.cc"), Some(74));
    assert_eq!(
        runner.menu.value_for_key("midiCc.2.channel").as_deref(),
        Some("5")
    );
    assert!(runner.midi_cc_learn.is_none());

    send_cc_bytes(&mut runner, &[[0xB0, 10, 1]]);
    assert_eq!(runner.midi_cc_mappings[2].cc, 74, "learn takes one CC only");
}

#[test]
fn back_or_the_timeout_cancels_learn() {
    let mut runner = midi_runner();
    press_key(&mut runner, "midiCc.0.learn");
    back(&mut runner);
    assert_eq!(toast(&runner), "Learn canceled");
    assert!(runner.menu.focus_item_key("midiCc.0.learn"));
    send_cc_bytes(&mut runner, &[[0xB0, 74, 99]]);
    assert_eq!(runner.midi_cc_mappings[0].cc, 1);

    press_key(&mut runner, "midiCc.0.learn");
    let expires_at = runner.midi_cc_learn.unwrap().expires_at;
    assert_eq!(
        runner.next_display_state_deadline_after(None),
        Some(expires_at),
        "the timeout wakes the display"
    );
    runner.midi_cc_learn.as_mut().unwrap().expires_at = Instant::now();
    runner.messages_with_snapshot().unwrap();
    assert_eq!(toast(&runner), "Learn canceled");
    assert!(runner.midi_cc_learn.is_none());
}

#[test]
fn a_cc_moves_its_target_through_the_range_and_invert() {
    let mut runner = midi_runner();
    map_velocity_to_cc1(&mut runner);
    let base = velocity(&runner);

    send_cc_bytes(&mut runner, &[[0xB0, 1, 0]]);
    assert_eq!(velocity(&runner), 0);
    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);
    assert_eq!(velocity(&runner), 200);
    assert_ne!(base, 200);

    set_menu_number(&mut runner, "midiCc.0.target.rangeMin", 50);
    set_menu_number(&mut runner, "midiCc.0.target.rangeMax", 150);
    assert_eq!(
        velocity(&runner),
        150,
        "a new range reshapes the held value"
    );
    send_cc_bytes(&mut runner, &[[0xB0, 1, 0]]);
    assert_eq!(velocity(&runner), 50);

    switch_on(&mut runner, "midiCc.0.invert");
    assert!(runner.midi_cc_mappings[0].target.as_ref().unwrap().invert);
    assert_eq!(velocity(&runner), 150, "invert flips the held value");
    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);
    assert_eq!(velocity(&runner), 50);
}

#[test]
fn a_channel_slot_ignores_other_channels_and_any_hears_them_all() {
    let mut runner = midi_runner();
    map_velocity_to_cc1(&mut runner);
    runner.midi_cc_mappings[0].channel = 3;

    send_cc_bytes(&mut runner, &[[0xB0, 1, 0]]);
    assert_ne!(velocity(&runner), 0, "channel 1 is not channel 3");
    send_cc_bytes(&mut runner, &[[0xB2, 1, 0]]);
    assert_eq!(velocity(&runner), 0);

    runner.midi_cc_mappings[0].channel = 0;
    send_cc_bytes(&mut runner, &[[0xBF, 1, 127]]);
    assert_eq!(velocity(&runner), 200);
    send_cc_bytes(&mut runner, &[[0xBF, 2, 0]]);
    assert_eq!(velocity(&runner), 200, "another CC number is ignored");
}

#[test]
fn a_burst_in_one_tick_applies_only_its_last_value() {
    let mut runner = midi_runner();
    map_velocity_to_cc1(&mut runner);
    let calls = runner.modulation_process_calls;

    send_cc_bytes(&mut runner, &[[0xB0, 1, 0], [0xB0, 1, 64], [0xB0, 1, 127]]);

    assert_eq!(velocity(&runner), 200);
    assert_eq!(runner.modulation_process_calls, calls + 1);
}

#[test]
fn cc_64_is_the_exact_middle_of_the_range() {
    let mut runner = midi_runner();
    map_velocity_to_cc1(&mut runner);
    for (value, expected) in [(0, 0), (64, 100), (127, 200)] {
        send_cc_bytes(&mut runner, &[[0xB0, 1, value]]);
        assert_eq!(velocity(&runner), expected, "CC {value}");
    }
}

#[test]
fn an_option_target_waits_a_quarter_option_past_the_middle() {
    let mut runner = midi_runner();
    press_key(&mut runner, &format!("midiCc.0.target.{MODE}"));
    let options = runner.midi_cc_mappings[0]
        .target
        .as_ref()
        .unwrap()
        .options
        .clone();
    assert!(options.len() >= 2, "{options:?}");
    let mode = |runner: &NativeRunner| {
        runner.layers[0]
            .link
            .trigger_probability_mode
            .wire_name()
            .to_string()
    };
    let last = (options.len() - 1) as f64;
    let cc_at = |options_up: f64| {
        let normalized = options_up / last;
        (0..=127u8)
            .find(|value| {
                let share = if *value <= 64 {
                    f64::from(*value) / 128.0
                } else {
                    0.5 + f64::from(value - 64) / 126.0
                };
                share >= normalized
            })
            .unwrap()
    };

    send_cc_bytes(&mut runner, &[[0xB0, 1, 0]]);
    assert_eq!(mode(&runner), options[0]);
    send_cc_bytes(&mut runner, &[[0xB0, 1, cc_at(0.6)]]);
    assert_eq!(mode(&runner), options[0], "just past the middle keeps it");
    send_cc_bytes(&mut runner, &[[0xB0, 1, cc_at(0.8)]]);
    assert_eq!(mode(&runner), options[1]);
    send_cc_bytes(&mut runner, &[[0xB0, 1, cc_at(0.4)]]);
    assert_eq!(
        mode(&runner),
        options[1],
        "just back past the middle keeps it"
    );
    send_cc_bytes(&mut runner, &[[0xB0, 1, cc_at(0.2)]]);
    assert_eq!(mode(&runner), options[0]);
}

#[test]
fn a_second_claim_on_an_exclusive_target_is_rejected() {
    let mut runner = midi_runner();
    press_key(&mut runner, &format!("midiCc.0.target.{MODE}"));
    assert!(runner.midi_cc_mappings[0].target.is_some());

    press_key(&mut runner, &format!("midiCc.1.target.{MODE}"));

    assert_eq!(
        toast(&runner),
        "Already on another control. Clear that first."
    );
    assert!(runner.midi_cc_mappings[1].target.is_none());
}

#[test]
fn disabled_midi_ignores_control_changes_and_learn() {
    let mut runner = midi_runner();
    map_velocity_to_cc1(&mut runner);
    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);
    runner.test_set_midi_enabled(false);

    send_cc_bytes(&mut runner, &[[0xB0, 1, 0]]);
    assert_eq!(velocity(&runner), 200);

    press_key(&mut runner, "midiCc.0.learn");
    assert_eq!(toast(&runner), "Learn: MIDI is off");
    assert!(runner.midi_cc_learn.is_none());
}

#[test]
fn mappings_round_trip_through_a_saved_patch_and_load_without_input() {
    let mut runner = midi_runner();
    map_velocity_to_cc1(&mut runner);
    set_menu_number(&mut runner, "midiCc.0.target.rangeMax", 120);
    switch_on(&mut runner, "midiCc.0.invert");
    set_menu_number(&mut runner, "midiCc.0.cc", 74);
    assert!(runner.menu.set_enum_value_for_key("midiCc.0.channel", "16"));
    runner
        .apply_or_schedule_menu_key("midiCc.0.channel")
        .unwrap();
    send_cc_bytes(&mut runner, &[[0xBF, 74, 40]]);
    let saved = runner.config_payload();
    assert_eq!(
        saved["runtimeConfig"]["midiCcMappings"][0]["cc"],
        json!(74),
        "{saved}"
    );
    let payload = portable_patch_payload_for_save(&saved).unwrap();

    let mut loaded = midi_runner();
    loaded
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadPresetResult {
                name: "CC".into(),
                payload: Some(payload),
            },
        })
        .unwrap();

    let mapping = &loaded.midi_cc_mappings[0];
    assert_eq!((mapping.cc, mapping.channel), (74, 16));
    let target = mapping.target.as_ref().unwrap();
    assert_eq!(target.key, "instruments.0.velocityScalePct");
    assert_eq!(target.user_max, Some(120.0));
    assert!(target.invert);
    assert_eq!(mapping.last_value, None);
    assert!(!loaded
        .modulation_process
        .has_source(super::super::modulation::source::ModulationSourceId::midi_cc(0).unwrap()));
    assert_eq!(loaded.menu.number_for_key("midiCc.0.cc"), Some(74));
    assert_eq!(
        loaded.menu.value_for_key("midiCc.0.channel").as_deref(),
        Some("16")
    );
    assert_eq!(loaded.midi_cc_mappings[1], runner.midi_cc_mappings[1]);

    let before = velocity(&loaded);
    send_cc_bytes(&mut loaded, &[[0xB0, 74, 0]]);
    assert_eq!(velocity(&loaded), before, "channel 16 only");
    send_cc_bytes(&mut loaded, &[[0xBF, 74, 0]]);
    assert_eq!(velocity(&loaded), 120, "inverted: CC 0 gives Range Max");
}

#[test]
fn reset_all_controllers_lets_go_on_its_channel_only_and_keeps_the_value() {
    let mut runner = midi_runner();
    map_velocity_to_cc1(&mut runner);
    runner.midi_cc_mappings[0].channel = 3;
    let source = ModulationSourceId::midi_cc(0).unwrap();

    send_cc_bytes(&mut runner, &[[0xB2, 1, 0]]);
    assert_eq!(velocity(&runner), 0);
    send_cc_bytes(&mut runner, &[[0xB0, 121, 0]]);
    assert!(
        runner.modulation_process.has_source(source),
        "another channel's reset is ignored"
    );
    send_cc_bytes(&mut runner, &[[0xB2, 121, 0]]);
    assert_eq!(velocity(&runner), 0);
    assert_eq!(runner.midi_cc_mappings[0].last_value, None);
    assert!(!runner.modulation_process.has_source(source));

    runner.midi_cc_mappings[0].channel = 0;
    send_cc_bytes(&mut runner, &[[0xBF, 1, 127]]);
    assert_eq!(velocity(&runner), 200);
    send_cc_bytes(&mut runner, &[[0xB5, 121, 0]]);
    assert_eq!(velocity(&runner), 200);
    assert!(
        !runner.modulation_process.has_source(source),
        "an any-channel slot hears every reset"
    );
}

#[test]
fn learn_ignores_all_sound_off_reset_all_controllers_all_notes_off_and_mode_changes() {
    let mut runner = midi_runner();
    press_key(&mut runner, "midiCc.2.learn");
    send_cc_bytes(
        &mut runner,
        &[
            [0xB4, 120, 0],
            [0xB4, 121, 0],
            [0xB4, 123, 0],
            [0xB4, 124, 0],
            [0xB4, 127, 0],
        ],
    );
    assert!(runner.midi_cc_learn.is_some());
    assert_eq!(runner.midi_cc_mappings[2].cc, 3);
    send_cc_bytes(&mut runner, &[[0xB4, 74, 9]]);
    assert_eq!(runner.midi_cc_mappings[2].cc, 74);
}

/// The CC row steps over 120, 121 and 123-127 in the direction it turns, turning back at the top
/// (129, AT): no slot can wait on them.
#[test]
fn the_cc_row_skips_the_reserved_numbers() {
    let mut runner = midi_runner();
    let key = "midiCc.0.cc";
    for (turned_to, lands_on) in [(119, 119), (120, 122), (123, 128), (121, 119), (127, 128)] {
        set_menu_number(&mut runner, key, turned_to);
        assert_eq!(
            runner.midi_cc_mappings[0].cc, lands_on,
            "turned to {turned_to}"
        );
        assert_eq!(runner.menu.number_for_key(key), Some(lands_on.into()));
    }
}

#[test]
fn a_menu_edit_takes_a_cc_held_play_fx_row_back() {
    let mut runner = midi_runner();
    let key = "play.fx.freeze.mixPct";
    runner.menu.set_enum_value_for_key("play.fx.type", "freeze");
    runner.apply_or_schedule_menu_key("play.fx.type").unwrap();
    runner.make_deferred_work_due_now();
    let _ = runner.flush_deferred_menu_apply().unwrap();
    assert!(
        runner.play_fx_selected.params.contains_key("mixPct"),
        "{:?}",
        runner.play_fx_selected
    );
    press_key(&mut runner, &format!("midiCc.0.target.{key}"));
    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);
    assert_eq!(runner.play_fx_selected.params["mixPct"], 100);

    set_menu_number(&mut runner, key, 30);
    assert_eq!(runner.play_fx_selected.params["mixPct"], 30);
    let source = ModulationSourceId::midi_cc(0).unwrap();
    assert!(!runner.modulation_process.has_source(source));
}

fn send_bytes(runner: &mut NativeRunner, bytes: &[u8]) {
    runner
        .send(MidiControlChange::parse(bytes).expect("expression").into())
        .unwrap();
}

fn map_velocity_to(runner: &mut NativeRunner, cc: i32) {
    set_menu_number(runner, "midiCc.0.cc", cc);
    map_velocity_to_cc1(runner);
}

#[test]
fn the_cc_row_offers_pb_and_at_and_pitch_bend_moves_a_target_over_14_bits() {
    let mut runner = midi_runner();
    set_menu_number(&mut runner, "midiCc.0.cc", 128);
    press_key(&mut runner, "midiCc.0.target.instruments.0.bend");
    assert_eq!(runner.midi_cc_mappings[0].cc, 128);
    assert_eq!(
        crate::native_menu::format_values::format_display_value(Some("midiCc.0.cc"), 128),
        "PB"
    );
    let source = ModulationSourceId::midi_cc(0).unwrap();
    let mut held_at = |lsb: u8, msb: u8| {
        send_cc_bytes(&mut runner, &[[0xE0, lsb, msb]]);
        runner.modulation_process.held_normalized(source).unwrap()
    };
    let first = held_at(0, 64);
    let second = held_at(1, 64);
    let third = held_at(0x7F, 64);
    assert!(
        first < second && second < third,
        "the low seven bits count: {first} {second} {third}"
    );
    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);
    assert_eq!(
        runner.modulation_process.held_normalized(source),
        Some(third),
        "CC 1 is not the PB slot's"
    );
}

#[test]
fn channel_pressure_moves_an_at_slot_and_learn_takes_pb_and_at() {
    let mut runner = midi_runner();
    map_velocity_to(&mut runner, 129);
    send_bytes(&mut runner, &[0xD0, 0]);
    assert_eq!(velocity(&runner), 0);
    send_bytes(&mut runner, &[0xD0, 127]);
    assert!(velocity(&runner) > 0);

    press_key(&mut runner, "midiCc.1.learn");
    send_cc_bytes(&mut runner, &[[0xE2, 0, 64]]);
    assert_eq!(toast(&runner), "CC2: learned PB ch 3");
    assert_eq!(runner.midi_cc_mappings[1].cc, 128);
    press_key(&mut runner, "midiCc.1.learn");
    send_bytes(&mut runner, &[0xD1, 40]);
    assert_eq!(toast(&runner), "CC2: learned AT ch 2");
    assert_eq!(runner.midi_cc_mappings[1].cc, 129);
}
