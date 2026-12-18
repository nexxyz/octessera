//! How both hosts name MIDI ports in lists and saves, and find a saved port again.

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

/// How a host finds a saved port among the listed ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiPortMatch {
    /// Only the exact saved ID. The desktop's ports (Windows, macOS) carry no changing address
    /// in their names, and its port watch follows the exact ID.
    Exact,
    /// The exact saved ID, else the first listed one with the same device and port names: the
    /// boards' ALSA client and port numbers (` 20:0`) change when a hub re-enumerates.
    IgnoringAlsaAddress,
}

/// The listed ID the saved port `requested` connects to under `rule`. A host reports and
/// remembers this ID, so the runtime marks the port its lists show.
pub fn resolve_midi_port_id(
    requested: &str,
    ids: &[String],
    rule: MidiPortMatch,
) -> Option<String> {
    ids.iter()
        .find(|id| *id == requested)
        .or_else(|| {
            if rule == MidiPortMatch::Exact {
                return None;
            }
            let requested = without_alsa_address(requested);
            ids.iter().find(|id| without_alsa_address(id) == requested)
        })
        .cloned()
}

fn without_alsa_address(id: &str) -> String {
    let (name, repeat) = id
        .rsplit_once('#')
        .filter(|(_, repeat)| {
            !repeat.is_empty() && repeat.bytes().all(|byte| byte.is_ascii_digit())
        })
        .unwrap_or((id, ""));
    let name = match name.rsplit_once(' ') {
        Some((name, address)) if is_alsa_address(address) => name,
        _ => name,
    };
    format!("{name}#{repeat}")
}

fn is_alsa_address(text: &str) -> bool {
    text.split_once(':').is_some_and(|(client, port)| {
        [client, port]
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    })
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

    #[test]
    fn only_the_board_rule_finds_a_port_under_a_new_alsa_address() {
        let ids = midi_port_ids(&["Keys:Keys MIDI 1 24:0".into()]);
        let saved = "name:Keys:Keys MIDI 1 20:0";
        assert_eq!(
            resolve_midi_port_id(saved, &ids, MidiPortMatch::IgnoringAlsaAddress).as_deref(),
            Some("name:Keys:Keys MIDI 1 24:0")
        );
        assert_eq!(
            resolve_midi_port_id(saved, &ids, MidiPortMatch::Exact),
            None
        );
        assert_eq!(
            resolve_midi_port_id(&ids[0], &ids, MidiPortMatch::Exact).as_deref(),
            Some(ids[0].as_str())
        );
    }
}
