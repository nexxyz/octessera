//! A remembered MIDI port that comes back under a new ALSA address, end to end: the board's
//! connection worker answers the runtime's picks and port lists, and a real runner marks the
//! port in its lists and does not call it unplugged. Its identical twin is neither.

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

/// With two identical devices, unplugging the picked one leaves it picked and `not connected`:
/// the twin listed beside it, at the pick or plugged in later, is not taken for the pick under a
/// new ALSA address.
#[test]
fn an_unplugged_twin_pick_stays_picked_and_its_twin_stays_unconnected() {
    use super::connections::{MidiConnectEvent, MidiConnections};
    use super::port_watch::NodeChange;
    use super::test_backend::TestMidiBackend;
    let picked = "Synth 20:0".to_string();
    let twin = "Synth 24:0".to_string();
    for listed_at_pick in [vec![picked.clone(), twin.clone()], vec![picked.clone()]] {
        let (events, received) = crate::runtime_handoff::channel();
        let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
        let backend = |output_names: Vec<String>| TestMidiBackend {
            output_names,
            input_names: Vec::new(),
            selection_results: [Ok(()), Ok(())].into_iter().collect(),
            input_list_error: None,
        };
        host.set_test_backend(backend(listed_at_pick.clone()));
        host.select_output(Some(format!("name:{picked}"))).unwrap();
        host.set_test_backend(backend(vec![picked.clone(), twin.clone()]));
        host.reconnect_for(NodeChange::AddedOrRemoved);
        host.set_test_backend(backend(vec![twin.clone()]));
        host.reconnect_for(NodeChange::AddedOrRemoved);

        assert_eq!(host.midi_output_port, None, "{listed_at_pick:?}");
        let last = received.try_iter().last();
        let Some(MidiConnectEvent::Result(playback_runtime::RuntimeStoreResult::MidiStatus {
            ok,
            message,
            selected_out_id,
            ..
        })) = last
        else {
            panic!("no MIDI status");
        };
        assert!(ok);
        assert_eq!(message.as_deref(), Some("not connected"));
        assert_eq!(selected_out_id, Some(format!("name:{picked}")));
    }
}

/// The picked MIDI In's twin plugged in after the runtime's last port list, then the pick
/// unplugged: the board leaves the twin alone and reports the pick not connected, so the runtime
/// neither marks the twin nor counts the MIDI In as plugged for Play's clock check.
#[test]
fn a_twin_plugged_in_between_port_lists_is_neither_marked_nor_counted_as_the_midi_in() {
    use super::connections::{MidiConnectEvent, MidiConnections};
    use super::port_watch::NodeChange;
    use super::test_backend::TestMidiBackend;
    let mut board = Board::renumbered();
    board.snapshot();
    let (events, received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    let plugged = |input_names: &[&str]| TestMidiBackend {
        output_names: Vec::new(),
        input_names: input_names.iter().map(|name| (*name).to_string()).collect(),
        selection_results: [Ok(())].into_iter().collect(),
        input_list_error: None,
    };
    let picked = SAVED_IN.trim_start_matches("name:");
    let twin = LISTED_IN.trim_start_matches("name:");
    let answer = |board: &mut Board, host: &mut MidiConnections, effect| {
        let request = RuntimePlatformRequest::new(effect, "midi".into(), Some(1));
        let answer = host.handle_request(&request).unwrap();
        board.dispatch(HostMessage::RuntimeResult { result: answer });
    };
    host.set_test_backend(plugged(&[picked]));
    answer(
        &mut board,
        &mut host,
        RuntimePlatformEffect::MidiSelectInput {
            id: Some(SAVED_IN.into()),
        },
    );
    answer(
        &mut board,
        &mut host,
        RuntimePlatformEffect::MidiListInputsRequest,
    );
    assert!(board.marked(&format!("midi.input.{SAVED_IN}")));

    host.set_test_backend(plugged(&[picked, twin]));
    host.reconnect_for(NodeChange::AddedOrRemoved);
    host.set_test_backend(plugged(&[twin]));
    host.reconnect_for(NodeChange::AddedOrRemoved);
    assert!(!host.midi_input_connected());
    for event in received.try_iter() {
        if let MidiConnectEvent::Result(result) = event {
            board.dispatch(HostMessage::RuntimeResult { result });
        }
    }
    board.dispatch(HostMessage::DeviceInput {
        input: json!({"type": "button_s", "pressed": true}),
        request_snapshot: Some(false),
    });
    answer(
        &mut board,
        &mut host,
        RuntimePlatformEffect::MidiListInputsRequest,
    );

    let toast = board.snapshot()["display"]["toast"].clone();
    assert!(
        toast
            .as_str()
            .is_some_and(|toast| toast.starts_with("No clock")),
        "{toast}"
    );
    assert!(!board.marked(&format!("midi.input.{LISTED_IN}")));
}

/// The twin plugged in first, then the pick; both unplugged, then one of them plugged back in
/// alone under the twin's old address: the pick connects to it, since no twin is listed beside it.
#[test]
fn a_lone_device_back_after_both_twins_were_unplugged_connects_at_the_twins_old_address() {
    use super::connections::MidiConnections;
    use super::port_watch::NodeChange;
    use super::test_backend::TestMidiBackend;
    let twin = "Synth 20:0".to_string();
    let picked = "Synth 24:0".to_string();
    let (events, _received) = crate::runtime_handoff::channel();
    let mut host = MidiConnections::new(events, Arc::new(|_| {}), false);
    let backend = |output_names: Vec<String>| TestMidiBackend {
        output_names,
        input_names: Vec::new(),
        selection_results: [Ok(())].into_iter().collect(),
        input_list_error: None,
    };
    host.set_test_backend(backend(vec![twin.clone(), picked.clone()]));
    host.select_output(Some(format!("name:{picked}"))).unwrap();
    for listed in [vec![twin.clone()], Vec::new()] {
        host.set_test_backend(backend(listed));
        host.reconnect_for(NodeChange::AddedOrRemoved);
        assert_eq!(host.midi_output_port, None);
    }
    host.set_test_backend(backend(vec![twin.clone()]));
    host.reconnect_for(NodeChange::AddedOrRemoved);

    assert_eq!(host.midi_output_port, Some(format!("name:{twin}")));
}
