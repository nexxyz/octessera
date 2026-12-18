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

fn same_patch(runner: &NativeRunner) -> Value {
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
