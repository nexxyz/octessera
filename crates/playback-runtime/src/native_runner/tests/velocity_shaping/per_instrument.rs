//! Every instrument has its own Vel Scale and Vel Curve, on every path that plays it.

use super::super::delay_stamps::scan_with_stamps;
use super::super::in_place_menu_actions::confirm_key;
use super::super::looper::looper_mode_and_step;
use super::super::midi_note_in::{
    audio, keyboard_runner, playing_looper, send_note, tile_notes, MIDI_SLOT,
};
use super::*;
use crate::native_menu::{NativeMenuAction, PlatformAction};
use platform_core::VelocityShape;

const SCALE: &str = "instruments.0.velocityScalePct";

fn velocities(messages: &[RunnerMessage]) -> Vec<u8> {
    audio(messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { velocity, .. } => Some(velocity),
            _ => None,
        })
        .collect()
}

fn shapes(runner: &NativeRunner) -> [VelocityShape; 2] {
    [0, 1].map(|slot| runner.instruments[slot].velocity_shape)
}

/// Two synths, a Sampler, a Drum and a MIDI Inst.: the pair of one leaves the others alone.
#[test]
fn a_pair_shapes_only_its_own_instrument() {
    let mut runner = keyboard_runner("keys");
    for slot in [0, 1] {
        runner.instruments[slot].kind = InstrumentType::Synth;
    }
    runner.rebuild_menu();
    set_menu(&mut runner, SCALE, json!(50));
    set_menu(&mut runner, "instruments.1.velocityCurve", json!("hard"));
    for (live_slot, expected) in [(0, 48), (1, 73)] {
        runner.layers[0].link.live_slot = live_slot;
        runner.refresh_all_layer_links();
        assert_eq!(tapped_velocity(&mut runner, 2, 3), expected, "{live_slot}");
    }
}

#[test]
fn every_instrument_type_shows_the_pair_once_and_keeps_it_through_a_type_change() {
    let mut runner = synth_keys();
    runner.rebuild_menu();
    set_menu(&mut runner, SCALE, json!(50));
    set_menu(&mut runner, "instruments.0.velocityCurve", json!("soft"));
    let set = runner.instruments[0].velocity_shape;
    for kind in [
        "fm",
        "pluck",
        "drum",
        "sampler",
        "midi",
        "midi_drum",
        "synth",
    ] {
        super::super::tempo_modulation::set_menu_enum(&mut runner, "instruments.0.type", kind);
        assert_eq!(runner.instruments[0].velocity_shape, set, "{kind}");
        assert_eq!(runner.menu.number_for_key(SCALE), Some(50), "{kind}");
        assert_eq!(
            runner
                .menu
                .value_for_key("instruments.0.velocityCurve")
                .as_deref(),
            Some("soft"),
            "{kind}"
        );
    }
}

#[test]
fn clone_copies_the_pair_and_reset_and_defaults_put_it_back() {
    let mut runner = synth_keys();
    runner.instruments[1].kind = InstrumentType::None;
    runner.rebuild_menu();
    set_menu(&mut runner, SCALE, json!(50));
    set_menu(&mut runner, "instruments.0.velocityCurve", json!("hard"));
    let set = runner.instruments[0].velocity_shape;
    let fresh = VelocityShape::default();
    confirm_key(&mut runner, "instruments.0.clone");
    assert_eq!(shapes(&runner), [set, set]);
    confirm_key(&mut runner, "instruments.0.typeDefaults");
    assert_eq!(shapes(&runner), [fresh, set]);
    assert_eq!(runner.menu.number_for_key(SCALE), Some(100));
    confirm_key(&mut runner, "instruments.1.reset");
    assert_eq!(shapes(&runner), [fresh, fresh]);
}

#[test]
fn a_saved_patch_brings_the_pair_back() {
    let mut runner = synth_keys();
    runner.rebuild_menu();
    set_menu(&mut runner, SCALE, json!(35));
    set_menu(&mut runner, "instruments.0.velocityCurve", json!("hard"));
    let saved = runner.config_payload();
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_config_payload(saved).unwrap();
    assert_eq!(shapes(&loaded), shapes(&runner));
    assert_ne!(shapes(&loaded)[0], shapes(&loaded)[1]);
}

/// A Looper stores the tile's intensity, so each replay takes the pair as it is then.
#[test]
fn a_looper_replay_plays_under_the_pair_of_its_instrument() {
    let mut runner = playing_looper();
    let note = tile_notes()[0];
    assert_eq!(velocities(&send_note(&mut runner, [0x90, note, 80])), [80]);
    send_note(&mut runner, [0x80, note, 0]);
    super::super::in_place_menu_actions::press_key(&mut runner, "layers.0.build.looper.toggleMode");
    assert_eq!(looper_mode_and_step(&runner).0, "play");
    set_menu(&mut runner, SCALE, json!(50));
    let replayed = velocities(&internal_pulses(&mut runner, 192));
    assert!(!replayed.is_empty());
    assert!(
        replayed.iter().all(|velocity| *velocity == 40),
        "{replayed:?}"
    );
}

/// A scan's delayed hit and a live press's ratchets alike: every copy takes the pair.
#[test]
fn delay_and_retrig_copies_play_under_the_pair_of_their_instrument() {
    for (scale, expected) in [(100, 96), (50, 48)] {
        let mut runner = scan_with_stamps(ScanLanes::Poly, 1, 0);
        runner.layers[0].link.set_stamp(1, "1/2", 2);
        runner.rebuild_menu();
        set_menu(&mut runner, SCALE, json!(scale));
        let scanned = velocities(&internal_pulses(&mut runner, 24));
        assert_eq!(scanned, [expected; 3], "scan");

        let mut runner = synth_keys();
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.wait_a_step_before_the_first();
        runner.layers[0].link.set_stamp(1, "1/2", 2);
        runner.layers[0].link.paint_tile(2, 3, 1);
        runner.rebuild_menu();
        set_menu(&mut runner, SCALE, json!(scale));
        let press = json!({ "type": "grid_press", "x": 2, "y": 3 });
        let mut live = velocities(&device_input(&mut runner, press));
        let pulses = runner.layer_step_rate_pulses(0);
        live.extend(velocities(&internal_pulses(&mut runner, pulses - 1)));
        assert_eq!(live, [expected; 3], "live");
    }
}

#[test]
fn a_notes_thru_key_goes_out_under_the_pair_of_the_midi_slot() {
    let mut runner = keyboard_runner("keys");
    runner.layers[0].link.live_slot = MIDI_SLOT;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    let sent = |runner: &mut NativeRunner| {
        let messages = send_note(runner, [0x90, 60, 80]);
        send_note(runner, [0x80, 60, 0]);
        super::super::midi_note_in::midi(&messages)
            .into_iter()
            .find_map(|event| match event {
                MusicalEvent::NoteOn { velocity, .. } => Some(velocity),
                _ => None,
            })
    };
    set_menu(&mut runner, SCALE, json!(50));
    assert_eq!(sent(&mut runner), Some(80), "another slot's pair");
    set_menu(
        &mut runner,
        &format!("instruments.{MIDI_SLOT}.velocityScalePct"),
        json!(50),
    );
    assert_eq!(sent(&mut runner), Some(40));
}

#[test]
fn a_drum_preview_plays_under_the_pair() {
    let mut runner = synth_keys();
    runner.instruments[0].kind = InstrumentType::Drum;
    runner.rebuild_menu();
    set_menu(&mut runner, SCALE, json!(50));
    runner
        .execute_menu_action(NativeMenuAction::PlatformEffect(
            PlatformAction::DrumPreview { slot: 0, voice: 4 },
        ))
        .unwrap();
    let events = runner
        .messages_with_snapshot()
        .unwrap()
        .into_iter()
        .find_map(|message| match message {
            RunnerMessage::PadEvents { events } => Some(events),
            _ => None,
        })
        .unwrap();
    assert_eq!(events[0].hit().unwrap().velocity, 50);
}

#[test]
fn a_cc_moves_the_pair_without_an_engine_command() {
    let mut runner = synth_keys();
    runner.rebuild_menu();
    let _ = runner.messages_with_snapshot().unwrap();
    runner.layers[0].param_mods.x[0] = Some(super::super::binding_fixtures::number_binding(
        SCALE,
        "Vel Scale",
        0.0,
        200.0,
        5.0,
    ));
    let pressed = device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 0 }));
    assert_eq!(runner.instruments[0].velocity_shape.scale_pct, 200);
    assert!(!pressed
        .iter()
        .any(|message| matches!(message, RunnerMessage::AudioCommands { .. })));
}
