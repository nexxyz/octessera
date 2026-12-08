//! Every patch load stops playback as Stop does: the transport stops, the internal audio goes
//! silent, external MIDI gets one panic and every note its note-off, and every held Play FX, XY
//! latch, held key and Transpose ends, so nothing of the patch that was playing sounds on.
use super::device_driver::DeviceDriver;
use super::patch_load_scenario::{
    empty_patch, factory_device, factory_patch, panics, upgraded, Load, RELEASED_PRESETS,
    SCENARIO_PATCH,
};
use crate::protocol::{RuntimeStoreResult, RuntimeTransportState};
use serde_json::Value;

/// The MIDI notes still sounding after `events`: each note-on not yet ended by a note-off.
fn open_midi_notes(events: &[platform_core::MusicalEvent]) -> Vec<(u8, u8)> {
    let mut open = Vec::new();
    for event in events {
        match event {
            platform_core::MusicalEvent::NoteOn { channel, note, .. } => {
                open.push((*channel, *note))
            }
            platform_core::MusicalEvent::NoteOff { channel, note, .. } => {
                open.retain(|sounding| *sounding != (*channel, *note));
            }
            platform_core::MusicalEvent::Cc { .. } => {}
        }
    }
    open
}

fn load_named_preset(device: &mut DeviceDriver, preset: Value) {
    device.send_store_result(RuntimeStoreResult::LoadPresetResult {
        name: "P".into(),
        payload: Some(preset),
    });
    assert_eq!(device.snapshot()["display"]["toast"], "Loaded P");
}

/// Playing, a Transpose set, an XY latch and a held Play FX, through the device.
fn play_with_held_gestures(device: &mut DeviceDriver) {
    device.press_button("s");
    device.clock_pulses(24);
    device.select_musical_play_page(2);
    device.press_grid(2, 3);
    device.release_grid(2, 3);
    device.select_musical_play_page(1);
    device.hold_button("shift");
    device.press_grid(6, 6);
    device.release_grid(6, 6);
    device.release_button("shift");
    device.select_musical_play_page(0);
    device.press_grid(0, 7);
    device.clock_pulses(24);
    let runner = device.runner();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    assert!(
        runner.transpose.offsets.iter().any(|offset| *offset != 0),
        "Transpose was set"
    );
    assert!(runner.play_live.xy_latched);
    assert!(!runner.active_play_fx.is_empty());
    assert!(runner.held_keys.held_count() > 0);
}

#[test]
fn every_patch_load_stops_playback_and_ends_every_held_gesture() {
    let preset: Value = serde_json::from_str(RELEASED_PRESETS[1].1).unwrap();
    let scenario =
        crate::split_system_patch_documents(&serde_json::from_str(SCENARIO_PATCH).unwrap())
            .unwrap()
            .patch;
    for load in [
        Load::Preset,
        Load::Default,
        Load::Factory,
        Load::Empty,
        Load::Restore,
        Load::Bundle,
    ] {
        let mut device = factory_device();
        play_with_held_gestures(&mut device);
        let before = (
            device.output().silence_count,
            device.output().midi_panic_count,
            device.output().momentary_fx_stop_count,
        );

        let restored = match load {
            Load::Preset => {
                load_named_preset(&mut device, preset.clone());
                None
            }
            Load::Default => {
                device.send_store_result(RuntimeStoreResult::LoadDefaultResult {
                    payload: Some(scenario.clone()),
                });
                assert_eq!(device.snapshot()["display"]["toast"], "Patch loaded");
                None
            }
            Load::Factory => {
                factory_patch(&mut device);
                None
            }
            Load::Empty => {
                empty_patch(&mut device);
                None
            }
            Load::Restore => {
                let system = crate::split_system_patch_documents(&device.config_payload())
                    .unwrap()
                    .system;
                Some(device.restore(system, preset.clone()))
            }
            Load::Bundle => {
                let rehydrated = crate::user_data_bundle::apply_user_data_patch_and_preferences(
                    &device.config_payload(),
                    &upgraded(&preset),
                    &crate::user_data_bundle::UserPreferenceDelta::empty(),
                )
                .unwrap();
                let documents = crate::split_system_patch_documents(&rehydrated).unwrap();
                Some(device.restore(documents.system, documents.patch))
            }
        };

        let runner = device.runner();
        assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
        assert!(runner.active_play_fx.is_empty());
        assert!(!runner.play_live.xy_latched);
        assert!(!runner.xy.touch.active);
        assert_eq!(runner.held_keys.held_count(), 0);
        let transpose = &runner.transpose;
        assert!(
            transpose.offsets.iter().all(|offset| *offset == 0),
            "Transpose is reset"
        );
        assert!(transpose
            .selected
            .iter()
            .chain(&transpose.enabled)
            .all(|on| *on));
        let output = device.output();
        match restored {
            None => {
                assert!(
                    output.silence_count > before.0,
                    "the internal audio went silent"
                );
                assert_eq!(output.midi_panic_count, before.1 + 1, "one MIDI panic");
                assert!(
                    output.momentary_fx_stop_count > before.2,
                    "the held Play FX ended"
                );
            }
            Some(host) => {
                assert!(host.silence_calls > 0, "the internal audio went silent");
                assert_eq!(panics(&host.effects), 1, "one MIDI panic");
                assert!(host.audio_commands.iter().any(|command| matches!(
                    command,
                    crate::RuntimeAudioCommand::MomentaryFxStop { .. }
                )));
            }
        }
        assert_eq!(open_midi_notes(&output.midi_events), vec![]);
        let stops = output.momentary_fx_stop_count;
        device.release_grid(0, 7);
        assert_eq!(
            device.output().momentary_fx_stop_count,
            stops,
            "nothing left to end"
        );
    }
}
