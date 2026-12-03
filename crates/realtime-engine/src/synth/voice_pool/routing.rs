use super::super::types::{INSTRUMENT_SLOT_COUNT, VOICE_PARTITION_COUNT};
use super::{PooledVoice, VoicePartition, VoicePool};

impl<P: VoicePartition, const LANES: usize> VoicePool<P, LANES> {
    /// Hands each home lane to `drain_lane` with its partition and local index, then leaves both
    /// partitions cleared at home and no lane owned.
    pub(in crate::synth) fn drain_home_lanes(
        &mut self,
        mut drain_lane: impl FnMut(usize, &mut P, usize),
    ) -> bool {
        if !self.partitions_home() || !self.routing_bank_metadata_valid() {
            return false;
        }
        let Some(mut first) = self.partitions[0].take() else {
            return false;
        };
        let Some(mut second) = self.partitions[1].take() else {
            self.partitions[0] = Some(first);
            return false;
        };
        for lane in 0..LANES {
            let partition = if lane % VOICE_PARTITION_COUNT == 0 {
                &mut first
            } else {
                &mut second
            };
            drain_lane(lane, partition, lane / VOICE_PARTITION_COUNT);
        }
        for mut partition in [first, second] {
            partition.clear_lanes();
            let parity = partition.parity();
            self.partitions[parity] = Some(partition);
        }
        self.reset_lane_ownership();
        true
    }

    /// Fills each home lane through `fill_lane`, then gives every active lane to its slot.
    pub(in crate::synth) fn fill_home_lanes(
        &mut self,
        mut fill_lane: impl FnMut(usize, &mut P, usize),
    ) -> bool {
        if !self.partitions_home() {
            return false;
        }
        self.reset_lane_ownership();
        for lane in 0..LANES {
            let (parity, local) = (lane % VOICE_PARTITION_COUNT, lane / VOICE_PARTITION_COUNT);
            let partition = self.partitions[parity]
                .as_deref_mut()
                .expect("home partition");
            fill_lane(lane, partition, local);
        }
        for lane in 0..LANES {
            let Some(voice) = self.lane(lane) else {
                return false;
            };
            if voice.is_active() && !self.assign_lane(lane, voice.instrument_slot()) {
                return false;
            }
        }
        true
    }

    pub(in crate::synth) fn restore_empty_routing_home(&mut self) -> bool {
        if !self.partitions_home() && !self.partitions.iter().all(Option::is_none) {
            return false;
        }
        self.partitions[0] = Some(Box::new(P::routing_home(0)));
        self.partitions[1] = Some(Box::new(P::routing_home(1)));
        true
    }

    fn routing_bank_metadata_valid(&self) -> bool {
        (0..LANES).all(|lane| {
            let voice = self.lane(lane).expect("home partition lane");
            !voice.is_active() || voice.instrument_slot() < INSTRUMENT_SLOT_COUNT
        })
    }
}

pub(in crate::synth) fn routing_bank_is_valid<V: PooledVoice>(bank: &[V]) -> bool {
    bank.iter()
        .all(|voice| !voice.is_active() || voice.instrument_slot() < INSTRUMENT_SLOT_COUNT)
}
