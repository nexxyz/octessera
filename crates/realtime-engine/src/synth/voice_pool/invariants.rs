use super::super::types::INSTRUMENT_SLOT_COUNT;
use super::{PooledVoice, VoicePartition, VoicePool};

impl<P: VoicePartition, const LANES: usize> VoicePool<P, LANES> {
    pub(in crate::synth) fn assert_invariants(&self) {
        assert!(self.partitions_home());
        let mut ownership_counts = [0; LANES];
        for slot in 0..INSTRUMENT_SLOT_COUNT {
            let count = self.slot_lane_counts[slot];
            assert!(count <= LANES);
            for &lane in &self.slot_lanes[slot][..count] {
                assert!(lane < LANES);
                ownership_counts[lane] += 1;
                assert_eq!(self.lane_slots[lane], Some(slot));
                let voice = self.lane(lane).expect("home partition lane");
                assert!(voice.is_active());
                assert_eq!(voice.instrument_slot(), slot);
            }
        }
        for (lane, &ownership_count) in ownership_counts.iter().enumerate() {
            match self.lane_slots[lane] {
                Some(slot) => {
                    assert!(slot < INSTRUMENT_SLOT_COUNT);
                    assert_eq!(ownership_count, 1);
                }
                None => {
                    assert_eq!(ownership_count, 0);
                    let voice = self.lane(lane).expect("home partition lane");
                    assert!(!voice.is_active());
                }
            }
        }
    }
}
