//! A scan in `mono` lanes plays one note per lane (a position along the scan line: a row of the
//! section on a column scan, a column on a row scan) and instrument: a note-on from the lane
//! first ends the lane's last note, and a note-off ends that last note rather than the pitch of
//! the tile it fires on. The lane remembers the pitch and the tile that started its last note, so
//! the release names that note's own pitch and pad voice; it is the lane's only memory, and
//! every drain forgets it.

use super::link_arp_pool::TurnHolder;
use super::link_events::LinkRelease;
use super::live_keys::LiveFinger;
use super::pad::Pad;
use super::player::ArpTurn;
use super::{
    scan_line_strategy, NativeLinkLayer, NativeRunner, ScanLanes, ScanMode, GRID_HEIGHT, GRID_WIDTH,
};
use platform_core::{MusicalEvent, TickStrategy, TileTriggerIntent, INSTRUMENT_COUNT};

const LANES: usize = if GRID_WIDTH > GRID_HEIGHT {
    GRID_WIDTH
} else {
    GRID_HEIGHT
};

/// The last note each lane of a mono scan played, per instrument slot, with the tile that started
/// it.
#[derive(Clone, Debug)]
pub(super) struct MonoLanes {
    last: [[Option<LaneNote>; INSTRUMENT_COUNT]; LANES],
}

#[derive(Clone, Copy, Debug)]
struct LaneNote {
    pitch: u8,
    x: usize,
    y: usize,
}

impl Default for MonoLanes {
    fn default() -> Self {
        Self {
            last: [[None; INSTRUMENT_COUNT]; LANES],
        }
    }
}

impl MonoLanes {
    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }

    /// Moves each lane's last note to the pitch `renamed` gives the key of its slot and tile, as
    /// a pitch move moves the keys of its layer's Arp pools.
    pub(super) fn repitch(&mut self, renamed: impl Fn(u8, usize, u8) -> Option<u8>) {
        for lane in &mut self.last {
            for (slot, note) in lane.iter_mut().enumerate() {
                if let Some(note) = note {
                    let tile = note.y * GRID_WIDTH + note.x;
                    note.pitch = renamed(slot as u8, tile, note.pitch).unwrap_or(note.pitch);
                }
            }
        }
    }
}

/// The lane a scanned tile plays in: its position along the scan line, whichever section the line
/// is in.
pub(super) fn scan_lane(link: &NativeLinkLayer, intent: &TileTriggerIntent) -> usize {
    let strategy = scan_line_strategy(
        link.scan_axis,
        link.scan_direction,
        link.scan_sections,
        link.scan_mapping,
    );
    platform_core::scan_line_position(GRID_WIDTH, GRID_HEIGHT, intent.x, intent.y, &strategy)
}

/// The scan line of a scanning layer, or none, to tell what holds an Arp turn.
pub(super) struct ScanLine(Option<TickStrategy>);

impl ScanLine {
    pub(super) fn of(link: &NativeLinkLayer) -> Self {
        Self((link.scan_mode == ScanMode::Scanning).then(|| link.scan_line_strategy()))
    }

    /// What holds the turn of a key on `pad`: its lane when the line reads it, its tile off a scan
    /// and under a finger.
    pub(super) fn holder(&self, pad: Option<Pad>, finger: Option<LiveFinger>) -> TurnHolder {
        let Some(pad) = pad else {
            return TurnHolder::Key;
        };
        match &self.0 {
            Some(strategy) if finger.is_none() => {
                let (x, y) = pad.tile();
                let lane =
                    platform_core::scan_line_position(GRID_WIDTH, GRID_HEIGHT, x, y, strategy);
                TurnHolder::Lane(lane as u8)
            }
            _ => TurnHolder::Tile(pad),
        }
    }

    /// Whose turn on `layer` `release` ends.
    pub(super) fn turn(&self, layer: usize, release: &LinkRelease) -> ArpTurn {
        ArpTurn {
            layer: layer as u8,
            holder: self.holder(release.key.pad, release.finger),
            finger: release.finger,
        }
    }
}

/// A mono scan's events with their intents and Delay Stamps.
type MonoLaneEvents = (Vec<MusicalEvent>, Vec<Option<TileTriggerIntent>>, Vec<u8>);

impl NativeRunner {
    /// Note-offs for the mono lanes that the step's Offs of unstamped tiles fire in, each naming
    /// the lane's own last note on the Off row's instrument, with the Off's tile, so the lane ends
    /// it as any Off does; none when the layer does not scan in mono lanes or a lane holds no
    /// note.
    pub(super) fn mono_lane_ends(
        &self,
        layer_index: usize,
        offs: &[TileTriggerIntent],
    ) -> (Vec<MusicalEvent>, Vec<Option<TileTriggerIntent>>) {
        let mut ends = (Vec::new(), Vec::new());
        let Some(layer) = self.layers.get(layer_index) else {
            return ends;
        };
        let link = &layer.link;
        let slot = link.deactivate.slot;
        if link.scan_mode != ScanMode::Scanning
            || link.scan_lanes != ScanLanes::Mono
            || slot >= INSTRUMENT_COUNT
        {
            return ends;
        }
        for intent in offs {
            let lane = scan_lane(link, intent);
            if let Some(last) = layer
                .mono_lanes
                .last
                .get(lane)
                .and_then(|slots| slots[slot])
            {
                ends.0.push(MusicalEvent::NoteOff {
                    channel: slot as u8,
                    note: last.pitch,
                });
                ends.1.push(Some(intent.clone()));
            }
        }
        ends
    }

    /// The step's events as a mono scan plays them, each with its intent; None when the layer
    /// plays poly lanes or does not scan. Every event keeps the Delay Stamp of the tile under the
    /// line, so the note-off that ends a lane's note waits for the dark tile's stamp, or for the
    /// lit tile's when the next note-on replaces it, not for the stamp of the tile that started it.
    pub(super) fn mono_lane_events(
        &mut self,
        layer_index: usize,
        events: &[MusicalEvent],
        intents: &[Option<TileTriggerIntent>],
    ) -> Option<MonoLaneEvents> {
        let layer = self.layers.get_mut(layer_index)?;
        let link = &layer.link;
        if link.scan_mode != ScanMode::Scanning || link.scan_lanes != ScanLanes::Mono {
            return None;
        }
        let mut out_events = Vec::with_capacity(events.len() + 4);
        let mut out_intents = Vec::with_capacity(events.len() + 4);
        let mut out_stamps = Vec::with_capacity(events.len() + 4);
        for (event, intent) in events.iter().zip(intents) {
            let stamp = link.intent_stamp(intent.as_ref());
            let lane_slot = intent.as_ref().and_then(|intent| {
                let lane = scan_lane(link, intent);
                let slot = match *event {
                    MusicalEvent::NoteOn { channel, .. }
                    | MusicalEvent::NoteOff { channel, .. } => usize::from(channel),
                    MusicalEvent::Cc { .. } => return None,
                };
                (lane < LANES && slot < INSTRUMENT_COUNT).then_some((lane, slot))
            });
            let Some((lane, slot)) = lane_slot else {
                out_events.push(event.clone());
                out_intents.push(intent.clone());
                out_stamps.push(stamp);
                continue;
            };
            let last = &mut layer.mono_lanes.last[lane][slot];
            let previous = match *event {
                MusicalEvent::NoteOn { note, .. } => last.replace(LaneNote {
                    pitch: note,
                    x: intent.as_ref().map_or(0, |intent| intent.x),
                    y: intent.as_ref().map_or(0, |intent| intent.y),
                }),
                MusicalEvent::NoteOff { .. } | MusicalEvent::Cc { .. } => last.take(),
            };
            if let Some(previous) = previous {
                out_events.push(MusicalEvent::NoteOff {
                    channel: slot as u8,
                    note: previous.pitch,
                });
                out_intents.push(intent.clone().map(|mut intent| {
                    (intent.x, intent.y) = (previous.x, previous.y);
                    intent
                }));
                out_stamps.push(stamp);
            }
            if matches!(event, MusicalEvent::NoteOn { .. }) {
                out_events.push(event.clone());
                out_intents.push(intent.clone());
                out_stamps.push(stamp);
            }
        }
        Some((out_events, out_intents, out_stamps))
    }
}
