use super::*;

const TEST_LANES: usize = 9;
const _: () = assert!(SAMPLE_VOICE_LANE_CAPACITY >= TEST_LANES);

#[test]
fn one_slot_can_assign_and_iterate_more_than_eight_lanes() {
    let mut pool = SampleVoicePool::new(SAMPLE_VOICE_LANE_CAPACITY);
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
fn repeated_assignment_compaction_clearing_and_reuse_preserve_invariants() {
    let mut pool = SampleVoicePool::new(SAMPLE_VOICE_LANE_CAPACITY);
    for round in 0..32 {
        for lane in 0..SAMPLE_VOICE_LANE_CAPACITY {
            let slot = (lane + round) % INSTRUMENT_SLOT_COUNT;
            assert!(pool.assign_lane(lane, slot));
            let voice = pool.lane_mut(lane).expect("home lane");
            voice.instrument_slot = slot as u8;
            voice.active = true;
        }
        for lane in 0..SAMPLE_VOICE_LANE_CAPACITY {
            if (lane + round) % 3 == 0 {
                pool.lane_mut(lane).expect("home lane").active = false;
            }
        }
        for slot in 0..INSTRUMENT_SLOT_COUNT {
            assert!(pool.compact_slot_lanes(slot));
        }
        pool.assert_invariants();
    }

    assert!(pool.clear_slot(0).is_some());
    pool.assert_invariants();
    assert!(pool.clear_all().is_some());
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
fn owned_lanes_render_in_partition_order_after_ownership_changes() {
    let mut pool = SampleVoicePool::new(SAMPLE_VOICE_LANE_CAPACITY);
    let capacity = SAMPLE_VOICE_LANE_CAPACITY;
    for (lane, slot) in [
        (0, 0),
        (1, 1),
        (3, 2),
        (6, 3),
        (capacity - 2, 4),
        (capacity - 1, 5),
    ] {
        assert!(pool.assign_lane(lane, slot));
        pool.lane_mut(lane).expect("home lane").active = true;
    }

    assert_eq!(
        owned_lanes(&mut pool),
        [0, 6, capacity - 2, 1, 3, capacity - 1]
    );

    pool.lane_mut(6).expect("home lane").active = false;
    assert!(pool.compact_slot_lanes(3));
    assert!(pool.assign_lane(8, 6));
    pool.lane_mut(8).expect("home lane").active = true;
    assert_eq!(
        owned_lanes(&mut pool),
        [0, 8, capacity - 2, 1, 3, capacity - 1]
    );
}

fn owned_lanes(pool: &mut SampleVoicePool) -> Vec<usize> {
    let mut lanes = Vec::new();
    pool.for_each_owned_lane(|lane, _| lanes.push(lane));
    lanes
}

#[test]
fn fixed_retirement_holds_every_physical_sample_lane() {
    let mut pool = SampleVoicePool::new(SAMPLE_VOICE_LANE_CAPACITY);
    for lane in 0..SAMPLE_VOICE_LANE_CAPACITY {
        let slot = lane % INSTRUMENT_SLOT_COUNT;
        assert!(pool.assign_lane(lane, slot));
        let voice = pool.lane_mut(lane).expect("home lane");
        voice.active = true;
        voice.instrument_slot = slot as u8;
        voice.buffer = Some(SampleBuffer {
            samples: vec![lane as f32].into(),
            channels: 1,
            sample_rate: 48_000,
        });
    }

    let retired = pool.clear_all().expect("home lanes");

    assert_eq!(retired.len(), SAMPLE_VOICE_LANE_CAPACITY);
    assert_eq!(pool.active_total(), Some(0));
}

#[test]
fn active_total_tracks_compaction_clear_and_routing_bank_ownership() {
    let mut pool = SampleVoicePool::new(SAMPLE_VOICE_LANE_CAPACITY);
    for (lane, slot) in [(0, 0), (1, 1), (2, 0)] {
        assert!(pool.assign_lane(lane, slot));
        let voice = pool.lane_mut(lane).expect("home lane");
        voice.active = true;
        voice.instrument_slot = slot as u8;
    }
    assert_eq!(pool.active_total(), Some(3));

    pool.lane_mut(1).expect("home lane").active = false;
    assert!(pool.compact_slot_lanes(1));
    assert_eq!(pool.active_total(), Some(2));

    assert!(pool.deactivate_lane(0));
    assert_eq!(pool.active_total(), Some(1));
    assert!(pool.clear_slot(0).is_some());
    assert_eq!(pool.active_total(), Some(0));
    pool.assert_invariants();

    #[cfg(feature = "routing-tree-executor")]
    {
        let mut bank = Box::new(std::array::from_fn(|_| SampleVoice::off()));
        assert!(pool.take_lanes_into(&mut bank));
        assert_eq!(pool.active_total(), None);
        assert!(pool.install_lanes_from(&mut bank));
        assert_eq!(pool.active_total(), Some(0));
    }
    pool.assert_invariants();
}

#[test]
fn retirement_overflow_rejects_without_taking_sample_handle() {
    let mut retired = RetiredSampleVoices::default();
    for lane in 0..SAMPLE_VOICE_RETIREMENT_CAPACITY {
        let mut voice = SampleVoice::off();
        voice.buffer = Some(SampleBuffer {
            samples: vec![lane as f32].into(),
            channels: 1,
            sample_rate: 48_000,
        });
        assert!(retired.push(&mut voice));
        assert!(voice.buffer.is_none());
    }

    let mut rejected = SampleVoice::off();
    rejected.buffer = Some(SampleBuffer {
        samples: vec![f32::MAX].into(),
        channels: 1,
        sample_rate: 48_000,
    });
    let samples = rejected
        .buffer
        .as_ref()
        .expect("rejected sample handle")
        .samples
        .clone();

    assert!(!retired.push(&mut rejected));
    assert!(rejected
        .buffer
        .as_ref()
        .is_some_and(|buffer| std::sync::Arc::ptr_eq(&buffer.samples, &samples)));
}

#[test]
fn stealing_takes_the_quietest_voice_then_the_oldest_not_the_lowest_lane() {
    let mut pool = SampleVoicePool::new(SAMPLE_VOICE_LANE_CAPACITY);
    let mut start = |lane: usize, slot: usize, started_sample: u64, level: f32| {
        assert!(pool.assign_lane(lane, slot));
        let voice = pool.lane_mut(lane).expect("home lane");
        voice.instrument_slot = slot as u8;
        voice.active = true;
        voice.velocity = 100;
        voice.started_sample = started_sample;
        voice.gain = 1.0;
        voice.shape.amp_env.level = level;
    };
    start(0, 0, 900, 1.0);
    start(1, 0, 300, 1.0);
    start(2, 0, 200, 1.0);
    start(3, 0, 400, 0.2);
    start(4, 1, 500, 1.0);
    start(5, 1, 100, 1.0);
    let now = 48_000;
    let lane = |pool: &SampleVoicePool, slot| {
        pool.slot_steal_candidate(slot, now, 48_000, 0)
            .map(|candidate| candidate.lane)
    };
    assert_eq!(lane(&pool, 0), Some(3));
    assert_eq!(lane(&pool, 1), Some(5));
    pool.lane_mut(3).unwrap().shape.amp_env.level = 1.0;
    assert_eq!(lane(&pool, 0), Some(2));
    pool.lane_mut(5).unwrap().declick.begin_fade();
    assert_eq!(lane(&pool, 1), Some(4));
}
