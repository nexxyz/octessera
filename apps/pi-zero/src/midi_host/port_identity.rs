use playback_runtime::{resolve_midi_port_id, MidiPortMatch};

pub(super) fn resolve_selected_port_id(
    requested: Option<&str>,
    names: &[String],
    ids: &[String],
    usb_midi_enabled: bool,
    direction: &str,
) -> Result<Option<String>, String> {
    if usb_midi_enabled {
        let index = names
            .iter()
            .position(|name| is_usb_gadget_midi_name(name))
            .ok_or_else(|| format!("USB MIDI gadget {direction} not found"))?;
        return ids
            .get(index)
            .cloned()
            .map(Some)
            .ok_or_else(|| format!("USB MIDI gadget {direction} disappeared"));
    }
    Ok(requested.and_then(|requested| {
        resolve_midi_port_id(requested, ids, MidiPortMatch::IgnoringAlsaAddress)
    }))
}

pub(super) fn is_usb_gadget_midi_name(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    name == "octessera midi"
        || name.starts_with("octessera midi:")
        || name.starts_with("octessera midi ")
        || name.contains(":octessera midi ")
        || name == "f_midi"
        || name.starts_with("f_midi:")
        || name.starts_with("f_midi ")
}

pub(super) fn host_midi_port_names(names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter(|name| !is_usb_gadget_midi_name(name))
        .cloned()
        .collect()
}

pub(super) fn midi_outputs() -> Result<(midir::MidiOutput, Vec<midir::MidiOutputPort>), String> {
    let output = midir::MidiOutput::new("octessera-pi-out").map_err(|error| error.to_string())?;
    let ports = output.ports();
    Ok((output, ports))
}

pub(super) fn midi_inputs() -> Result<(midir::MidiInput, Vec<midir::MidiInputPort>), String> {
    let input = midir::MidiInput::new("octessera-pi-in").map_err(|error| error.to_string())?;
    let ports = input.ports();
    Ok((input, ports))
}
