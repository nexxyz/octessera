//! How both hosts name MIDI ports in lists and saves.

use crate::MidiPort;
use std::collections::HashMap;

/// Each port's name, `<unknown>` when it cannot be read.
pub fn midi_port_names<P, E>(ports: &[P], name: impl Fn(&P) -> Result<String, E>) -> Vec<String> {
    ports
        .iter()
        .map(|port| name(port).unwrap_or_else(|_| "<unknown>".to_string()))
        .collect()
}

/// The saved port IDs: the name, with `#n` for the n-th repeat of a name, so a saved port is
/// found again after the ports reorder.
pub fn midi_port_ids(names: &[String]) -> Vec<String> {
    let mut occurrences = HashMap::new();
    names
        .iter()
        .map(|name| {
            let occurrence = occurrences.entry(name.as_str()).or_insert(0_usize);
            let id = match *occurrence {
                0 => format!("name:{name}"),
                repeat => format!("name:{name}#{repeat}"),
            };
            *occurrence += 1;
            id
        })
        .collect()
}

/// The listed ports with their IDs.
pub fn midi_ports(names: Vec<String>) -> Vec<MidiPort> {
    midi_port_ids(&names)
        .into_iter()
        .zip(names)
        .map(|(id, name)| MidiPort { id, name })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_ids_are_names_with_an_occurrence_suffix_for_duplicates() {
        let names = ["Synth", "Drums", "Synth"].map(String::from);
        assert_eq!(
            midi_port_ids(&names),
            ["name:Synth", "name:Drums", "name:Synth#1"]
        );
    }

    #[test]
    fn an_unreadable_port_name_lists_as_unknown() {
        let names = midi_port_names(&[Ok("Keys"), Err(())], |name| name.map(String::from));
        assert_eq!(names, ["Keys", "<unknown>"]);
    }
}
