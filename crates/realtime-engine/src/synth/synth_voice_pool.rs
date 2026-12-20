use super::runtime_state::Voice;
#[cfg(test)]
use super::types::INSTRUMENT_SLOT_COUNT;
use super::types::SYNTH_VOICE_LANE_CAPACITY;
use super::voice_pool::VoicePool;

pub(super) type SynthVoicePool = VoicePool<Voice, SYNTH_VOICE_LANE_CAPACITY>;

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
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_LANES: usize = 9;
    const _: () = assert!(SYNTH_VOICE_LANE_CAPACITY >= TEST_LANES);

    #[test]
    fn one_slot_can_assign_and_iterate_more_than_eight_lanes() {
        let mut pool = SynthVoicePool::new(SYNTH_VOICE_LANE_CAPACITY);
        for lane in 0..TEST_LANES {
            assert!(pool.assign_lane(lane, 0));
            pool.lane_mut(lane).expect("home lane").active = true;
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
        let mut pool = SynthVoicePool::new(SYNTH_VOICE_LANE_CAPACITY);
        for round in 0..32 {
            for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
                let slot = (lane + round) % INSTRUMENT_SLOT_COUNT;
                assert!(pool.assign_lane(lane, slot));
                let voice = pool.lane_mut(lane).expect("home lane");
                voice.instrument_slot = slot as u8;
                voice.active = true;
            }
            for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
                if (lane + round) % 3 == 0 {
                    pool.lane_mut(lane).expect("home lane").active = false;
                }
            }
            for slot in 0..INSTRUMENT_SLOT_COUNT {
                assert!(pool.compact_slot_lanes(slot));
            }
            pool.assert_invariants();
        }

        for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
            pool.lane_mut(lane).expect("home lane").active = false;
        }
        for slot in 0..INSTRUMENT_SLOT_COUNT {
            assert!(pool.compact_slot_lanes(slot));
        }
        pool.assert_invariants();

        for lane in 0..TEST_LANES {
            assert!(pool.assign_lane(lane, 0));
            let voice = pool.lane_mut(lane).expect("home lane");
            voice.instrument_slot = 0;
            voice.active = true;
        }
        pool.assert_invariants();
    }

    #[test]
    fn partition_order_visits_every_even_lane_then_every_odd_lane() {
        let order: Vec<_> = super::super::voice_pool::partition_order(6).collect();
        assert_eq!(order, [0, 2, 4, 1, 3, 5]);
    }

    #[cfg(feature = "routing-tree-executor")]
    #[test]
    fn lanes_away_in_a_routing_bank_leave_no_home_until_installed() {
        let mut pool = SynthVoicePool::new(SYNTH_VOICE_LANE_CAPACITY);
        assert!(pool.assign_lane(3, 2));
        let voice = pool.lane_mut(3).expect("home lane");
        voice.active = true;
        voice.instrument_slot = 2;
        let mut bank = Box::new([Voice::off(); SYNTH_VOICE_LANE_CAPACITY]);

        assert!(pool.take_lanes_into(&mut bank));
        assert!(!pool.has_home());
        assert!(pool.lane(0).is_none());
        assert!(pool.slot_lanes(0).is_none());
        assert!(!pool.assign_lane(0, 0));
        assert!(bank[3].active);
        assert!(!pool.take_lanes_into(&mut bank));

        assert!(pool.install_lanes_from(&mut bank));
        assert!(pool.has_home());
        assert!(!pool.install_lanes_from(&mut bank));
        assert_eq!(pool.slot_lanes(2), Some(&[3][..]));
        assert!(bank.iter().all(|voice| !voice.active));
        pool.assert_invariants();
    }
}

#[cfg(test)]
mod render_tests;
