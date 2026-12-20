//! The lane bookkeeping shared by the synth and sample voice pools: one flat bank of voices that
//! can move to the routing-tree workers, and per-slot sorted lane lists kept in step with them.

use super::steal_declick::StealDeclick;
use super::types::{INSTRUMENT_SLOT_COUNT, VOICE_PARTITION_COUNT};

#[cfg(any(test, debug_assertions))]
mod invariants;
mod lane_lifecycle;
#[cfg(feature = "routing-tree-executor")]
mod routing;

pub(crate) trait PooledVoice {
    fn off() -> Self;
    fn is_active(&self) -> bool;
    fn deactivate(&mut self);
    fn instrument_slot(&self) -> usize;
    fn declick(&self) -> &StealDeclick;
    fn declick_mut(&mut self) -> &mut StealDeclick;
    fn last_output(&self) -> f32;
    fn is_poisoned(&self) -> bool;
}

/// Lanes in render order: every even lane, then every odd lane. The bit-exact parity tests pin
/// this order, because each instrument's voices are summed in it.
pub(super) fn partition_order(lanes: usize) -> impl Iterator<Item = usize> {
    (0..VOICE_PARTITION_COUNT)
        .flat_map(move |parity| (parity..lanes).step_by(VOICE_PARTITION_COUNT))
}

pub(crate) struct VoicePool<V, const LANES: usize> {
    voices: Box<[V; LANES]>,
    /// The lanes in use: the device's voice cap. Voices never take a lane past it.
    lanes: usize,
    /// False while a routing bank holds the voices; `voices` then holds that bank's empty lanes.
    home: bool,
    slot_lanes: [[usize; LANES]; INSTRUMENT_SLOT_COUNT],
    slot_lane_counts: [usize; INSTRUMENT_SLOT_COUNT],
    lane_slots: [Option<usize>; LANES],
}

impl<V: PooledVoice, const LANES: usize> VoicePool<V, LANES> {
    pub(super) fn new(lanes: usize) -> Self {
        assert!(
            (1..=LANES).contains(&lanes),
            "voice cap outside the lane pool"
        );
        Self {
            voices: Box::new(std::array::from_fn(|_| V::off())),
            lanes,
            home: true,
            slot_lanes: [[0; LANES]; INSTRUMENT_SLOT_COUNT],
            slot_lane_counts: [0; INSTRUMENT_SLOT_COUNT],
            lane_slots: [None; LANES],
        }
    }

    /// Hands every owned lane to `render` in partition order.
    pub(super) fn for_each_owned_lane(&mut self, mut render: impl FnMut(usize, &mut V)) {
        if !self.home {
            return;
        }
        for lane in partition_order(self.lanes) {
            if self.lane_slots[lane].is_some() {
                render(lane, &mut self.voices[lane]);
            }
        }
    }

    /// Ends the non-finite voices at home; a worker sweeps the ones its bank holds.
    pub(super) fn end_poisoned_voices(&mut self) {
        if !self.home {
            return;
        }
        for voice in self.voices.iter_mut().filter(|voice| voice.is_poisoned()) {
            voice.deactivate();
        }
    }

    pub(super) fn lane(&self, lane: usize) -> Option<&V> {
        if !self.home {
            return None;
        }
        self.voices.get(lane)
    }

    pub(super) fn lane_mut(&mut self, lane: usize) -> Option<&mut V> {
        if !self.home {
            return None;
        }
        self.voices.get_mut(lane)
    }

    pub(super) fn active_total(&self) -> Option<usize> {
        if !self.home {
            return None;
        }
        #[cfg(debug_assertions)]
        self.assert_invariants();
        Some(self.slot_lane_counts.iter().sum())
    }

    pub(super) fn active_count_for_slot(&self, slot: usize) -> Option<usize> {
        if !self.home {
            return None;
        }
        let lanes = self.slot_lanes.get(slot)?;
        Some(
            lanes[..self.slot_lane_counts[slot]]
                .iter()
                .filter(|lane| self.lane(**lane).is_some_and(V::is_active))
                .count(),
        )
    }

    pub(super) fn first_inactive_lane(&self) -> Option<usize> {
        if !self.home {
            return None;
        }
        self.voices[..self.lanes]
            .iter()
            .position(|voice| !voice.is_active())
    }

    pub(super) fn inactive_lane_count(&self) -> usize {
        if !self.home {
            return 0;
        }
        self.voices[..self.lanes]
            .iter()
            .filter(|voice| !voice.is_active())
            .count()
    }

    pub(super) fn slot_lanes(&self, slot: usize) -> Option<&[usize]> {
        if !self.home {
            return None;
        }
        Some(&self.slot_lanes.get(slot)?[..self.slot_lane_counts[slot]])
    }

    pub(super) fn compact_slot_lanes(&mut self, slot: usize) -> bool {
        if !self.home || slot >= INSTRUMENT_SLOT_COUNT {
            return false;
        }
        let mut write = 0;
        let count = self.slot_lane_counts[slot];
        for read in 0..count {
            let lane = self.slot_lanes[slot][read];
            if self.voices[lane].is_active() {
                self.slot_lanes[slot][write] = lane;
                write += 1;
            } else {
                self.lane_slots[lane] = None;
            }
        }
        self.slot_lane_counts[slot] = write;
        true
    }

    pub(super) fn assign_lane(&mut self, lane: usize, slot: usize) -> bool {
        if !self.home || lane >= LANES || slot >= INSTRUMENT_SLOT_COUNT {
            return false;
        }
        if self.lane_slots[lane] == Some(slot) {
            return true;
        }
        if let Some(previous_slot) = self.lane_slots[lane] {
            self.remove_lane(previous_slot, lane);
        }
        let count = self.slot_lane_counts[slot];
        if count >= LANES {
            return false;
        }
        let mut insert = count;
        while insert > 0 && self.slot_lanes[slot][insert - 1] > lane {
            self.slot_lanes[slot][insert] = self.slot_lanes[slot][insert - 1];
            insert -= 1;
        }
        self.slot_lanes[slot][insert] = lane;
        self.slot_lane_counts[slot] = count + 1;
        self.lane_slots[lane] = Some(slot);
        true
    }

    /// Whether `lane` may take a new voice for `slot`: free, or the active steal victim, and the
    /// slot still has room if the lane is not already its own.
    pub(super) fn admission_target_is_valid(
        &self,
        lane: usize,
        slot: usize,
        victim_lane: Option<usize>,
    ) -> bool {
        if !self.home || lane >= LANES || slot >= INSTRUMENT_SLOT_COUNT {
            return false;
        }
        if victim_lane.is_some_and(|victim| victim != lane) {
            return false;
        }
        if victim_lane == Some(lane) {
            if !self.voices[lane].is_active() {
                return false;
            }
        } else if self.voices[lane].is_active() {
            return false;
        }
        if victim_lane.is_some_and(|victim| self.lane_slots[victim].is_none()) {
            return false;
        }
        self.lane_slots[lane] == Some(slot) || self.slot_lane_counts[slot] < LANES
    }

    /// Drops every slot's lane list; the voices stay where they are.
    pub(super) fn reset_lane_ownership(&mut self) {
        self.slot_lanes = [[0; LANES]; INSTRUMENT_SLOT_COUNT];
        self.slot_lane_counts = [0; INSTRUMENT_SLOT_COUNT];
        self.lane_slots = [None; LANES];
    }

    /// Drops one slot's lane list; the voices stay where they are.
    pub(super) fn release_slot_lanes(&mut self, slot: usize) {
        let count = self.slot_lane_counts[slot];
        for index in 0..count {
            let lane = self.slot_lanes[slot][index];
            self.lane_slots[lane] = None;
        }
        self.slot_lane_counts[slot] = 0;
    }

    fn remove_lane(&mut self, slot: usize, lane: usize) {
        let count = self.slot_lane_counts[slot];
        let Some(index) = self.slot_lanes[slot][..count]
            .iter()
            .position(|candidate| *candidate == lane)
        else {
            return;
        };
        for shift in index..count - 1 {
            self.slot_lanes[slot][shift] = self.slot_lanes[slot][shift + 1];
        }
        self.slot_lane_counts[slot] = count - 1;
        self.lane_slots[lane] = None;
    }

    pub(super) fn lanes(&self) -> usize {
        self.lanes
    }

    pub(super) fn has_home(&self) -> bool {
        self.home
    }
}
