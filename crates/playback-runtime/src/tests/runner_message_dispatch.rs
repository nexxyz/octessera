use super::support::{canonical_oled_snapshot, set_runtime_playing, snapshot_message, FakeHost};
use crate::{
    CoreRunner, HostMessage, PlaybackRuntime, RunnerMessage, RuntimeConfig, RuntimePlatformEffect,
    SyncSource,
};
use serde_json::json;

#[test]
fn host_effect_results_round_trip_back_into_runner() {
    struct EffectRunner;

    impl CoreRunner for EffectRunner {
        fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
            match message {
                HostMessage::TransportPulseStep { .. } => {
                    Ok(vec![RunnerMessage::PlatformEffects {
                        effects: vec![RuntimePlatformEffect::StoreListPresets],
                    }])
                }
                HostMessage::RuntimeResult { result } => {
                    let mut snapshot = canonical_oled_snapshot("round trip");
                    snapshot["roundTrip"] = serde_json::to_value(result).unwrap();
                    Ok(vec![snapshot_message(snapshot)])
                }
                _ => Ok(vec![]),
            }
        }

        fn send_system_store_result(
            &mut self,
            _message: HostMessage,
        ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
            Ok((Vec::new(), None))
        }
    }

    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = EffectRunner;
    let mut host = FakeHost::default();
    set_runtime_playing(&mut runtime, &mut host);

    runtime.advance(500, &mut runner, &mut host).unwrap();

    assert_eq!(host.effects, vec![RuntimePlatformEffect::StoreListPresets]);
    assert!(runtime.last_snapshot().is_some_and(|snapshot| {
        snapshot["roundTrip"]
            == json!({
                "type": "identified",
                "requestId": "platform-1",
                "revision": null,
                "result": {
                    "type": "list_presets_result",
                    "names": ["Factory", "Live Set"]
                }
            })
            && snapshot["oledFrameRevision"]
                .as_u64()
                .is_some_and(|revision| revision > 0)
    }));
}

#[test]
fn dispatch_consumes_native_runtime_config_publication() {
    struct ConfigRunner;

    impl CoreRunner for ConfigRunner {
        fn send(&mut self, _message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
            Ok(vec![RunnerMessage::RuntimeConfigChanged {
                config: RuntimeConfig {
                    bpm: 93.5,
                    sync_source: SyncSource::External,
                    midi_clock_out_enabled: true,
                    midi_out_enabled: true,
                    midi_out_internal_channels: u16::MAX,
                    midi_echo_guard: true,
                },
            }])
        }

        fn send_system_store_result(
            &mut self,
            _message: HostMessage,
        ) -> Result<(Vec<RunnerMessage>, Option<crate::RuntimeStoreResult>), String> {
            Ok((Vec::new(), None))
        }
    }

    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut runner = ConfigRunner;
    let mut host = FakeHost::default();

    runtime
        .dispatch(
            crate::RuntimeDispatchInput::HostMessage(HostMessage::DeviceInput {
                input: json!({ "type": "other" }),
                request_snapshot: None,
            }),
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert_eq!(
        runtime.config(),
        &RuntimeConfig {
            bpm: 93.5,
            sync_source: SyncSource::External,
            midi_clock_out_enabled: true,
            midi_out_enabled: true,
            midi_out_internal_channels: u16::MAX,
            midi_echo_guard: true,
        }
    );
}
