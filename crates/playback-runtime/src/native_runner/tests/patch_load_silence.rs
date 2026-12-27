//! A patch load's Panic silences the internal audio, and both hosts' silence drops every engine
//! event queued before it; the bends the load puts back at center come after that silence.

use super::bend_strip::{bend_events, position, strip_runner};
use super::silence_fence::engine_messages_after_silences;
use super::*;
use realtime_engine::synth::bend_position;

fn bent_runner() -> NativeRunner {
    let mut runner = strip_runner();
    runner.instruments[0].bend_range = 12;
    assert!(runner
        .menu
        .set_number_value_for_key("instruments.0.bend", 50));
    runner
        .apply_or_schedule_menu_key("instruments.0.bend")
        .unwrap();
    let bent = runner.messages_without_snapshot().unwrap();
    assert_eq!(position(&bend_events(&bent)), Some(bend_position(6.0)));
    runner
}

pub(super) fn same_patch(runner: &NativeRunner) -> Value {
    runner
        .capture_config_snapshot()
        .into_local_patch_payload()
        .unwrap()
}

fn loaded(runner: &mut NativeRunner, result: RuntimeStoreResult) -> Vec<RunnerMessage> {
    let message = HostMessage::RuntimeResult { result };
    let mut messages = runner.drain_before_config_load(&message);
    messages.extend(runner.send(message).unwrap());
    messages.extend(runner.messages_without_snapshot().unwrap());
    messages
}

/// A preset, Saved Copy, default or factory load that keeps slot 0 internal puts its engine bend
/// back at center after the load's last silence, so the slot does not stay detuned.
#[test]
fn every_patch_load_centers_a_bent_internal_slot_after_its_panics_silence() {
    for path in ["preset", "saved copy", "default", "factory"] {
        let mut runner = bent_runner();
        let patch = same_patch(&runner);
        let messages = match path {
            "preset" => loaded(
                &mut runner,
                RuntimeStoreResult::LoadPresetResult {
                    name: "Same".into(),
                    payload: Some(patch),
                },
            ),
            "saved copy" => loaded(
                &mut runner,
                RuntimeStoreResult::LoadSavedCopyResult {
                    name: "copy-1".into(),
                    payload: Some(patch),
                },
            ),
            "default" => loaded(
                &mut runner,
                RuntimeStoreResult::LoadDefaultResult {
                    payload: Some(patch),
                },
            ),
            "factory" => {
                runner.begin_factory_load();
                let mut messages = runner.flush_pending_deferred_work_now().unwrap();
                messages.extend(runner.messages_without_snapshot().unwrap());
                messages
            }
            other => unreachable!("{other}"),
        };
        assert_eq!(runner.instruments[0].bend_pct, 0, "{path}: the load ran");
        assert!(
            messages.iter().any(|message| matches!(
                message,
                RunnerMessage::PlatformEffects { effects }
                    if effects.contains(&RuntimePlatformEffect::MidiPanic)
            )),
            "{path}: the load panics"
        );
        let played = engine_messages_after_silences(&messages);
        assert_eq!(
            position(&bend_events(&played)),
            Some(bend_position(0.0)),
            "{path}: {messages:?}"
        );
    }
}

/// A load's silence and Panic still waiting when the next pulse comes, as when the snapshot after
/// a load fails, go out first in that pulse too, so the bends the Panic puts back at center are
/// not dropped with what came before the silence.
#[test]
fn a_pulse_sends_a_waiting_silence_and_panic_before_the_bends_they_recenter() {
    let mut runner = bent_runner();
    runner.stop_cutting_every_sound();
    let panic = runner.midi_panic_effect();
    runner.outbox.push_platform_effect(panic);
    let messages = internal_pulses(&mut runner, 0);
    assert!(
        matches!(messages.first(), Some(RunnerMessage::SilenceInternalAudio)),
        "{messages:?}"
    );
    assert!(
        matches!(
            messages.get(1),
            Some(RunnerMessage::PlatformEffects { effects })
                if effects == &[RuntimePlatformEffect::MidiPanic]
        ),
        "{messages:?}"
    );
    let played = engine_messages_after_silences(&messages);
    assert_eq!(
        position(&bend_events(&played)),
        Some(bend_position(0.0)),
        "{messages:?}"
    );
}

fn wait_silence_and_panic(runner: &mut NativeRunner) {
    runner.stop_cutting_every_sound();
    let panic = runner.midi_panic_effect();
    runner.outbox.push_platform_effect(panic);
}

fn silence_and_panic_lead(messages: &[RunnerMessage]) -> bool {
    matches!(messages.first(), Some(RunnerMessage::SilenceInternalAudio))
        && matches!(
            messages.get(1),
            Some(RunnerMessage::PlatformEffects { effects })
                if effects == &[RuntimePlatformEffect::MidiPanic]
        )
}

fn sounds_note_on(messages: &[RunnerMessage]) -> bool {
    engine_messages_after_silences(messages)
        .iter()
        .any(|message| {
            matches!(message, RunnerMessage::MusicalEvents { events }
                if events.iter().any(|event| matches!(event, MusicalEvent::NoteOn { .. })))
        })
}

/// A Notes In note that comes while a silence and Panic still wait goes out after them, so the
/// silence does not drop it.
#[test]
fn a_notes_in_note_sounds_after_a_waiting_silence_and_panic() {
    let mut runner = strip_runner();
    runner.test_set_midi_enabled(true);
    runner.midi.notes_in = true;
    wait_silence_and_panic(&mut runner);
    let messages = runner
        .send_midi_note(crate::MidiNote {
            channel: 0,
            note: 60,
            velocity: 100,
        })
        .unwrap();
    assert!(silence_and_panic_lead(&messages), "{messages:?}");
    assert!(sounds_note_on(&messages), "{messages:?}");
}

/// A single step's notes while a silence and Panic still wait go out after them.
#[test]
fn a_single_step_sounds_after_a_waiting_silence_and_panic() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    for tile in 0..8 {
        device_input(
            &mut runner,
            json!({ "type": "grid_press", "x": tile, "y": 0 }),
        );
        device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": tile, "y": 0 }),
        );
    }
    wait_silence_and_panic(&mut runner);
    runner.transport.transport = RuntimeTransportState::Paused;
    runner.display.ui.fn_held = true;
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    assert!(silence_and_panic_lead(&messages), "{messages:?}");
    assert!(sounds_note_on(&messages), "{messages:?}");
}
