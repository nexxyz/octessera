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

pub(super) struct MidiConnections {
    events: crate::runtime_handoff::Sender<MidiConnectEvent>,
    midi_in: Option<MidiInputConnection<()>>,
    midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
    pub(super) host_midi_output_id: Option<String>,
    pub(super) host_midi_input_id: Option<String>,
    midi_output_error: Option<String>,
    midi_input_error: Option<String>,
    pub(super) midi_output_connected: bool,
    /// The ID of the port the output is connected to.
    pub(super) midi_output_port: Option<String>,
    /// The ID of the port the input is connected to.
    midi_input_port: Option<String>,
    midi_to_computer: bool,
    /// How the output, then the input, finds its remembered port among the listed ones.
    port_finders: (MidiPortFinder, MidiPortFinder),
    pub(super) port_watch: PortWatch,
    pub(super) gadget_appear_checks: u8,
    /// The report each gadget direction, output then input, still owes. Setting MIDI To to Computer
    /// owes a pick answer, and a connected direction that fails to reconnect owes a lost report.
    /// A pick of that direction or leaving Computer cancels it.
    gadget_status_due: (Option<GadgetReport>, Option<GadgetReport>),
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
            host_midi_output_id: None,
            host_midi_input_id: None,
            midi_output_error: None,
            midi_input_error: None,
            midi_output_connected: false,
            midi_output_port: None,
            midi_input_port: None,
            midi_to_computer,
            port_finders: (MidiPortFinder::default(), MidiPortFinder::default()),
            port_watch: PortWatch::default(),
            gadget_appear_checks: 0,
            gadget_status_due: (None, None),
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
                .list_outputs()
                .map(|outputs| RuntimeStoreResult::MidiListOutputsResult { outputs }),
            RuntimePlatformEffect::MidiListInputsRequest => self
                .list_inputs()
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
        match effect {
            RuntimePlatformEffect::MidiSelectOutput { id } => {
                let result = self.select_output(id.clone());
                self.gadget_status_due.0 = None;
                Some(self.status_result(result, MidiPortDirection::Out, true))
            }
            RuntimePlatformEffect::MidiSelectInput { id } => {
                let result = self.select_input(id.clone());
                self.gadget_status_due.1 = None;
                Some(self.status_result(result, MidiPortDirection::In, true))
            }
            _ => None,
        }
    }

    fn emit(&self, event: MidiConnectEvent) {
        let _ = self.events.send(event);
    }

    #[cfg(test)]
    pub(super) fn set_test_backend(&mut self, backend: TestMidiBackend) {
        self.test_backend = Some(backend);
    }

    pub(super) fn list_outputs(&self) -> Result<Vec<MidiPort>, String> {
        Ok(midi_ports(host_midi_port_names(&self.output_port_names()?)))
    }

    pub(super) fn list_inputs(&self) -> Result<Vec<MidiPort>, String> {
        Ok(midi_ports(host_midi_port_names(&self.input_port_names()?)))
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

    /// Connects MIDI Out to `requested`. A MIDI Gear port found by name under a new ALSA address
    /// becomes the remembered one, as for MIDI In, so the status names the port the lists show.
    pub(super) fn select_output(&mut self, requested: Option<String>) -> Result<(), String> {
        self.host_midi_output_id = requested.clone();
        self.midi_output_error = None;
        self.midi_output_connected = false;
        self.midi_output_port = None;
        if !self.midi_to_computer && requested.is_none() {
            self.emit(MidiConnectEvent::Output(None));
            return Ok(());
        }
        let result = self.connect_output(requested.as_deref());
        self.midi_output_connected = matches!(result, Ok(Some(_)));
        if matches!(result, Ok(None)) {
            log_unplugged_port("output", requested.as_deref());
        }
        if !self.midi_to_computer && self.midi_output_port.is_some() {
            self.host_midi_output_id.clone_from(&self.midi_output_port);
        }
        match result {
            Ok(sink) => {
                self.emit(MidiConnectEvent::Output(sink));
                Ok(())
            }
            Err(error) => {
                self.emit(MidiConnectEvent::Output(None));
                self.midi_output_error = Some(error.clone());
                Err(error)
            }
        }
    }

    /// Connects Notes In to `requested`. A replaced or lost input sends the runtime All Notes Off
    /// (CC 123) and Reset All Controllers (CC 121) on every channel once its connection is closed,
    /// so keys it held go up and its wheels rest.
    pub(super) fn select_input(&mut self, requested: Option<String>) -> Result<(), String> {
        self.midi_in = None;
        if self.midi_input_port.take().is_some() {
            release_closed_midi_input_keys(&*self.midi_in_handler);
        }
        self.host_midi_input_id = requested.clone();
        self.midi_input_error = None;
        if !self.midi_to_computer && requested.is_none() {
            return Ok(());
        }
        let result = self
            .take_test_selection_result(requested.as_deref(), "input")
            .unwrap_or_else(|| self.select_input_native(requested.as_deref()));
        match &result {
            Ok(None) => log_unplugged_port("input", requested.as_deref()),
            Ok(port) => {
                self.midi_input_port.clone_from(port);
                if !self.midi_to_computer {
                    self.host_midi_input_id.clone_from(port);
                }
            }
            Err(error) => self.midi_input_error = Some(error.clone()),
        }
        result.map(|_| ())
    }

    pub(super) fn midi_input_connected(&self) -> bool {
        self.midi_input_port.is_some()
    }

    /// Whether the input's port belongs to one of the `recreated` device nodes. A port whose
    /// sound card is unknown counts as on them.
    pub(super) fn input_on_nodes(&self, recreated: &[String]) -> bool {
        self.midi_input_port
            .as_deref()
            .is_some_and(|port| super::port_watch::port_on_nodes(port, recreated))
    }

    fn connect_output(&mut self, requested: Option<&str>) -> Result<Option<MidiSink>, String> {
        #[cfg(test)]
        if let Some(result) = self.take_test_selection_result(requested, "output") {
            return result.map(|port| {
                port.map(|id| {
                    self.midi_output_port = Some(id);
                    super::test_backend::test_sink()
                })
            });
        }
        self.connect_output_native(requested)
    }

    fn connect_output_native(
        &mut self,
        requested: Option<&str>,
    ) -> Result<Option<MidiSink>, String> {
        let (out, ports) = midi_outputs()?;
        let names = midi_port_names(&ports, |port| out.port_name(port));
        let ids = midi_port_ids(&names);
        let Some(id) = resolve_selected_port_id(
            requested,
            &names,
            &ids,
            self.midi_to_computer,
            "output",
            &mut self.port_finders.0,
        )?
        else {
            return Ok(None);
        };
        let index = ids
            .iter()
            .position(|candidate| candidate == &id)
            .ok_or_else(|| "MIDI output not found".to_string())?;
        let port = ports
            .get(index)
            .ok_or_else(|| "MIDI output disappeared".to_string())?;
        let mut connection = out
            .connect(port, "octessera-pi-out")
            .map_err(|error| error.to_string())?;
        self.midi_output_port = Some(id);
        Ok(Some(Box::new(move |bytes| {
            connection.send(bytes).map_err(|error| error.to_string())
        })))
    }

    fn select_input_native(&mut self, requested: Option<&str>) -> Result<Option<String>, String> {
        let (mut input, ports) = midi_inputs()?;
        input.ignore(midir::Ignore::None);
        let names = midi_port_names(&ports, |port| input.port_name(port));
        let ids = midi_port_ids(&names);
        let Some(id) = resolve_selected_port_id(
            requested,
            &names,
            &ids,
            self.midi_to_computer,
            "input",
            &mut self.port_finders.1,
        )?
        else {
            return Ok(None);
        };
        let index = ids
            .iter()
            .position(|candidate| candidate == &id)
            .ok_or_else(|| "MIDI input not found".to_string())?;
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

    fn take_test_selection_result(
        &mut self,
        requested: Option<&str>,
        direction: &str,
    ) -> Option<Result<Option<String>, String>> {
        #[cfg(test)]
        {
            let midi_to_computer = self.midi_to_computer;
            let finder = if direction == "output" {
                &mut self.port_finders.0
            } else {
                &mut self.port_finders.1
            };
            self.test_backend.as_mut().map(|backend| {
                backend.take_selection_result(requested, direction, midi_to_computer, finder)
            })
        }
        #[cfg(not(test))]
        {
            let _ = (requested, direction);
            None
        }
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

fn log_unplugged_port(direction: &str, requested: Option<&str>) {
    if let Some(id) = requested {
        eprintln!("MIDI {direction} {id} is not plugged in; it connects when it appears");
    }
}
