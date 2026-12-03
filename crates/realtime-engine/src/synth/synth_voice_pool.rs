#[cfg(test)]
use super::pluck_string::PluckRing;
use super::runtime_state::Voice;
pub(super) use super::synth_voice_partition::SynthVoicePartition;
#[cfg(test)]
use super::types::INSTRUMENT_SLOT_COUNT;
use super::types::SYNTH_VOICE_LANE_CAPACITY;
use super::voice_pool::VoicePool;

pub(super) type SynthVoicePool = VoicePool<SynthVoicePartition, SYNTH_VOICE_LANE_CAPACITY>;

#[cfg(feature = "routing-tree-executor")]
mod routing;

impl SynthVoicePool {
    pub(super) fn replace_lane_for_admission(
        &mut self,
        lane: usize,
        slot: usize,
        victim_lane: Option<usize>,
        voice: Voice,
    ) -> bool {
        if !self.admission_target_is_valid(lane, slot, victim_lane) {
            return false;
        }
        let assigned = self.assign_lane(lane, slot);
        debug_assert!(assigned);
        if !assigned {
            return false;
        }
        *self.lane_mut(lane).expect("validated target lane") = voice;
        true
    }

    #[cfg(test)]
    pub(super) fn lane_and_ring_mut(
        &mut self,
        lane: usize,
    ) -> Option<(&mut Voice, &mut PluckRing)> {
        if !self.partitions_home() {
            return None;
        }
        let (parity, local_lane) = Self::partition_lane(lane)?;
        self.partitions[parity]
            .as_deref_mut()?
            .lane_and_ring_mut(local_lane)
    }
}

#[cfg(test)]
mod tests {
    use super::super::voice_pool::VoicePartition;
    use super::*;

    const TEST_LANES: usize = 9;
    const _: () = assert!(SYNTH_VOICE_LANE_CAPACITY >= TEST_LANES);

    #[test]
    fn one_slot_can_assign_and_iterate_more_than_eight_lanes() {
        let mut pool = SynthVoicePool::new();
        for lane in 0..TEST_LANES {
            assert!(pool.assign_lane(lane, 0));
            pool.lane_mut(lane).expect("home partition lane").active = true;
        }

        assert_eq!(
            pool.slot_lanes(0).unwrap(),
            (0..TEST_LANES).collect::<Vec<_>>()
        );
        assert_eq!(pool.active_count_for_slot(0), Some(TEST_LANES));
        pool.assert_invariants();
    }

    #[test]
    fn repeated_assignment_compaction_and_reuse_preserve_invariants() {
        let mut pool = SynthVoicePool::new();
        for round in 0..32 {
            for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
                let slot = (lane + round) % INSTRUMENT_SLOT_COUNT;
                assert!(pool.assign_lane(lane, slot));
                let voice = pool.lane_mut(lane).expect("home partition lane");
                voice.instrument_slot = slot as u8;
                voice.active = true;
            }
            for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
                if (lane + round) % 3 == 0 {
                    pool.lane_mut(lane).expect("home partition lane").active = false;
                }
            }
            for slot in 0..INSTRUMENT_SLOT_COUNT {
                assert!(pool.compact_slot_lanes(slot));
            }
            pool.assert_invariants();
        }

        for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
            pool.lane_mut(lane).expect("home partition lane").active = false;
        }
        for slot in 0..INSTRUMENT_SLOT_COUNT {
            assert!(pool.compact_slot_lanes(slot));
        }
        pool.assert_invariants();

        for lane in 0..TEST_LANES {
            assert!(pool.assign_lane(lane, 0));
            let voice = pool.lane_mut(lane).expect("home partition lane");
            voice.instrument_slot = 0;
            voice.active = true;
        }
        pool.assert_invariants();
    }

    #[test]
    fn parity_mapping_is_complete_and_disjoint() {
        let mut seen = [false; SYNTH_VOICE_LANE_CAPACITY];
        for (lane, mapped) in seen.iter_mut().enumerate() {
            let (parity, local) = SynthVoicePool::partition_lane(lane).expect("mapped lane");
            assert_eq!(parity, lane % 2);
            assert_eq!(local, lane / 2);
            assert!(!*mapped);
            *mapped = true;
        }
        assert!(seen.into_iter().all(|mapped| mapped));
    }

    #[test]
    fn partition_take_install_rejects_wrong_duplicate_and_missing_ownership() {
        let mut pool = SynthVoicePool::new();
        let partition = pool.take_partition(0).expect("partition 0 home");
        assert!(!pool.has_home());
        assert!(pool.lane(0).is_none());
        assert!(pool.slot_lanes(0).is_none());
        assert!(!pool.assign_lane(0, 0));
        let partition = pool
            .install_partition(1, partition)
            .expect_err("wrong parity must be rejected");
        assert!(pool.install_partition(0, partition).is_ok());
        assert!(pool
            .install_partition(0, Box::new(SynthVoicePartition::new(0)))
            .is_err());
        assert!(pool.has_home());
        assert!(pool.take_partition(2).is_none());
    }
}

#[cfg(test)]
mod render_tests;
