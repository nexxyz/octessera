//! The MIDI connection worker: port listing, connecting and the port watch
//! run here, because creating an ALSA sequencer client and connecting a port
//! takes tens of milliseconds on the boards. The runtime thread only sends
//! requests and installs the output sink the worker hands back.

use midir::MidiInputConnection;
use playback_runtime::{
    midi_port_ids, midi_port_names, midi_ports, release_closed_midi_input_keys, MidiPort,
    MidiPortDirection, MidiPortFinder, MidiSink, RuntimePlatformEffect, RuntimePlatformRequest,
    RuntimeStoreResult,
};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::port_identity::{
    host_midi_port_names, midi_inputs, midi_outputs, resolve_selected_port_id,
};
use super::port_watch::PortWatch;
#[cfg(test)]
use super::test_backend::TestMidiBackend;

mod port_reconnect;
mod port_status;

/// Port checks (one a second) that a just-enabled or rebuilt USB MIDI gadget
/// gets to appear before its absence is logged.
pub(super) const GADGET_APPEAR_CHECKS: u8 = 10;
const PORT_CHECK_WAKE: Duration = Duration::from_secs(1);

/// The status a gadget direction still owes the runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GadgetReport {
    /// MIDI To set to Computer, which counts as a pick of the direction.
    PickAnswer,
    /// The connected direction went away.
    Lost,
}

pub(super) enum MidiConnectCommand {
    Request(RuntimePlatformRequest),
    SetMidiToComputer(bool),
    #[cfg(test)]
    SetTestBackend(TestMidiBackend),
    #[cfg(test)]
    Sync(std::sync::mpsc::SyncSender<()>),
}

pub(super) enum MidiConnectEvent {
    Output(Option<MidiSink>),
    Result(RuntimeStoreResult),
}

/// MIDI Out or Notes In: the port picked for it, the one it is connected to, and what it owes.
#[derive(Default)]
pub(super) struct MidiDirection {
    /// The picked MIDI Gear port, remembered while MIDI To is Computer.
    pub(super) selected: Option<String>,
    /// The ID of the port it is connected to.
    pub(super) port: Option<String>,
    error: Option<String>,
    /// How it finds its remembered port among the listed ones.
    finder: MidiPortFinder,
    /// The report it still owes for the USB MIDI gadget. Setting MIDI To to Computer owes a pick
    /// answer, and a connected direction that fails to reconnect owes a lost report. A pick of
    /// this direction or leaving Computer cancels it.
    gadget_report: Option<GadgetReport>,
}

impl MidiDirection {
    pub(super) fn connected(&self) -> bool {
        self.port.is_some()
    }
}

pub(super) struct MidiConnections {
    events: crate::runtime_handoff::Sender<MidiConnectEvent>,
    midi_in: Option<MidiInputConnection<()>>,
    midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
    pub(super) output: MidiDirection,
    pub(super) input: MidiDirection,
    midi_to_computer: bool,
    pub(super) port_watch: PortWatch,
    pub(super) gadget_appear_checks: u8,
    #[cfg(test)]
    test_backend: Option<TestMidiBackend>,
}

impl MidiConnections {
    pub(super) fn new(
        events: crate::runtime_handoff::Sender<MidiConnectEvent>,
        midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        midi_to_computer: bool,
    ) -> Self {
        Self {
            events,
            midi_in: None,
            midi_in_handler,
            output: MidiDirection::default(),
            input: MidiDirection::default(),
            midi_to_computer,
            port_watch: PortWatch::default(),
            gadget_appear_checks: 0,
            #[cfg(test)]
            test_backend: None,
        }
    }

    pub(super) fn run(mut self, commands: &Receiver<MidiConnectCommand>) {
        loop {
            match commands.recv_timeout(PORT_CHECK_WAKE) {
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.reconnect_if_ports_changed(Instant::now());
        }
    }

    fn handle(&mut self, command: MidiConnectCommand) {
        match command {
            MidiConnectCommand::Request(request) => {
                if let Some(result) = self.handle_request(&request) {
                    self.emit(MidiConnectEvent::Result(result));
                }
            }
            MidiConnectCommand::SetMidiToComputer(enabled) => {
                self.set_midi_to_computer(enabled);
            }
            #[cfg(test)]
            MidiConnectCommand::SetTestBackend(backend) => self.test_backend = Some(backend),
            #[cfg(test)]
            MidiConnectCommand::Sync(done) => {
                let _ = done.send(());
            }
        }
    }

    /// A port list answers with the request's id, as the desktop's does; a selection answers
    /// with the MIDI status.
    pub(super) fn handle_request(
        &mut self,
        request: &RuntimePlatformRequest,
    ) -> Option<RuntimeStoreResult> {
        let listed = match &request.effect {
            RuntimePlatformEffect::MidiListOutputsRequest => self
                .list_ports(MidiPortDirection::Out)
                .map(|outputs| RuntimeStoreResult::MidiListOutputsResult { outputs }),
            RuntimePlatformEffect::MidiListInputsRequest => self
                .list_ports(MidiPortDirection::In)
                .map(|inputs| RuntimeStoreResult::MidiListInputsResult { inputs }),
            effect => return self.handle_selection(effect),
        };
        Some(request.identified_answer(
            listed.unwrap_or_else(|message| RuntimeStoreResult::StoreError { message }),
        ))
    }

    pub(super) fn handle_selection(
        &mut self,
        effect: &RuntimePlatformEffect,
    ) -> Option<RuntimeStoreResult> {
        let (port, id) = match effect {
            RuntimePlatformEffect::MidiSelectOutput { id } => (MidiPortDirection::Out, id),
            RuntimePlatformEffect::MidiSelectInput { id } => (MidiPortDirection::In, id),
            _ => return None,
        };
        let result = self.select(port, id.clone());
        self.direction_mut(port).gadget_report = None;
        Some(self.status_result(result, port, true))
    }

    fn direction(&self, port: MidiPortDirection) -> &MidiDirection {
        match port {
            MidiPortDirection::Out => &self.output,
            MidiPortDirection::In => &self.input,
        }
    }

    fn direction_mut(&mut self, port: MidiPortDirection) -> &mut MidiDirection {
        match port {
            MidiPortDirection::Out => &mut self.output,
            MidiPortDirection::In => &mut self.input,
        }
    }

    fn emit(&self, event: MidiConnectEvent) {
        let _ = self.events.send(event);
    }

    #[cfg(test)]
    pub(super) fn set_test_backend(&mut self, backend: TestMidiBackend) {
        self.test_backend = Some(backend);
    }

    pub(super) fn list_ports(&self, port: MidiPortDirection) -> Result<Vec<MidiPort>, String> {
        Ok(midi_ports(host_midi_port_names(&self.port_names(port)?)))
    }

    fn port_names(&self, port: MidiPortDirection) -> Result<Vec<String>, String> {
        match port {
            MidiPortDirection::Out => self.output_port_names(),
            MidiPortDirection::In => self.input_port_names(),
        }
    }

    fn output_port_names(&self) -> Result<Vec<String>, String> {
        #[cfg(test)]
        if let Some(backend) = &self.test_backend {
            return Ok(backend.output_names.clone());
        }
        let (out, ports) = midi_outputs()?;
        Ok(midi_port_names(&ports, |port| out.port_name(port)))
    }

    fn input_port_names(&self) -> Result<Vec<String>, String> {
        #[cfg(test)]
        if let Some(backend) = &self.test_backend {
            return match &backend.input_list_error {
                Some(error) => Err(error.clone()),
                None => Ok(backend.input_names.clone()),
            };
        }
        let (input, ports) = midi_inputs()?;
        Ok(midi_port_names(&ports, |port| input.port_name(port)))
    }

    fn select(&mut self, port: MidiPortDirection, requested: Option<String>) -> Result<(), String> {
        match port {
            MidiPortDirection::Out => self.select_output(requested),
            MidiPortDirection::In => self.select_input(requested),
        }
    }

    pub(super) fn select_output(&mut self, requested: Option<String>) -> Result<(), String> {
        self.output.port = None;
        let (connected, sink) = if self.remember_pick(MidiPortDirection::Out, &requested) {
            match self.connect_output(requested.as_deref()) {
                Ok(Some((id, sink))) => (Ok(Some(id)), Some(sink)),
                Ok(None) => (Ok(None), None),
                Err(error) => (Err(error), None),
            }
        } else {
            (Ok(None), None)
        };
        let result = self.note_connected(MidiPortDirection::Out, connected);
        self.emit(MidiConnectEvent::Output(sink));
        result
    }

    /// A replaced or lost input sends the runtime All Notes Off (CC 123) and Reset All Controllers
    /// (CC 121) on every channel once its connection is closed, so keys it held go up and its
    /// wheels rest.
    pub(super) fn select_input(&mut self, requested: Option<String>) -> Result<(), String> {
        self.midi_in = None;
        if self.input.port.take().is_some() {
            release_closed_midi_input_keys(&*self.midi_in_handler);
        }
        if !self.remember_pick(MidiPortDirection::In, &requested) {
            return Ok(());
        }
        let connected = self.connect_input(requested.as_deref());
        self.note_connected(MidiPortDirection::In, connected)
    }

    /// Whether there is a port to connect: the USB MIDI gadget's, or the picked one.
    fn remember_pick(&mut self, port: MidiPortDirection, requested: &Option<String>) -> bool {
        let direction = self.direction_mut(port);
        direction.selected.clone_from(requested);
        direction.error = None;
        self.midi_to_computer || requested.is_some()
    }

    /// Keeps what connecting `port` came to. A MIDI Gear port found by name under a new ALSA
    /// address becomes the remembered one, so the status names the port the lists show.
    fn note_connected(
        &mut self,
        port: MidiPortDirection,
        connected: Result<Option<String>, String>,
    ) -> Result<(), String> {
        let midi_to_computer = self.midi_to_computer;
        let direction = self.direction_mut(port);
        match connected {
            Ok(Some(id)) => {
                if !midi_to_computer {
                    direction.selected = Some(id.clone());
                }
                direction.port = Some(id);
            }
            Ok(None) => log_unplugged_port(port, direction.selected.as_deref()),
            Err(error) => {
                direction.error = Some(error.clone());
                return Err(error);
            }
        }
        Ok(())
    }

    /// Whether the input's port belongs to one of the `recreated` device nodes. A port whose
    /// sound card is unknown counts as on them.
    pub(super) fn input_on_nodes(&self, recreated: &[String]) -> bool {
        self.input
            .port
            .as_deref()
            .is_some_and(|port| super::port_watch::port_on_nodes(port, recreated))
    }

    fn connect_output(
        &mut self,
        requested: Option<&str>,
    ) -> Result<Option<(String, MidiSink)>, String> {
        #[cfg(test)]
        if let Some(result) = self.take_test_selection_result(requested, MidiPortDirection::Out) {
            return result.map(|port| port.map(|id| (id, super::test_backend::test_sink())));
        }
        let (out, ports) = midi_outputs()?;
        let names = midi_port_names(&ports, |port| out.port_name(port));
        let Some((index, id)) = self.find_port(MidiPortDirection::Out, requested, &names)? else {
            return Ok(None);
        };
        let port = ports
            .get(index)
            .ok_or_else(|| "MIDI output disappeared".to_string())?;
        let mut connection = out
            .connect(port, "octessera-pi-out")
            .map_err(|error| error.to_string())?;
        let sink: MidiSink =
            Box::new(move |bytes| connection.send(bytes).map_err(|error| error.to_string()));
        Ok(Some((id, sink)))
    }

    fn connect_input(&mut self, requested: Option<&str>) -> Result<Option<String>, String> {
        #[cfg(test)]
        if let Some(result) = self.take_test_selection_result(requested, MidiPortDirection::In) {
            return result;
        }
        let (mut input, ports) = midi_inputs()?;
        input.ignore(midir::Ignore::None);
        let names = midi_port_names(&ports, |port| input.port_name(port));
        let Some((index, id)) = self.find_port(MidiPortDirection::In, requested, &names)? else {
            return Ok(None);
        };
        let port = ports
            .get(index)
            .ok_or_else(|| "MIDI input disappeared".to_string())?;
        self.midi_in = Some(
            input
                .connect(
                    port,
                    "octessera-pi-in",
                    input_callback(self.midi_in_handler.clone(), midi_input_start_hook),
                    (),
                )
                .map_err(|error| error.to_string())?,
        );
        Ok(Some(id))
    }

    /// The listed place and the ID of the port to connect, none while the picked one is unplugged.
    fn find_port(
        &mut self,
        port: MidiPortDirection,
        requested: Option<&str>,
        names: &[String],
    ) -> Result<Option<(usize, String)>, String> {
        let ids = midi_port_ids(names);
        let midi_to_computer = self.midi_to_computer;
        let finder = &mut self.direction_mut(port).finder;
        let label = direction_label(port);
        let Some(id) =
            resolve_selected_port_id(requested, names, &ids, midi_to_computer, label, finder)?
        else {
            return Ok(None);
        };
        let index = ids
            .iter()
            .position(|candidate| candidate == &id)
            .ok_or_else(|| format!("MIDI {label} not found"))?;
        Ok(Some((index, id)))
    }

    #[cfg(test)]
    fn take_test_selection_result(
        &mut self,
        requested: Option<&str>,
        port: MidiPortDirection,
    ) -> Option<Result<Option<String>, String>> {
        let finder = match port {
            MidiPortDirection::Out => &mut self.output.finder,
            MidiPortDirection::In => &mut self.input.finder,
        };
        self.test_backend.as_mut().map(|backend| {
            backend.take_selection_result(
                requested,
                direction_label(port),
                self.midi_to_computer,
                finder,
            )
        })
    }
}

fn direction_label(port: MidiPortDirection) -> &'static str {
    match port {
        MidiPortDirection::Out => "output",
        MidiPortDirection::In => "input",
    }
}

/// Places midir's input thread on its first message: it stamps clock bytes on arrival, so
/// it must not wait behind ordinary CPU0 threads.
pub(super) fn input_callback(
    handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
    on_start: fn(),
) -> impl FnMut(u64, &[u8], &mut ()) + Send + 'static {
    let mut started = false;
    move |_timestamp, message, _| {
        if !std::mem::replace(&mut started, true) {
            on_start();
        }
        handler(message.to_vec());
    }
}

fn midi_input_start_hook() {
    super::place_midi_thread("MIDI input");
}

fn log_unplugged_port(port: MidiPortDirection, requested: Option<&str>) {
    if let Some(id) = requested {
        let direction = direction_label(port);
        eprintln!("MIDI {direction} {id} is not plugged in; it connects when it appears");
    }
}
