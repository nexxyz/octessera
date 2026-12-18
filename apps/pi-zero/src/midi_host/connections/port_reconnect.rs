//! Reconnecting the selected MIDI ports when the ALSA MIDI devices change or
//! USB MIDI switches between the gadget and the MIDI Host ports.

use super::{GadgetReport, MidiConnectEvent, MidiConnections, GADGET_APPEAR_CHECKS};
use crate::midi_host::port_identity::is_usb_gadget_midi_name;
use crate::midi_host::port_watch::NodeChange;
use playback_runtime::midi_port_ids;
use playback_runtime::MidiPortDirection;
use std::time::Instant;

impl MidiConnections {
    /// Reconnects the remembered MIDI Host ports, or the USB MIDI gadget port,
    /// after the ALSA MIDI devices change: a device was plugged in or unplugged,
    /// or the gadget was rebuilt. A connected MIDI Host port whose device is
    /// still listed stays connected when another device comes or goes, since
    /// replacing the output sink flushes its pending note-offs. A missing
    /// gadget direction is retried on the next checks, because the gadget is
    /// torn down before it is rebuilt; a retry keeps the connected direction.
    pub(in crate::midi_host) fn reconnect_if_ports_changed(&mut self, now: Instant) {
        if let Some(change) = self.port_watch.check(now) {
            self.reconnect_for(change);
        }
    }

    /// A replaced device node reconnects the output, and the input only when it was not
    /// connected or reads from that node's device, so its keys stay down when another device
    /// is replugged.
    pub(in crate::midi_host) fn reconnect_for(&mut self, change: NodeChange) {
        match change {
            NodeChange::Recreated(nodes) => {
                self.gadget_appear_checks = GADGET_APPEAR_CHECKS;
                let input = !self.midi_input_connected() || self.input_on_nodes(&nodes);
                self.reconnect(true, input);
            }
            NodeChange::AddedOrRemoved => {
                self.gadget_appear_checks = GADGET_APPEAR_CHECKS;
                let output = self.port_needs_reconnect(MidiPortDirection::Out);
                let input = self.port_needs_reconnect(MidiPortDirection::In);
                if output || input {
                    self.reconnect(output, input);
                } else {
                    self.gadget_appear_checks = 0;
                }
            }
            NodeChange::Unchanged if self.gadget_appear_checks > 0 => {
                self.gadget_appear_checks -= 1;
                self.reconnect(!self.midi_output_connected, !self.midi_input_connected());
            }
            NodeChange::Unchanged => {}
        }
    }

    /// A gadget direction reconnects only when it is not connected or the exact gadget port it is
    /// connected to is no longer listed, so another MIDI device coming or going leaves the gadget
    /// input's keys down. A Host port reconnects when the exact port it is connected to is no
    /// longer listed, even if another listed port now matches the saved one by name; while it is
    /// listed, its finder notes the ports beside it.
    fn port_needs_reconnect(&mut self, port: MidiPortDirection) -> bool {
        let (connected, id) = match port {
            MidiPortDirection::Out => (
                self.midi_output_port.clone(),
                self.host_midi_output_id.clone(),
            ),
            MidiPortDirection::In => (
                self.midi_input_port.clone(),
                self.host_midi_input_id.clone(),
            ),
        };
        let names = || match port {
            MidiPortDirection::Out => self.output_port_names(),
            MidiPortDirection::In => self.input_port_names(),
        };
        if self.usb_midi_out_enabled {
            let Some(connected) = connected else {
                return true;
            };
            return !names().is_ok_and(|names| {
                midi_port_ids(&names)
                    .iter()
                    .zip(&names)
                    .any(|(id, name)| *id == connected && is_usb_gadget_midi_name(name))
            });
        }
        let Some(id) = id else {
            return false;
        };
        let Some(connected) = connected else {
            return true;
        };
        let Ok(ids) = names().map(|names| midi_port_ids(&names)) else {
            return true;
        };
        if !ids.contains(&connected) {
            return true;
        }
        let finder = match port {
            MidiPortDirection::Out => &mut self.port_finders.0,
            MidiPortDirection::In => &mut self.port_finders.1,
        };
        finder.find_and_note(&id, &ids);
        false
    }

    /// Switches between the USB MIDI gadget port and the remembered MIDI Host ports.
    pub(in crate::midi_host) fn set_usb_midi_out_enabled(&mut self, enabled: bool) {
        if self.usb_midi_out_enabled != enabled {
            self.usb_midi_out_enabled = enabled;
            self.gadget_appear_checks = GADGET_APPEAR_CHECKS;
            let report = enabled.then_some(GadgetReport::PickAnswer);
            self.gadget_status_due = (report, report);
            self.reconnect(true, true);
        }
    }

    fn reconnect(&mut self, reconnect_output: bool, reconnect_input: bool) {
        let was_connected = (self.midi_output_connected, self.midi_input_connected());
        let output = if reconnect_output {
            self.select_output(self.host_midi_output_id.clone())
        } else {
            Ok(())
        };
        let input = if reconnect_input {
            self.select_input(self.host_midi_input_id.clone())
        } else {
            Ok(())
        };
        if !self.usb_midi_out_enabled {
            self.gadget_appear_checks = 0;
            for (reconnected, result, port) in [
                (reconnect_output, output, MidiPortDirection::Out),
                (reconnect_input, input, MidiPortDirection::In),
            ] {
                if !reconnected {
                    continue;
                }
                if let Err(error) = &result {
                    eprintln!("MIDI {port:?} reconnect failed: {error}");
                }
                let status = self.status_result(result, port, false);
                self.emit(MidiConnectEvent::Result(status));
            }
            return;
        }
        for (reconnected, result, port, was_connected) in [
            (
                reconnect_output,
                &output,
                MidiPortDirection::Out,
                was_connected.0,
            ),
            (
                reconnect_input,
                &input,
                MidiPortDirection::In,
                was_connected.1,
            ),
        ] {
            self.report_gadget_status(reconnected, was_connected, result, port);
        }
        match output.and(input) {
            Ok(()) => {
                self.gadget_appear_checks = 0;
                eprintln!("USB MIDI gadget connected");
            }
            Err(error) if self.gadget_appear_checks == 0 => {
                eprintln!("USB MIDI gadget not connected: {error}");
            }
            Err(_) => {}
        }
    }

    /// Sends the report a gadget direction owes. After USB MIDI switches on, each direction
    /// answers that pick once: connected when it appears, or failed when its appear checks run
    /// out. A connected direction that fails to reconnect later reports lost once, when its
    /// appear checks run out. It reports nothing if it comes back first.
    fn report_gadget_status(
        &mut self,
        reconnected: bool,
        was_connected: bool,
        result: &Result<(), String>,
        port: MidiPortDirection,
    ) {
        let due = match port {
            MidiPortDirection::Out => &mut self.gadget_status_due.0,
            MidiPortDirection::In => &mut self.gadget_status_due.1,
        };
        if reconnected && was_connected && result.is_err() && due.is_none() {
            *due = Some(GadgetReport::Lost);
        }
        if !reconnected || result.is_err() && self.gadget_appear_checks > 0 {
            return;
        }
        let answers_pick = match (due.take(), result) {
            (None, _) | (Some(GadgetReport::Lost), Ok(())) => return,
            (Some(GadgetReport::PickAnswer), _) => true,
            (Some(GadgetReport::Lost), Err(_)) => false,
        };
        let status = self.status_result(result.clone(), port, answers_pick);
        self.emit(MidiConnectEvent::Result(status));
    }
}
