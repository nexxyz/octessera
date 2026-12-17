//! The MIDI connection worker: port listing, connecting and the port watch
//! run here, because creating an ALSA sequencer client and connecting a port
//! takes tens of milliseconds on the boards. The runtime thread only sends
//! requests and installs the output sink the worker hands back.

use midir::MidiInputConnection;
use playback_runtime::{
    midi_port_ids, midi_port_names, midi_ports, MidiPort, MidiPortDirection, MidiSink,
    RuntimePlatformEffect, RuntimePlatformRequest, RuntimeStoreResult,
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

/// Port checks (one a second) that a just-enabled or rebuilt USB MIDI gadget
/// gets to appear before its absence is logged.
pub(super) const GADGET_APPEAR_CHECKS: u8 = 10;
const PORT_CHECK_WAKE: Duration = Duration::from_secs(1);

pub(super) enum MidiConnectCommand {
    Request(RuntimePlatformRequest),
    SetUsbMidiOutEnabled(bool),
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
    midi_output_attempted: bool,
    midi_input_attempted: bool,
    pub(super) midi_output_connected: bool,
    /// The ID of the port the output is connected to.
    pub(super) midi_output_port: Option<String>,
    /// The ID of the port the input is connected to.
    midi_input_port: Option<String>,
    usb_midi_out_enabled: bool,
    pub(super) port_watch: PortWatch,
    pub(super) gadget_appear_checks: u8,
    #[cfg(test)]
    test_backend: Option<TestMidiBackend>,
}

impl MidiConnections {
    pub(super) fn new(
        events: crate::runtime_handoff::Sender<MidiConnectEvent>,
        midi_in_handler: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        usb_midi_out_enabled: bool,
    ) -> Self {
        Self {
            events,
            midi_in: None,
            midi_in_handler,
            host_midi_output_id: None,
            host_midi_input_id: None,
            midi_output_error: None,
            midi_input_error: None,
            midi_output_attempted: false,
            midi_input_attempted: false,
            midi_output_connected: false,
            midi_output_port: None,
            midi_input_port: None,
            usb_midi_out_enabled,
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
            MidiConnectCommand::SetUsbMidiOutEnabled(enabled) => {
                self.set_usb_midi_out_enabled(enabled);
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
                Some(self.status_result(result, MidiPortDirection::Out))
            }
            RuntimePlatformEffect::MidiSelectInput { id } => {
                let result = self.select_input(id.clone());
                Some(self.status_result(result, MidiPortDirection::In))
            }
            _ => None,
        }
    }

    /// The answer to a pick of `port`: its own result and connection only.
    fn status_result(
        &self,
        result: Result<(), String>,
        port: MidiPortDirection,
    ) -> RuntimeStoreResult {
        let (ok, message) = self.port_status(result, port);
        self.midi_status(ok, message, port)
    }

    fn midi_status(
        &self,
        ok: bool,
        message: Option<String>,
        port: MidiPortDirection,
    ) -> RuntimeStoreResult {
        RuntimeStoreResult::MidiStatus {
            ok,
            message,
            selected_out_id: self.host_midi_output_id.clone(),
            selected_in_id: self.host_midi_input_id.clone(),
            port: Some(port),
        }
    }

    /// Whether `port` connected after `result`: its error, else in USB MIDI gadget mode whether
    /// its gadget direction is up, else whether its remembered MIDI Host port is plugged in.
    fn port_status(
        &self,
        result: Result<(), String>,
        port: MidiPortDirection,
    ) -> (bool, Option<String>) {
        let (id, connected, error, direction) = match port {
            MidiPortDirection::Out => (
                &self.host_midi_output_id,
                self.midi_output_connected,
                &self.midi_output_error,
                "output",
            ),
            MidiPortDirection::In => (
                &self.host_midi_input_id,
                self.midi_input_connected(),
                &self.midi_input_error,
                "input",
            ),
        };
        if let Some(message) = result.err().or_else(|| error.clone()) {
            return (false, Some(message));
        }
        if self.usb_midi_out_enabled {
            return match connected {
                true => (true, None),
                false => (
                    false,
                    Some(format!("USB MIDI gadget {direction} not connected")),
                ),
            };
        }
        if id.is_some() && !connected {
            return (true, Some("not connected".into()));
        }
        (true, None)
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

    pub(super) fn select_output(&mut self, requested: Option<String>) -> Result<(), String> {
        self.host_midi_output_id = requested.clone();
        self.midi_output_error = None;
        self.midi_output_attempted = true;
        self.midi_output_connected = false;
        self.midi_output_port = None;
        if !self.usb_midi_out_enabled && requested.is_none() {
            self.emit(MidiConnectEvent::Output(None));
            return Ok(());
        }
        let result = self.connect_output(requested.as_deref());
        self.midi_output_connected = matches!(result, Ok(Some(_)));
        if matches!(result, Ok(None)) {
            log_unplugged_port("output", requested.as_deref());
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
    /// (CC 123) on every channel once its connection is closed, so keys it held go up.
    pub(super) fn select_input(&mut self, requested: Option<String>) -> Result<(), String> {
        self.midi_in = None;
        if self.midi_input_port.take().is_some() {
            for channel in 0..16 {
                (self.midi_in_handler)(vec![0xB0 | channel, 123, 0]);
            }
        }
        self.host_midi_input_id = requested.clone();
        self.midi_input_error = None;
        self.midi_input_attempted = true;
        if !self.usb_midi_out_enabled && requested.is_none() {
            return Ok(());
        }
        let result = self
            .take_test_selection_result(requested.as_deref(), "input")
            .unwrap_or_else(|| self.select_input_native(requested.as_deref()));
        match &result {
            Ok(None) => log_unplugged_port("input", requested.as_deref()),
            Ok(port) => self.midi_input_port.clone_from(port),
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

    /// A remembered MIDI Host port that is not plugged in, so it stays selected but unconnected.
    fn remembered_host_port_missing(&self) -> bool {
        let missing = |id: &Option<String>, connected: bool, error: &Option<String>| {
            id.is_some() && !connected && error.is_none()
        };
        missing(
            &self.host_midi_output_id,
            self.midi_output_connected,
            &self.midi_output_error,
        ) || missing(
            &self.host_midi_input_id,
            self.midi_input_connected(),
            &self.midi_input_error,
        )
    }

    pub(super) fn selection_status(
        &self,
        result: Result<(), String>,
    ) -> Option<(bool, Option<String>)> {
        if !self.usb_midi_out_enabled {
            return Some(match result {
                Err(error) => (false, Some(error)),
                Ok(()) if self.remembered_host_port_missing() => {
                    (true, Some("not connected".into()))
                }
                Ok(()) => (true, None),
            });
        }
        if let Some(message) = self
            .midi_output_error
            .as_deref()
            .or(self.midi_input_error.as_deref())
            .map(str::to_string)
            .or_else(|| result.err())
        {
            return Some((false, Some(message)));
        }
        if !self.midi_output_attempted || !self.midi_input_attempted {
            return None;
        }
        let message = usb_midi_route_error(
            self.midi_output_connected,
            self.midi_input_connected(),
            None,
            None,
        );
        Some((message.is_none(), message))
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
        let Some(id) =
            resolve_selected_port_id(requested, &names, &ids, self.usb_midi_out_enabled, "output")?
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
        let Some(id) =
            resolve_selected_port_id(requested, &names, &ids, self.usb_midi_out_enabled, "input")?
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
            let usb_midi_out_enabled = self.usb_midi_out_enabled;
            self.test_backend.as_mut().map(|backend| {
                backend.take_selection_result(requested, direction, usb_midi_out_enabled)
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

pub(super) fn usb_midi_route_error(
    output_connected: bool,
    input_connected: bool,
    output_error: Option<&str>,
    input_error: Option<&str>,
) -> Option<String> {
    output_error
        .map(str::to_string)
        .or_else(|| (!output_connected).then(|| "USB MIDI gadget output not connected".into()))
        .or_else(|| input_error.map(str::to_string))
        .or_else(|| (!input_connected).then(|| "USB MIDI gadget input not connected".into()))
}
