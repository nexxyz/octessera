use super::in_place_menu_actions::confirm_key;
use super::*;
use crate::timing_units::BAR_PULSES;

fn delayed_release_runner(midi: bool) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    let mut instrument = NativeInstrumentSlot::new(0);
    instrument.note_behavior = NoteBehavior::Hold;
    if midi {
        instrument.kind = InstrumentType::Midi;
        instrument.midi_enabled = true;
        instrument.midi_channel = 3;
        runner.test_set_midi_enabled(true);
    }
    runner.instruments[0] = instrument;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner
}

fn note_events(messages: &[RunnerMessage], midi: bool, note_on: bool) -> Vec<(u8, u8)> {
    routed_events(messages, midi)
        .iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { channel, note, .. } if note_on => Some((*channel, *note)),
            MusicalEvent::NoteOff { channel, note } if !note_on => Some((*channel, *note)),
            _ => None,
        })
        .collect()
}

/// Presses a held key and plays the layer's Off of its tile, so the note-off waits in the Link
/// delay queue.
fn sound_and_queue_release(runner: &mut NativeRunner, midi: bool) -> (u8, u8) {
    let pressed = device_input(runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    let notes = note_events(&pressed, midi, true);
    assert_eq!(notes.len(), 1, "midi {midi}");
    runner.layers[0].link.set_stamp(1, "1/2", 0);
    runner.layers[0].link.paint_tile(2, 3, 1);
    let released = layer_event(
        runner,
        0,
        (2, 3),
        platform_core::TileTriggerKind::Deactivate,
    );
    assert!(
        note_events(&released, midi, false).is_empty(),
        "midi {midi}"
    );
    assert!(!runner.delayed_link_events[0].is_empty(), "midi {midi}");
    notes[0]
}

fn assert_path_releases_the_queued_note(
    path: &str,
    prepare: impl Fn(&mut NativeRunner),
    run: impl Fn(&mut NativeRunner) -> Vec<RunnerMessage>,
) {
    for midi in [false, true] {
        let mut runner = delayed_release_runner(midi);
        prepare(&mut runner);
        let note = sound_and_queue_release(&mut runner, midi);
        let mut messages = run(&mut runner);
        messages.extend(runner.messages_with_snapshot().unwrap());
        assert_eq!(
            note_events(&messages, midi, false),
            vec![note],
            "{path}, midi {midi}"
        );
        assert_eq!(runner.held_keys.held_count(), 0, "{path}, midi {midi}");
    }
}

#[test]
pub(crate) fn behavior_change_releases_a_note_whose_note_off_was_delayed() {
    assert_path_releases_the_queued_note(
        "behavior change",
        |_| {},
        |runner| {
            runner.select_behavior("life").unwrap();
            Vec::new()
        },
    );
}

#[test]
pub(crate) fn restarting_a_layer_releases_a_note_whose_note_off_was_delayed() {
    assert_path_releases_the_queued_note(
        "reset",
        |_| {},
        |runner| {
            runner
                .execute_menu_action(crate::native_menu::NativeMenuAction::RestartActiveLayer)
                .unwrap();
            Vec::new()
        },
    );
}

/// A step's note, not a finger's, whose Off waits for its Delay: the armed external resync's
/// boundary releases it, as Stop does.
#[test]
pub(crate) fn external_resync_releases_a_step_note_whose_note_off_was_delayed() {
    for midi in [false, true] {
        let mut runner = delayed_release_runner(midi);
        runner.test_set_midi_enabled(true);
        runner.transport.sync_source = SyncSource::External;
        runner.stand_on(BAR_PULSES - 6);
        runner.start_clock_over(0, LayerClock::Behavior);
        runner.transport.current_ppqn_pulse = BAR_PULSES - 1;
        runner.transport.swung_ppqn_pulse = BAR_PULSES - 1;
        runner.transport.unplayed_pulse = BAR_PULSES;
        runner.count_in_time(0, LayerClock::Behavior);
        runner.transport.pending_resync = true;
        let on = platform_core::TileTriggerKind::Activate;
        let pressed = layer_event(&mut runner, 0, (2, 3), on);
        let notes = note_events(&pressed, midi, true);
        assert_eq!(notes.len(), 1, "midi {midi}");
        runner.layers[0].link.stamp_every_tile("1/2", 0);
        let off = platform_core::TileTriggerKind::Deactivate;
        let released = layer_event(&mut runner, 0, (2, 3), off);
        assert!(
            note_events(&released, midi, false).is_empty(),
            "midi {midi}"
        );
        assert!(!runner.delayed_link_events[0].is_empty(), "midi {midi}");

        let mut messages = runner
            .send(HostMessage::MidiRealtimeClock {
                pulses: 1,
                arrival: None,
            })
            .unwrap();
        assert!(!runner.transport.pending_resync);
        messages.extend(runner.messages_with_snapshot().unwrap());
        assert_eq!(note_events(&messages, midi, false), notes, "midi {midi}");
        assert_eq!(runner.held_keys.held_count(), 0, "midi {midi}");
    }
}

#[test]
pub(crate) fn clear_all_releases_a_note_whose_note_off_was_delayed() {
    assert_path_releases_the_queued_note(
        "clear all",
        |_| {},
        |runner| confirm_key(runner, "system.clearAll"),
    );
}

fn preset_load(payload: Value) -> HostMessage {
    HostMessage::RuntimeResult {
        result: crate::RuntimeStoreResult::LoadPresetResult {
            name: "Seq".into(),
            payload: Some(payload),
        },
    }
}

#[test]
fn a_good_preset_load_releases_held_notes_before_the_candidate_is_built() {
    for midi in [false, true] {
        let mut runner = delayed_release_runner(midi);
        let pressed = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
        let note = note_events(&pressed, midi, true)[0];
        let revision = runner.config_revision;

        let released = runner.drain_before_config_load(&preset_load(patch_with(
            &runner,
            json!({
                "runtimeConfig": { "activeBehavior": "sequencer" }
            }),
        )));

        assert_eq!(
            note_events(&released, midi, false),
            vec![note],
            "midi {midi}"
        );
        assert_eq!(runner.held_keys.held_count(), 0, "midi {midi}");
        assert_eq!(runner.active_behavior().id(), "keys", "midi {midi}");
        assert_eq!(runner.config_revision, revision, "midi {midi}");
    }
}

/// A Saved Copy loads as a preset does, so it drains the same way.
#[test]
fn a_good_saved_copy_load_releases_held_notes_before_the_candidate_is_built() {
    for midi in [false, true] {
        let mut runner = delayed_release_runner(midi);
        let pressed = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
        let note = note_events(&pressed, midi, true)[0];

        let released = runner.drain_before_config_load(&HostMessage::RuntimeResult {
            result: crate::RuntimeStoreResult::LoadSavedCopyResult {
                name: "copy-1".into(),
                payload: Some(patch_with(
                    &runner,
                    json!({ "runtimeConfig": { "activeBehavior": "sequencer" } }),
                )),
            },
        });

        assert_eq!(
            note_events(&released, midi, false),
            vec![note],
            "midi {midi}"
        );
        assert_eq!(runner.held_keys.held_count(), 0, "midi {midi}");
    }
}

#[test]
fn a_refused_preset_load_releases_nothing() {
    let mut runner = delayed_release_runner(false);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));

    let released = runner.drain_before_config_load(&preset_load(json!({ "kind": "nonsense" })));

    assert!(released.is_empty());
    assert_eq!(runner.held_keys.held_count(), 1);
}

#[derive(Default)]
struct OrderHost {
    inner: crate::tests::support::FakeHost,
    calls: Vec<&'static str>,
}

impl crate::HostAdapter for OrderHost {
    fn handle_tempo_anchor(
        &mut self,
        _anchor: &crate::protocol::TempoAnchor,
        _at: Option<std::time::Instant>,
    ) -> Result<(), crate::protocol::RuntimeAdapterError> {
        Ok(())
    }

    fn handle_musical_event(
        &mut self,
        event: &MusicalEvent,
        at: Option<std::time::Instant>,
    ) -> Result<(), crate::RuntimeAdapterError> {
        if matches!(event, MusicalEvent::NoteOff { .. }) {
            self.calls.push("note_off");
        }
        self.inner.handle_musical_event(event, at)
    }

    fn handle_platform_effect(
        &mut self,
        request: &crate::RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, crate::RuntimeAdapterError> {
        if matches!(request.effect, crate::RuntimePlatformEffect::MidiPanic) {
            self.calls.push("midi_panic");
        }
        self.inner.handle_platform_effect(request)
    }

    fn handle_audio_command(
        &mut self,
        command: &crate::RuntimeAudioCommand,
    ) -> Result<(), crate::RuntimeAdapterError> {
        self.inner.handle_audio_command(command)
    }

    fn handle_midi_message(
        &mut self,
        bytes: &[u8],
        at: Option<std::time::Instant>,
    ) -> Result<(), crate::RuntimeAdapterError> {
        self.inner.handle_midi_message(bytes, at)
    }

    fn silence_internal_audio(&mut self) -> Result<(), crate::RuntimeAdapterError> {
        self.inner.silence_internal_audio()
    }

    fn panic_external_midi(&mut self) -> Result<(), crate::RuntimeAdapterError> {
        self.inner.panic_external_midi()
    }
}

fn pressed_runtime(runner: &mut NativeRunner, host: &mut OrderHost) -> crate::PlaybackRuntime {
    let mut runtime = crate::PlaybackRuntime::new(crate::RuntimeConfig::default());
    runtime
        .dispatch_host_message_music_first(
            HostMessage::DeviceInput {
                input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
                request_snapshot: None,
            },
            runner,
            host,
        )
        .unwrap();
    assert_eq!(host.inner.musical_events.len(), 1);
    runtime
}

fn dispatch_load(
    runtime: &mut crate::PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut OrderHost,
    result: crate::RuntimeStoreResult,
) {
    runtime
        .dispatch_host_message_music_first(HostMessage::RuntimeResult { result }, runner, host)
        .unwrap();
}

#[test]
fn a_preset_load_sends_the_note_off_to_the_host_before_the_load_and_only_once() {
    let mut runner = delayed_release_runner(false);
    let mut host = OrderHost::default();
    let mut runtime = pressed_runtime(&mut runner, &mut host);
    let sequencer = patch_with(
        &runner,
        json!({
            "runtimeConfig": {
                "activeBehavior": "sequencer",
                "layers": [{ "build": { "behaviorId": "sequencer" } }]
            }
        }),
    );

    dispatch_load(
        &mut runtime,
        &mut runner,
        &mut host,
        crate::RuntimeStoreResult::LoadPresetResult {
            name: "Seq".into(),
            payload: Some(sequencer),
        },
    );

    assert_eq!(host.calls, ["note_off", "midi_panic"]);
    assert_eq!(runner.active_behavior().id(), "sequencer");
}

#[test]
fn a_load_that_prepares_but_fails_to_build_still_ends_the_notes_first() {
    let mut runner = delayed_release_runner(false);
    runner.audio_io.jack_audio_required = true;
    runner.audio_io.audio_outputs =
        crate::native_runner::AudioOutputSet::from_flags(false, true, false).unwrap();
    let mut host = OrderHost::default();
    let mut runtime = pressed_runtime(&mut runner, &mut host);

    let loaded = runtime.dispatch_host_message_music_first(
        HostMessage::RuntimeResult {
            result: crate::RuntimeStoreResult::LoadPresetResult {
                name: "Seq".into(),
                payload: Some(patch_with(
                    &runner,
                    json!({
                        "runtimeConfig": {
                            "activeBehavior": "sequencer",
                            "layers": [{ "build": { "behaviorId": "sequencer" } }]
                        }
                    }),
                )),
            },
        },
        &mut runner,
        &mut host,
    );

    assert!(loaded.is_ok());
    assert_eq!(host.calls.first(), Some(&"note_off"));
    assert_eq!(runner.active_behavior().id(), "keys");
}

#[test]
fn a_refused_default_load_sends_no_note_off() {
    let mut runner = delayed_release_runner(false);
    let mut host = OrderHost::default();
    let mut runtime = pressed_runtime(&mut runner, &mut host);

    dispatch_load(
        &mut runtime,
        &mut runner,
        &mut host,
        crate::RuntimeStoreResult::LoadDefaultResult {
            payload: Some(json!({ "kind": "nonsense" })),
        },
    );

    assert!(!host.calls.contains(&"note_off"));
    assert_eq!(runner.held_keys.held_count(), 1);
}

fn local_patch() -> Value {
    delayed_release_runner(false)
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap()
}

#[test]
fn a_default_load_the_restore_window_drops_releases_nothing() {
    let mut runner = delayed_release_runner(false);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    runner
        .send(HostMessage::RuntimeResult {
            result: super::user_data_restore::restore_status(
                crate::RuntimeUserDataRestorePhase::Succeeded,
            ),
        })
        .unwrap();
    assert!(runner.restore_rehydration_pending());
    let message = HostMessage::RuntimeResult {
        result: crate::RuntimeStoreResult::LoadDefaultResult {
            payload: Some(local_patch()),
        },
    };

    assert!(runner.drain_before_config_load(&message).is_empty());
    assert_eq!(runner.held_keys.held_count(), 1);
}

#[test]
fn a_default_load_the_restore_accepts_still_releases_the_notes() {
    let mut runner = delayed_release_runner(false);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    runner
        .send(HostMessage::RuntimeResult {
            result: super::user_data_restore::restore_status(
                crate::RuntimeUserDataRestorePhase::Succeeded,
            ),
        })
        .unwrap();
    runner.register_platform_request(&crate::RuntimePlatformRequest::new(
        crate::RuntimePlatformEffect::StoreLoadDefault,
        "child-1".into(),
        Some(2),
    ));
    let message = HostMessage::RuntimeResult {
        result: crate::RuntimeStoreResult::LoadDefaultResult {
            payload: Some(local_patch()),
        }
        .with_identity("child-1".into(), Some(2)),
    };

    assert!(!runner.drain_before_config_load(&message).is_empty());
    assert_eq!(runner.held_keys.held_count(), 0);
}

#[test]
fn a_factory_load_releases_held_notes_now_and_builds_on_the_next_deferred_pass() {
    let mut runner = delayed_release_runner(false);
    let pressed = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    let note = note_events(&pressed, false, true)[0];

    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    runner.begin_factory_load();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    runner.pending.pending_menu_apply = None;
    let now = runner.messages_with_snapshot().unwrap();

    assert_eq!(note_events(&now, false, false), vec![note]);
    assert_eq!(runner.active_behavior().id(), "keys");
    let later = runner.flush_pending_deferred_work_now().unwrap();
    assert_ne!(runner.active_behavior().id(), "keys");
    assert!(note_events(&later, false, false).is_empty());
}
