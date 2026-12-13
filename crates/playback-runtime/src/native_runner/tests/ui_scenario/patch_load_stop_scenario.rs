//! Every patch load stops playback as Stop does: the transport stops, the internal audio goes
//! silent, external MIDI gets one panic and every note its note-off, and every held Play FX, XY
//! latch, held key and Transpose ends, so nothing of the patch that was playing sounds on.
use super::device_driver::DeviceDriver;
use super::loaded_patch::upgraded;
use super::patch_load_scenario::{
    empty_patch, factory_device, factory_patch, panics, Load, RELEASED_PRESETS, SCENARIO_PATCH,
};
use super::visible_menu_driver::VisibleMenuDriver;
use crate::protocol::{RuntimeStoreResult, RuntimeTransportState, SampleEntry};
use serde_json::{json, Value};

const ALL_NOTES_OFF: u8 = 123;

/// Plays `events` into the MIDI notes still sounding: a note-on opens one, its note-off or the
/// channel's All Notes Off ends it.
fn play_midi(open: &mut Vec<(u8, u8)>, events: &[platform_core::MusicalEvent]) {
    for event in events {
        match *event {
            platform_core::MusicalEvent::NoteOn {
                channel,
                note,
                duration_ms: None,
                ..
            } => open.push((channel, note)),
            platform_core::MusicalEvent::NoteOn { .. } => {}
            platform_core::MusicalEvent::NoteOff { channel, note, .. } => {
                open.retain(|sounding| *sounding != (channel, note));
            }
            platform_core::MusicalEvent::Cc {
                channel,
                controller,
                ..
            } => {
                if controller == ALL_NOTES_OFF {
                    open.retain(|(sounding, _)| *sounding != channel);
                }
            }
        }
    }
}

fn load_named_preset(device: &mut DeviceDriver, preset: Value) {
    device.send_store_result(RuntimeStoreResult::LoadPresetResult {
        name: "P".into(),
        payload: Some(preset),
    });
    assert_eq!(device.snapshot()["display"]["toast"], "Loaded P");
}

/// Playing with I1 sending MIDI out, a Transpose set, an XY latch and a held Play FX, through the
/// device.
fn play_with_held_gestures(device: &mut DeviceDriver) {
    let mut config = device.config_payload();
    config["runtimeConfig"]["instruments"][0]["type"] = json!("midi");
    config["runtimeConfig"]["instruments"][0]["noteBehavior"] = json!("hold");
    config["runtimeConfig"]["instruments"][0]["midi"]["enabled"] = json!(true);
    device.apply_config_payload(config);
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
        let mut open = Vec::new();
        play_midi(&mut open, &device.output().midi_events);
        assert!(!open.is_empty(), "a MIDI note sounds before the load");
        let midi_before = device.output().midi_events.len();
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
                let mut preferences = crate::user_data_bundle::UserPreferenceDelta::empty();
                preferences
                    .values
                    .insert("displayBrightness".into(), json!(5));
                let rehydrated = crate::user_data_bundle::apply_user_data_patch_and_preferences(
                    &device.config_payload(),
                    &upgraded(&preset),
                    &preferences,
                )
                .unwrap();
                let documents = crate::split_system_patch_documents(&rehydrated).unwrap();
                let host = device.restore(documents.system, documents.patch);
                assert_eq!(
                    device.config_payload()["runtimeConfig"]["displayBrightness"],
                    5,
                    "the bundle's preference came back"
                );
                Some(host)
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
        play_midi(&mut open, &output.midi_events[midi_before..]);
        match &restored {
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
                // The runtime here only forwards the note-offs of notes it carried itself,
                // and the device played these through the runner alone; its one panic is
                // what ends them, as it ends every external note on a board.
                assert!(host
                    .midi_messages
                    .iter()
                    .all(|bytes| bytes[0] & 0xf0 != 0x90));
                open.clear();
            }
        }
        assert_eq!(open, vec![], "every MIDI note ended");
        let stops = output.momentary_fx_stop_count;
        device.release_grid(0, 7);
        assert_eq!(
            device.output().momentary_fx_stop_count,
            stops,
            "nothing left to end"
        );
    }
}

/// A patch load drops what the menu still had going for the old patch: a layer rename not yet
/// applied, an assign mode and the sample browser, so none of them lands in the loaded patch.
#[test]
fn a_patch_load_drops_a_pending_edit_the_assign_mode_and_the_sample_browser() {
    let mut device = factory_device();
    device.press_key("layers.0.link.triggerProbability.map");
    assert!(device.runner().grid_assign.is_some());
    {
        let mut menu = VisibleMenuDriver::new(&mut device);
        menu.back_to_root();
        menu.open_group("Shape");
        menu.open_group("I2");
        menu.open_group("Sampler >");
        menu.open_group("Edit");
        menu.activate_action("Browse");
    }
    device.respond_to_latest_sample_list_request(vec![SampleEntry {
        name: "kick.wav".into(),
        path: "samples/kick.wav".into(),
        is_dir: false,
    }]);
    assert!(device.runner().sample_browser.is_some());
    device.press_key("layers.0.name");
    device.turn_main(1);
    assert!(device.runner().pending.pending_menu_apply.is_some());

    let preset: Value = serde_json::from_str(RELEASED_PRESETS[1].1).unwrap();
    load_named_preset(&mut device, preset.clone());

    let runner = device.runner();
    assert!(runner.pending.pending_menu_apply.is_none());
    assert!(runner.grid_assign.is_none());
    assert!(runner.sample_browser.is_none());
    device.settle_deferred_work();
    assert_eq!(
        device.config_payload()["runtimeConfig"]["layers"][0]["name"],
        upgraded(&preset)["runtimeConfig"]["layers"][0]["name"]
    );
}
