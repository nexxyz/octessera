use playback_runtime::{
    HostAdapter, HostMessage, MidiControlChangeBatch, NativeRunner, PlaybackRuntime,
    RuntimePlatformEffect, RuntimePlatformRequest, RuntimeStoreResult, TimedMidiSender,
};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;

use crate::input::MidiMessage;
use connections::{MidiConnectCommand, MidiConnectEvent, MidiConnections};

const MIDI_REALTIME_BUDGET: usize = 32;
const MIDI_DRAIN_LIMIT: usize = 256;

pub(crate) trait RuntimeOutputSink: HostAdapter {
    fn dispatch_output(
        &mut self,
        playback: &mut PlaybackRuntime,
        runner: &mut NativeRunner,
        output: playback_runtime::RuntimeIngest,
    ) -> Result<(), String>;
}

/// Realtime bytes, keyboard notes and All Notes Off are handled as they arrive, so a lost
/// port's All Notes Off lets its keys up before the next port's first key; other Control
/// Changes keep only the latest value per channel and controller, and each time the pedal went
/// down or up, until the next note or All Notes Off, which they precede as they arrived, or the end of the drain, so a knob sweep cannot
/// crowd clock pulses out of the tick.
pub(crate) fn drain_midi_messages<A: HostAdapter + RuntimeOutputSink>(
    midi_rx: &crate::runtime_handoff::Receiver<MidiMessage>,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut A,
) {
    let mut realtime = 0;
    let mut control_changes = MidiControlChangeBatch::default();
    for _ in 0..MIDI_DRAIN_LIMIT {
        if realtime == MIDI_REALTIME_BUDGET {
            break;
        }
        let Ok(message) = midi_rx.try_recv() else {
            break;
        };
        match message {
            MidiMessage::Realtime { bytes, received_at } => {
                realtime += usize::from(bytes.iter().any(|byte| *byte >= 0xF8));
                let output = playback.handle_midi_realtime_bytes_music_first_with_output(
                    &bytes,
                    Some(received_at),
                    runner,
                    adapter,
                );
                dispatch_midi_output(output, playback, runner, adapter, "realtime MIDI");
            }
            MidiMessage::ControlChange(change) if !change.lets_keys_up() => {
                control_changes.push(change);
            }
            MidiMessage::ControlChange(change) => {
                dispatch_control_changes(&mut control_changes, playback, runner, adapter);
                let output =
                    playback.dispatch_host_message_music_first(change.into(), runner, adapter);
                dispatch_midi_output(output, playback, runner, adapter, "MIDI All Off");
            }
            MidiMessage::Note(note) => {
                realtime += 1;
                dispatch_control_changes(&mut control_changes, playback, runner, adapter);
                let output =
                    playback.dispatch_host_message_music_first(note.into(), runner, adapter);
                dispatch_midi_output(output, playback, runner, adapter, "MIDI note");
            }
        }
    }
    dispatch_control_changes(&mut control_changes, playback, runner, adapter);
}

fn dispatch_control_changes<A: HostAdapter + RuntimeOutputSink>(
    control_changes: &mut MidiControlChangeBatch,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut A,
) {
    for change in std::mem::take(control_changes) {
        let output = playback.dispatch_host_message_music_first(change.into(), runner, adapter);
        dispatch_midi_output(output, playback, runner, adapter, "MIDI Control Change");
    }
}

fn dispatch_midi_output<A: HostAdapter + RuntimeOutputSink>(
    output: Result<playback_runtime::RuntimeIngest, String>,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut A,
    kind: &str,
) {
    match output {
        Ok(output) => {
            if let Err(error) = adapter.dispatch_output(playback, runner, output) {
                eprintln!("{kind} output processing failed: {error}");
            }
        }
        Err(error) => eprintln!("{kind} handling failed: {error}"),
    }
}

/// The runtime side of MIDI: sends go to the timed sender thread, and port
/// listing and connecting go to the connection worker, so neither blocks the
/// runtime thread.
pub(crate) struct MidiHost {
    midi_out: TimedMidiSender,
    commands: Sender<MidiConnectCommand>,
    events: crate::runtime_handoff::Receiver<MidiConnectEvent>,
    host_midi_output_id: Option<String>,
    host_midi_input_id: Option<String>,
}

impl MidiHost {
    pub(crate) fn new(
        midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        midi_to_computer: bool,
    ) -> Self {
        let (commands, command_rx) = mpsc::channel();
        let (event_tx, events) = crate::runtime_handoff::channel();
        let connections = MidiConnections::new(event_tx, midi_in_handler, midi_to_computer);
        std::thread::Builder::new()
            .name("octessera-midi-connect".into())
            .spawn(move || connections.run(&command_rx))
            .expect("MIDI connection worker should start");
        Self {
            midi_out: TimedMidiSender::new("octessera-midi-out", midi_sender_start_hook),
            commands,
            events,
            host_midi_output_id: None,
            host_midi_input_id: None,
        }
    }

    /// Hands a MIDI list or select request to the connection worker; its
    /// result arrives through [`Self::drain_results`].
    pub(crate) fn request(&mut self, request: &RuntimePlatformRequest) -> bool {
        match &request.effect {
            RuntimePlatformEffect::MidiSelectOutput { id } => {
                self.host_midi_output_id = id.clone();
            }
            RuntimePlatformEffect::MidiSelectInput { id } => {
                self.host_midi_input_id = id.clone();
            }
            RuntimePlatformEffect::MidiListOutputsRequest
            | RuntimePlatformEffect::MidiListInputsRequest => {}
            _ => return false,
        }
        self.command(MidiConnectCommand::Request(request.clone()));
        true
    }

    /// Switches between the USB MIDI gadget port and the remembered MIDI Gear ports.
    pub(crate) fn set_midi_to_computer(&self, enabled: bool) {
        self.command(MidiConnectCommand::SetMidiToComputer(enabled));
    }

    /// Installs the output the worker connected and returns its results for the runner. A status
    /// carries the worker's remembered ports, which a Panic status repeats.
    pub(crate) fn drain_results(&mut self) -> Vec<HostMessage> {
        let mut results = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            match event {
                MidiConnectEvent::Output(sink) => {
                    if let Err(error) = self.midi_out.set_sink(sink) {
                        eprintln!("MIDI output switch failed: {error}");
                    }
                }
                MidiConnectEvent::Result(result) => {
                    if let RuntimeStoreResult::MidiStatus {
                        selected_out_id,
                        selected_in_id,
                        ..
                    } = &result
                    {
                        self.host_midi_output_id.clone_from(selected_out_id);
                        self.host_midi_input_id.clone_from(selected_in_id);
                    }
                    results.push(HostMessage::RuntimeResult { result });
                }
            }
        }
        results
    }

    fn command(&self, command: MidiConnectCommand) {
        if self.commands.send(command).is_err() {
            eprintln!("MIDI connection worker stopped");
        }
    }

    pub(crate) fn send(
        &mut self,
        at: Option<std::time::Instant>,
        bytes: &[u8],
    ) -> Result<(), String> {
        self.midi_out.send(at, bytes)
    }

    pub(crate) fn flush(&mut self) -> Result<(), String> {
        self.midi_out.flush()
    }

    pub(crate) fn panic(&mut self) -> Result<(), String> {
        self.midi_out.panic()
    }

    pub(crate) fn selected_output_id(&self) -> Option<String> {
        self.host_midi_output_id.clone()
    }

    pub(crate) fn selected_input_id(&self) -> Option<String> {
        self.host_midi_input_id.clone()
    }

    #[cfg(test)]
    pub(crate) fn set_test_backend(
        &mut self,
        output_names: impl IntoIterator<Item = String>,
        input_names: impl IntoIterator<Item = String>,
        results: impl IntoIterator<Item = Result<(), String>>,
    ) {
        self.command(MidiConnectCommand::SetTestBackend(
            test_backend::TestMidiBackend {
                output_names: output_names.into_iter().collect(),
                input_names: input_names.into_iter().collect(),
                selection_results: results.into_iter().collect(),
                input_list_error: None,
            },
        ));
    }

    /// Waits until the worker has handled every earlier request.
    #[cfg(test)]
    pub(crate) fn sync_worker(&self) {
        let (done, finished) = mpsc::sync_channel(1);
        self.command(MidiConnectCommand::Sync(done));
        finished
            .recv()
            .expect("MIDI connection worker should answer");
    }
}

fn midi_sender_start_hook() {
    place_midi_thread("MIDI sender");
}

fn place_midi_thread(_role: &str) {
    #[cfg(not(board_host))]
    crate::audio_priority::pin_midi_thread(_role);
}

mod connections;
#[cfg(test)]
mod drain_tests;
#[cfg(test)]
mod input_loss_tests;
mod port_identity;
mod port_watch;
#[cfg(test)]
mod reconnect_status_tests;
#[cfg(test)]
mod renumbered_port_tests;
#[cfg(test)]
mod startup_tests;
#[cfg(test)]
mod test_backend;
#[cfg(test)]
mod tests;
