//! The lane bookkeeping shared by the synth and sample voice pools: two parity partitions that
//! can move to a source worker, and per-slot sorted lane lists kept in step with the voices.

use super::steal_declick::StealDeclick;
use super::types::{INSTRUMENT_SLOT_COUNT, VOICE_PARTITION_COUNT};

#[cfg(any(test, debug_assertions))]
mod invariants;
mod lane_lifecycle;
#[cfg(feature = "routing-tree-executor")]
mod routing;
#[cfg(feature = "routing-tree-executor")]
mod worker;

#[cfg(feature = "routing-tree-executor")]
pub(super) use routing::routing_bank_is_valid;

pub(crate) trait PooledVoice {
    fn is_active(&self) -> bool;
    fn deactivate(&mut self);
    fn instrument_slot(&self) -> usize;
    fn declick(&self) -> &StealDeclick;
    fn declick_mut(&mut self) -> &mut StealDeclick;
    fn is_poisoned(&self) -> bool;
}

pub(crate) trait VoicePartition {
    type Voice: PooledVoice;

    fn new(parity: usize) -> Self;
    fn parity(&self) -> usize;
    fn lanes(&self) -> &[Self::Voice];
    fn lanes_mut(&mut self) -> &mut [Self::Voice];
    fn rebuild_render_lanes(&mut self, lane_slots: &[Option<usize>]);
    /// The partition left at home while the routing bank holds the voices.
    #[cfg(feature = "routing-tree-executor")]
    fn routing_home(parity: usize) -> Self;
    /// Leaves every lane off and no render lanes, keeping any per-lane storage.
    #[cfg(feature = "routing-tree-executor")]
    fn clear_lanes(&mut self);

    /// Ends every voice whose output or filter history went non-finite.
    fn end_poisoned_voices(&mut self) {
        for voice in self
            .lanes_mut()
            .iter_mut()
            .filter(|voice| voice.is_poisoned())
        {
            voice.deactivate();
        }
    }
}

/// Fills `render_lanes` with the partition-local lanes a slot owns, in lane order.
pub(super) fn collect_render_lanes(
    parity: usize,
    lane_slots: &[Option<usize>],
    render_lanes: &mut [usize],
) -> usize {
    let mut count = 0;
    for (global_lane, owner) in lane_slots.iter().enumerate() {
        if owner.is_some() && global_lane % VOICE_PARTITION_COUNT == parity {
            render_lanes[count] = global_lane / VOICE_PARTITION_COUNT;
            count += 1;
        }
    }
    count
}

pub(crate) struct VoicePool<P, const LANES: usize> {
    pub(super) partitions: [Option<Box<P>>; VOICE_PARTITION_COUNT],
    slot_lanes: [[usize; LANES]; INSTRUMENT_SLOT_COUNT],
    slot_lane_counts: [usize; INSTRUMENT_SLOT_COUNT],
    lane_slots: [Option<usize>; LANES],
}

impl<P: VoicePartition, const LANES: usize> VoicePool<P, LANES> {
    pub(super) fn new() -> Self {
        Self {
            partitions: std::array::from_fn(|parity| Some(Box::new(P::new(parity)))),
            slot_lanes: [[0; LANES]; INSTRUMENT_SLOT_COUNT],
            slot_lane_counts: [0; INSTRUMENT_SLOT_COUNT],
            lane_slots: [None; LANES],
        }
    }

    #[cfg(any(test, feature = "routing-tree-executor"))]
    pub(super) fn take_partition(&mut self, parity: usize) -> Option<Box<P>> {
        let partition = self.partitions.get_mut(parity)?.as_mut()?;
        partition.rebuild_render_lanes(&self.lane_slots);
        self.partitions[parity].take()
    }

    /// A home partition with its render lanes rebuilt, rendered where it lives.
    pub(super) fn render_partition(&mut self, parity: usize) -> Option<&mut P> {
        let partition = self.partitions.get_mut(parity)?.as_deref_mut()?;
        partition.rebuild_render_lanes(&self.lane_slots);
        Some(partition)
    }

    #[cfg(test)]
    pub(super) fn install_partition(
        &mut self,
        parity: usize,
        partition: Box<P>,
    ) -> Result<(), Box<P>> {
        let Some(slot) = self.partitions.get_mut(parity) else {
            return Err(partition);
        };
        if partition.parity() != parity || slot.is_some() {
            return Err(partition);
        }
        *slot = Some(partition);
        Ok(())
    }

    pub(super) fn has_home(&self) -> bool {
        self.partitions_home()
    }

    /// Ends the non-finite voices of the partitions at home; a worker sweeps the ones it holds.
    pub(super) fn end_poisoned_voices(&mut self) {
        for partition in self.partitions.iter_mut().flatten() {
            partition.end_poisoned_voices();
        }
    }

    pub(super) fn lane(&self, lane: usize) -> Option<&P::Voice> {
        if !self.partitions_home() {
            return None;
        }
        let (parity, local_lane) = Self::partition_lane(lane)?;
        self.partitions[parity].as_deref()?.lanes().get(local_lane)
    }

    pub(super) fn lane_mut(&mut self, lane: usize) -> Option<&mut P::Voice> {
        if !self.partitions_home() {
            return None;
        }
        let (parity, local_lane) = Self::partition_lane(lane)?;
        self.partitions[parity]
            .as_deref_mut()?
            .lanes_mut()
            .get_mut(local_lane)
    }

    pub(super) fn active_total(&self) -> Option<usize> {
        if !self.partitions_home() {
            return None;
        }
        #[cfg(debug_assertions)]
        self.assert_invariants();
        Some(self.slot_lane_counts.iter().sum())
    }

    pub(super) fn active_count_for_slot(&self, slot: usize) -> Option<usize> {
        if !self.partitions_home() {
            return None;
        }
        let lanes = self.slot_lanes.get(slot)?;
        Some(
            lanes[..self.slot_lane_counts[slot]]
                .iter()
                .filter(|lane| self.lane(**lane).is_some_and(P::Voice::is_active))
                .count(),
        )
    }

    pub(super) fn first_inactive_lane(&self) -> Option<usize> {
        if !self.partitions_home() {
            return None;
        }
        (0..LANES).find(|lane| self.lane(*lane).is_some_and(|voice| !voice.is_active()))
    }

    pub(super) fn slot_lanes(&self, slot: usize) -> Option<&[usize]> {
        if !self.partitions_home() {
            return None;
        }
        Some(&self.slot_lanes.get(slot)?[..self.slot_lane_counts[slot]])
    }

    pub(super) fn compact_slot_lanes(&mut self, slot: usize) -> bool {
        if !self.partitions_home() || slot >= INSTRUMENT_SLOT_COUNT {
            return false;
        }
        let mut write = 0;
        let count = self.slot_lane_counts[slot];
        for read in 0..count {
            let lane = self.slot_lanes[slot][read];
            if self.lane(lane).is_some_and(P::Voice::is_active) {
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
        if !self.partitions_home()
            || Self::partition_lane(lane).is_none()
            || slot >= INSTRUMENT_SLOT_COUNT
        {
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
        if !self.partitions_home()
            || Self::partition_lane(lane).is_none()
            || slot >= INSTRUMENT_SLOT_COUNT
        {
            return false;
        }
        if victim_lane.is_some_and(|victim| victim != lane) {
            return false;
        }
        if victim_lane == Some(lane) {
            if !self.lane(lane).is_some_and(P::Voice::is_active) {
                return false;
            }
        } else if self.lane(lane).is_some_and(P::Voice::is_active) {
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

    pub(super) fn partitions_home(&self) -> bool {
        matches!(
            (&self.partitions[0], &self.partitions[1]),
            (Some(first), Some(second)) if first.parity() == 0 && second.parity() == 1
        )
    }

    pub(super) fn partition_lane(lane: usize) -> Option<(usize, usize)> {
        (lane < LANES).then_some((lane % VOICE_PARTITION_COUNT, lane / VOICE_PARTITION_COUNT))
    }
}
