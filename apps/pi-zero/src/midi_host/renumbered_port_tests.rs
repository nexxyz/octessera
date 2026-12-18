//! A remembered MIDI port that comes back under a new ALSA address, end to end: the board's
//! connection worker answers the runtime's picks and port lists, and a real runner marks the
//! port in its lists and does not call it unplugged.

use super::drain_tests::TestHost;
use super::MidiHost;
use playback_runtime::{
    HostMessage, NativeRunner, NativeRunnerConfig, PlaybackRuntime, RuntimeConfig,
    RuntimePlatformEffect, RuntimePlatformRequest, RuntimeTransportState, SyncSource,
};
use serde_json::{json, Value};
use std::sync::Arc;

const SAVED_OUT: &str = "name:Synth 20:0";
const SAVED_IN: &str = "name:Keys:Keys MIDI 1 20:0";
const LISTED_OUT: &str = "name:Synth 24:0";
const LISTED_IN: &str = "name:Keys:Keys MIDI 1 24:0";

struct Board {
    host: MidiHost,
    playback: PlaybackRuntime,
    runner: NativeRunner,
    adapter: TestHost,
}

impl Board {
    /// A board whose System remembers the ports at their old address, under external Sync, and
    /// whose hub listed them again under client 24.
    fn renumbered() -> Self {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mut payload = runner.test_config_payload();
        payload["runtimeConfig"]["midi"]["enabled"] = true.into();
        payload["runtimeConfig"]["midi"]["outId"] = SAVED_OUT.into();
        payload["runtimeConfig"]["midi"]["inId"] = SAVED_IN.into();
        payload["runtimeConfig"]["midi"]["syncMode"] = "external".into();
        runner.apply_config_payload(payload).unwrap();
        runner.skip_startup_splash();
        let mut host = MidiHost::new(Arc::new(|_| {}), false);
        host.set_test_backend(
            ["Synth 24:0".to_string()],
            ["Keys:Keys MIDI 1 24:0".to_string()],
            [Ok(()), Ok(())],
        );
        Self {
            host,
            playback: PlaybackRuntime::new(RuntimeConfig {
                sync_source: SyncSource::External,
                ..RuntimeConfig::default()
            }),
            runner,
            adapter: TestHost::default(),
        }
    }

    /// Hands the runtime's MIDI requests to the worker and its answers back to the runtime.
    fn ask(&mut self, effects: impl IntoIterator<Item = RuntimePlatformEffect>) {
        for effect in effects {
            let request = RuntimePlatformRequest::new(effect, "midi".into(), Some(1));
            assert!(self.host.request(&request));
        }
        self.host.sync_worker();
        for message in self.host.drain_results() {
            self.dispatch(message);
        }
    }

    fn dispatch(&mut self, message: HostMessage) {
        self.playback
            .dispatch_host_message(message, &mut self.runner, &mut self.adapter)
            .unwrap();
    }

    fn snapshot(&mut self) -> Value {
        let messages = self.runner.messages_with_snapshot().unwrap();
        self.playback
            .dispatch_runner_messages(messages, &mut self.runner, &mut self.adapter)
            .unwrap();
        self.playback.last_snapshot().unwrap().clone()
    }

    fn marked(&mut self, key: &str) -> bool {
        self.runner.test_focus_menu_item(key).unwrap();
        let snapshot = self.snapshot();
        let row = usize::try_from(snapshot["selectedRow"].as_u64().unwrap()).unwrap();
        let shown = &snapshot["display"]["rows"][row];
        assert!(shown.is_object(), "{}", snapshot["display"]);
        shown["active"] == json!(true)
    }
}

#[test]
fn a_port_back_under_a_new_alsa_address_is_marked_and_not_called_unplugged() {
    let mut board = Board::renumbered();
    board.snapshot();
    board.ask([
        RuntimePlatformEffect::MidiSelectOutput {
            id: Some(SAVED_OUT.into()),
        },
        RuntimePlatformEffect::MidiSelectInput {
            id: Some(SAVED_IN.into()),
        },
        RuntimePlatformEffect::MidiListOutputsRequest,
    ]);
    board
        .playback
        .dispatch_host_message_music_first(
            HostMessage::DeviceInput {
                input: json!({"type": "button_s", "pressed": true}),
                request_snapshot: Some(false),
            },
            &mut board.runner,
            &mut board.adapter,
        )
        .unwrap();
    assert!(board
        .playback
        .last_status()
        .is_some_and(|status| status.transport == RuntimeTransportState::Playing));
    board.ask([RuntimePlatformEffect::MidiListInputsRequest]);

    let toast = board.snapshot()["display"]["toast"].clone();
    assert!(
        !toast
            .as_str()
            .is_some_and(|toast| toast.starts_with("No clock")),
        "{toast}"
    );
    assert!(board.marked(&format!("midi.output.{LISTED_OUT}")));
    assert!(board.marked(&format!("midi.input.{LISTED_IN}")));
}
