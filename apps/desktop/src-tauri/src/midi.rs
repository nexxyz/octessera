use midir::MidiInputConnection;
use midir::{Ignore, MidiInput, MidiOutput};
use playback_runtime::{
    midi_port_ids, midi_port_names, midi_ports, release_closed_midi_input_keys,
    resolve_midi_port_id, MidiPort, MidiPortMatch, TimedMidiSender,
};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PORT_CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// The picked Notes In port ID, with its connection while its device is plugged in.
pub(crate) type MidiInputSlot = Arc<Mutex<Option<(String, Option<MidiInputConnection<()>>)>>>;
pub(crate) type MidiInputHandler = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

pub(crate) fn list_outputs() -> Result<Vec<MidiPort>, String> {
    let out = MidiOutput::new("octessera-midi-out").map_err(|e| e.to_string())?;
    let names = midi_port_names(&out.ports(), |port| out.port_name(port));
    Ok(midi_ports(names))
}

pub(crate) fn list_inputs() -> Result<Vec<MidiPort>, String> {
    let mut input = MidiInput::new("octessera-midi-in").map_err(|e| e.to_string())?;
    input.ignore(Ignore::None);
    let names = midi_port_names(&input.ports(), |port| input.port_name(port));
    Ok(midi_ports(names))
}

/// Connects the port saved as `id`; `Ok(false)` when it is not plugged in.
pub(crate) fn select_output(
    id: Option<String>,
    midi_out: &mut TimedMidiSender,
) -> Result<bool, String> {
    midi_out.set_sink(None)?;
    let Some(id) = id else {
        return Ok(true);
    };
    let out = MidiOutput::new("octessera-midi-out").map_err(|e| e.to_string())?;
    let ports = out.ports();
    let names = midi_port_names(&ports, |port| out.port_name(port));
    let Some(port) = port_position(&id, &names).map(|index| &ports[index]) else {
        return Ok(false);
    };
    let mut conn = out
        .connect(port, "octessera-midi-out-conn")
        .map_err(|e| e.to_string())?;
    midi_out.set_sink(Some(Box::new(move |bytes| {
        conn.send(bytes).map_err(|e| e.to_string())
    })))?;
    Ok(true)
}

/// Connects the port saved as `id`; `Ok(false)` when it is not plugged in.
pub(crate) fn select_input(
    id: Option<String>,
    midi_in: &MidiInputSlot,
    handler: &MidiInputHandler,
) -> Result<bool, String> {
    let mut guard = midi_in
        .lock()
        .map_err(|_| "midi mutex poisoned".to_string())?;
    close_input(&mut guard, handler.as_ref());
    let Some(id) = id else {
        return Ok(true);
    };
    connect_input(&mut guard, id, handler)
}

/// Opens Notes In port `id` again into the slot, if it is still the one picked there, after its
/// device was unplugged or plugged back in; None when another port was picked since.
fn reconnect_input(
    id: &str,
    midi_in: &MidiInputSlot,
    handler: &MidiInputHandler,
) -> Option<Result<bool, String>> {
    let mut guard = midi_in.lock().ok()?;
    if guard.as_ref().map(|(picked, _)| picked.as_str()) != Some(id) {
        return None;
    }
    close_input(&mut guard, handler.as_ref());
    Some(connect_input(&mut guard, id.to_string(), handler))
}

/// Connects port `id` into `slot`, which keeps it picked while it is not plugged in or failed to
/// open, so the next check tries it again.
fn connect_input(
    slot: &mut Option<(String, Option<MidiInputConnection<()>>)>,
    id: String,
    handler: &MidiInputHandler,
) -> Result<bool, String> {
    let opened = open_input(&id, handler);
    keep_picked(slot, id, opened)
}

fn keep_picked<C>(
    slot: &mut Option<(String, Option<C>)>,
    id: String,
    opened: Result<Option<C>, String>,
) -> Result<bool, String> {
    match opened {
        Ok(connection) => {
            let connected = connection.is_some();
            *slot = Some((id, connection));
            Ok(connected)
        }
        Err(error) => {
            *slot = Some((id, None));
            Err(error)
        }
    }
}

/// Opens port `id`; `None` when it is not plugged in.
fn open_input(
    id: &str,
    handler: &MidiInputHandler,
) -> Result<Option<MidiInputConnection<()>>, String> {
    let mut input = MidiInput::new("octessera-midi-in").map_err(|e| e.to_string())?;
    input.ignore(Ignore::None);
    let ports = input.ports();
    let names = midi_port_names(&ports, |port| input.port_name(port));
    let Some(port) = port_position(id, &names).map(|index| &ports[index]) else {
        return Ok(None);
    };
    let handler = handler.clone();
    input
        .connect(
            port,
            "octessera-midi-in-conn",
            move |_stamp, msg, _| {
                handler(msg.to_vec());
            },
            (),
        )
        .map(Some)
        .map_err(|e| e.to_string())
}

/// Lists the inputs once a second while a Notes In port is picked, as the boards watch their
/// MIDI devices (midir reports no disconnects), and when that port's device was unplugged or is
/// plugged back in opens it again here, off the runtime's thread, and hands `plug_change` the
/// port and whether it connected; a listed port that keeps failing to open the same way is tried
/// again each check without another report.
pub(crate) fn spawn_input_watch(
    midi_in: MidiInputSlot,
    handler: MidiInputHandler,
    plug_change: impl Fn(String, Result<bool, String>) + Send + 'static,
) {
    let mut reported = None;
    let watch = move || loop {
        std::thread::sleep(PORT_CHECK_INTERVAL);
        let Some(before) = midi_in.lock().ok().and_then(|guard| picked_port(&guard)) else {
            continue;
        };
        let Ok(inputs) = list_inputs() else {
            continue;
        };
        let listed: Vec<String> = inputs.into_iter().map(|port| port.id).collect();
        let changed = midi_in
            .lock()
            .ok()
            .and_then(|guard| plug_changed(&guard, &before, &listed));
        if let Some(id) = changed {
            if let Some(connected) = reconnect_input(&id, &midi_in, &handler) {
                if worth_reporting(&mut reported, &id, &connected) {
                    plug_change(id, connected);
                }
            }
        }
    };
    if let Err(error) = std::thread::Builder::new()
        .name("octessera-midi-in-watch".into())
        .spawn(watch)
    {
        eprintln!("MIDI input watch unavailable: {error}");
    }
}

/// Lists the outputs once a second, as the boards watch their MIDI devices, and hands `listed`
/// each listing that differs from the last, so the picked MIDI Out reconnects when its device
/// comes back.
pub(crate) fn spawn_output_watch(listed: impl Fn(Vec<String>) + Send + 'static) {
    let mut last = None;
    let watch = move || loop {
        std::thread::sleep(PORT_CHECK_INTERVAL);
        let Ok(outputs) = list_outputs() else {
            continue;
        };
        let ids: Vec<String> = outputs.into_iter().map(|port| port.id).collect();
        if last.as_ref() != Some(&ids) {
            last = Some(ids.clone());
            listed(ids);
        }
    };
    if let Err(error) = std::thread::Builder::new()
        .name("octessera-midi-out-watch".into())
        .spawn(watch)
    {
        eprintln!("MIDI output watch unavailable: {error}");
    }
}

/// Whether to report reopening `id`: not when it failed as the last one `reported` did, since a
/// port another program holds fails each check; a plug change the watch sees is always reported.
fn worth_reporting(
    reported: &mut Option<(String, Result<bool, String>)>,
    id: &str,
    outcome: &Result<bool, String>,
) -> bool {
    let repeated_failure = outcome.is_err()
        && reported
            .as_ref()
            .is_some_and(|(last_id, last)| last_id == id && last == outcome);
    *reported = Some((id.to_string(), outcome.clone()));
    !repeated_failure
}

/// The picked port and whether it is connected.
fn picked_port<C>(slot: &Option<(String, Option<C>)>) -> Option<(String, bool)> {
    slot.as_ref()
        .map(|(id, connection)| (id.clone(), connection.is_some()))
}

/// The picked port, when it is still as it was `before` the inputs were listed and its device
/// was unplugged while connected or is `listed` again.
fn plug_changed<C>(
    slot: &Option<(String, Option<C>)>,
    before: &(String, bool),
    listed: &[String],
) -> Option<String> {
    picked_port(slot)
        .filter(|now| now == before && listed.contains(&now.0) != now.1)
        .map(|(id, _)| id)
}

/// Closes the Notes In connection, then sends the runtime All Notes Off (CC 123) and Reset All
/// Controllers (CC 121) on every channel, so the keys its device held go up and its wheels rest.
fn close_input<C>(slot: &mut Option<(String, Option<C>)>, handler: &dyn Fn(Vec<u8>)) {
    if let Some((_, Some(connection))) = slot.take() {
        drop(connection);
        release_closed_midi_input_keys(handler);
    }
}

fn port_position(id: &str, names: &[String]) -> Option<usize> {
    let ids = midi_port_ids(names);
    let id = resolve_midi_port_id(id, &ids, MidiPortMatch::Exact)?;
    ids.iter().position(|port_id| *port_id == id)
}

#[cfg(test)]
mod tests;
