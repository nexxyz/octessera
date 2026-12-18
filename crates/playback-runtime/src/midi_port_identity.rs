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
    /// The exact saved ID, else the one listed port with the same device and port names: the
    /// boards' ALSA client and port numbers (` 20:0`) change when a hub re-enumerates. Two such
    /// ports are twins the saved ID cannot tell apart, so neither is the saved port.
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
            let mut matches = ids
                .iter()
                .filter(|id| without_alsa_address(id) == requested);
            matches.next().filter(|_| matches.next().is_none())
        })
        .cloned()
}

/// The boards' finder: finds a saved port among the listed ones, ignoring the ALSA address, and
/// remembers the ports listed beside it: a port listed beside the saved one is its twin, not the
/// saved port back under a new ALSA address, so an unplugged pick stays unplugged while its twin is
/// still there. The ports are noted with the listed ID found, the one the host remembers, and only
/// hold back a request for that ID; another saved port may well be one of them. A noted twin that
/// is no longer listed holds nothing back, so a lone device plugged in later under its old address
/// is found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MidiPortFinder {
    noted: Option<NotedPorts>,
}

/// The listed ID last found and the ports listed beside it then.
#[derive(Clone, Debug, PartialEq, Eq)]
struct NotedPorts {
    found: String,
    beside: Vec<String>,
}

impl MidiPortFinder {
    /// The listed ID the saved port `requested` connects to.
    fn find(&self, requested: &str, ids: &[String]) -> Option<String> {
        if ids.iter().any(|id| id == requested) {
            return Some(requested.to_string());
        }
        let Some(noted) = &self.noted else {
            return resolve_midi_port_id(requested, ids, MidiPortMatch::IgnoringAlsaAddress);
        };
        if ids.contains(&noted.found)
            && without_alsa_address(&noted.found) == without_alsa_address(requested)
        {
            return Some(noted.found.clone());
        }
        let new_ids = ids
            .iter()
            .filter(|id| noted.found != requested || !noted.beside.contains(id))
            .cloned()
            .collect::<Vec<_>>();
        resolve_midi_port_id(requested, &new_ids, MidiPortMatch::IgnoringAlsaAddress)
    }

    /// The listed ID the saved port `requested` connects to, remembering the other listed ports
    /// when it is found and forgetting the noted ones no longer listed when it is not.
    pub fn find_and_note(&mut self, requested: &str, ids: &[String]) -> Option<String> {
        let Some(found) = self.find(requested, ids) else {
            if let Some(noted) = &mut self.noted {
                noted.beside.retain(|id| ids.contains(id));
            }
            return None;
        };
        self.noted = Some(NotedPorts {
            beside: ids.iter().filter(|id| **id != found).cloned().collect(),
            found: found.clone(),
        });
        Some(found)
    }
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

    #[test]
    fn a_twin_listed_beside_the_pick_is_not_the_pick_under_a_new_address() {
        let twins = midi_port_ids(&[
            "Keys:Keys MIDI 1 20:0".into(),
            "Keys:Keys MIDI 1 24:0".into(),
        ]);
        let mut finder = MidiPortFinder::default();
        assert_eq!(
            finder.find_and_note(&twins[0], &twins).as_deref(),
            Some(twins[0].as_str())
        );
        let unplugged = [twins[1].clone()];
        assert_eq!(finder.find_and_note(&twins[0], &unplugged), None);
        let renumbered = [twins[1].clone(), "name:Keys:Keys MIDI 1 28:0".to_string()];
        assert_eq!(
            finder.find(&twins[0], &renumbered).as_deref(),
            Some("name:Keys:Keys MIDI 1 28:0")
        );
    }

    #[test]
    fn a_twin_unplugged_after_the_pick_no_longer_holds_back_a_lone_device_at_its_address() {
        let listed = midi_port_ids(&[
            "Keys:Keys MIDI 1 20:0".into(),
            "Keys:Keys MIDI 1 24:0".into(),
        ]);
        let mut finder = MidiPortFinder::default();
        assert_eq!(
            finder.find_and_note(&listed[1], &listed).as_deref(),
            Some(listed[1].as_str())
        );
        let twin_only = [listed[0].clone()];
        assert_eq!(finder.find_and_note(&listed[1], &twin_only), None);
        assert_eq!(finder.find_and_note(&listed[1], &[]), None);
        assert_eq!(
            finder.find_and_note(&listed[1], &twin_only).as_deref(),
            Some(listed[0].as_str())
        );
    }

    #[test]
    fn a_load_asking_for_an_older_address_keeps_the_connected_port_beside_its_twin() {
        let listed = midi_port_ids(&[
            "Keys:Keys MIDI 1 28:0".into(),
            "Keys:Keys MIDI 1 24:0".into(),
        ]);
        let mut finder = MidiPortFinder::default();
        assert_eq!(
            finder.find_and_note(&listed[0], &listed).as_deref(),
            Some(listed[0].as_str())
        );
        assert_eq!(
            finder
                .find_and_note("name:Keys:Keys MIDI 1 20:0", &listed)
                .as_deref(),
            Some(listed[0].as_str())
        );
    }

    #[test]
    fn a_port_listed_beside_another_pick_is_found_under_a_new_address() {
        let listed = midi_port_ids(&[
            "Keys:Keys MIDI 1 20:0".into(),
            "Pads:Pads MIDI 1 24:0".into(),
        ]);
        let mut finder = MidiPortFinder::default();
        assert_eq!(
            finder.find_and_note(&listed[0], &listed).as_deref(),
            Some(listed[0].as_str())
        );
        assert_eq!(
            finder
                .find_and_note("name:Pads:Pads MIDI 1 16:0", &listed)
                .as_deref(),
            Some(listed[1].as_str())
        );
    }

    #[test]
    fn the_board_rule_finds_no_port_among_twins() {
        let ids = midi_port_ids(&[
            "Keys:Keys MIDI 1 24:0".into(),
            "Keys:Keys MIDI 1 28:0".into(),
        ]);
        assert_eq!(
            resolve_midi_port_id(
                "name:Keys:Keys MIDI 1 20:0",
                &ids,
                MidiPortMatch::IgnoringAlsaAddress
            ),
            None
        );
        assert_eq!(
            resolve_midi_port_id(&ids[1], &ids, MidiPortMatch::IgnoringAlsaAddress).as_deref(),
            Some(ids[1].as_str())
        );
    }
}
