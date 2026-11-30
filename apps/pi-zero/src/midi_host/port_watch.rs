use std::time::{Duration, Instant};

const CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// A device node name and its inode: a gadget rebuilt between two listings
/// gets the same name back, but a new node.
type DeviceNode = (String, u64);

/// The ALSA sequencer clients of sound cards: from 16, four per card, below the
/// applications' clients.
const FIRST_CARD_CLIENT: u32 = 16;
const CLIENTS_PER_CARD: u32 = 4;
const FIRST_APP_CLIENT: u32 = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum NodeChange {
    Unchanged,
    AddedOrRemoved,
    /// Nodes came back under their old names between two listings, so their devices were
    /// replaced; holds those names.
    Recreated(Vec<String>),
}

/// Notices MIDI devices being plugged in or unplugged by listing the ALSA MIDI
/// device nodes once a second.
#[derive(Default)]
pub(super) struct PortWatch {
    nodes: Option<Vec<DeviceNode>>,
    checked_at: Option<Instant>,
}

impl PortWatch {
    /// Lists the nodes when a check is due and tells how they changed.
    pub(super) fn check(&mut self, now: Instant) -> Option<NodeChange> {
        if self
            .checked_at
            .is_some_and(|at| now.duration_since(at) < CHECK_INTERVAL)
        {
            return None;
        }
        self.checked_at = Some(now);
        Some(self.observe(midi_device_nodes()))
    }

    #[cfg(test)]
    pub(super) fn assume_known(&mut self, nodes: Vec<DeviceNode>) {
        self.nodes = Some(nodes);
        self.checked_at = None;
    }

    fn observe(&mut self, nodes: Vec<DeviceNode>) -> NodeChange {
        let change = match &self.nodes {
            Some(known) if *known != nodes => {
                let recreated: Vec<String> = known
                    .iter()
                    .filter(|(name, inode)| {
                        nodes
                            .iter()
                            .any(|(other, other_inode)| other == name && other_inode != inode)
                    })
                    .map(|(name, _)| name.clone())
                    .collect();
                if recreated.is_empty() {
                    NodeChange::AddedOrRemoved
                } else {
                    NodeChange::Recreated(recreated)
                }
            }
            _ => NodeChange::Unchanged,
        };
        self.nodes = Some(nodes);
        change
    }
}

/// Whether the ALSA port `port_id` (`name:<client name>:<port name> <client>:<port>`, maybe with
/// a `#n` repeat) belongs to a sound card with one of the `nodes` (`midiC<card>D<device>`). A
/// port whose client cannot be read counts as on them; a client that is no card's, such as
/// MIDI Through, does not.
pub(super) fn port_on_nodes(port_id: &str, nodes: &[String]) -> bool {
    let name = port_id.rsplit_once('#').map_or(port_id, |(name, _)| name);
    let Some(client) = name
        .rsplit_once(' ')
        .and_then(|(_, address)| address.split_once(':'))
        .and_then(|(client, _)| client.parse::<u32>().ok())
    else {
        return true;
    };
    let Some(card) = client
        .checked_sub(FIRST_CARD_CLIENT)
        .filter(|_| client < FIRST_APP_CLIENT)
        .map(|index| index / CLIENTS_PER_CARD)
    else {
        return false;
    };
    nodes.iter().any(|node| {
        node.strip_prefix("midiC")
            .and_then(|rest| rest.split_once('D'))
            .is_some_and(|(node_card, _)| node_card.parse() == Ok(card))
    })
}

fn midi_device_nodes() -> Vec<DeviceNode> {
    let mut nodes: Vec<DeviceNode> = std::fs::read_dir("/dev/snd")
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            name.starts_with("midiC")
                .then(|| (name, node_inode(&entry)))
        })
        .collect();
    nodes.sort_unstable();
    nodes
}

#[cfg(unix)]
fn node_inode(entry: &std::fs::DirEntry) -> u64 {
    std::os::unix::fs::DirEntryExt::ino(entry)
}

#[cfg(not(unix))]
fn node_inode(_entry: &std::fs::DirEntry) -> u64 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_listing_is_the_baseline_and_later_differences_are_changes() {
        let mut watch = PortWatch::default();
        let one = |inode| vec![("midiC1D0".to_string(), inode)];
        assert_eq!(watch.observe(one(7)), NodeChange::Unchanged);
        assert_eq!(watch.observe(one(7)), NodeChange::Unchanged);
        assert_eq!(watch.observe(Vec::new()), NodeChange::AddedOrRemoved);
        assert_eq!(watch.observe(one(7)), NodeChange::AddedOrRemoved);
        assert_eq!(
            watch.observe(vec![("midiC1D0".into(), 7), ("midiC2D0".into(), 9)]),
            NodeChange::AddedOrRemoved
        );
        assert_eq!(
            watch.observe(one(8)),
            NodeChange::Recreated(vec!["midiC1D0".into()])
        );
    }

    #[test]
    fn a_port_is_on_the_nodes_of_its_sound_card() {
        let nodes = ["midiC2D0".to_string()];
        assert!(port_on_nodes("name:Keys:Keys MIDI 1 24:0", &nodes));
        assert!(port_on_nodes("name:Keys:Keys MIDI 1 27:1#1", &nodes));
        assert!(!port_on_nodes("name:Pads:Pads MIDI 1 20:0", &nodes));
        assert!(!port_on_nodes(
            "name:Midi Through:Midi Through Port-0 14:0",
            &nodes
        ));
        assert!(port_on_nodes("name:Keys", &nodes));
    }

    #[test]
    fn devices_are_listed_at_most_once_a_second() {
        let mut watch = PortWatch::default();
        let start = Instant::now();
        watch.check(start);
        watch.nodes = Some(vec![("stale".into(), 1)]);
        assert_eq!(watch.check(start + Duration::from_millis(500)), None);
        assert_eq!(watch.nodes, Some(vec![("stale".into(), 1)]));
    }
}
