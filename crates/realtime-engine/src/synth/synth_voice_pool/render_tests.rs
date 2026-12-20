use super::*;

fn owned_lanes(pool: &mut SynthVoicePool) -> Vec<usize> {
    let mut lanes = Vec::new();
    pool.for_each_owned_lane(|lane, _| lanes.push(lane));
    lanes
}

#[test]
fn owned_lanes_render_even_lanes_then_odd_lanes() {
    let mut pool = SynthVoicePool::new(SYNTH_VOICE_LANE_CAPACITY);
    let capacity = SYNTH_VOICE_LANE_CAPACITY;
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
}

#[test]
fn owned_lanes_follow_ownership_changes() {
    let mut pool = SynthVoicePool::new(SYNTH_VOICE_LANE_CAPACITY);
    for lane in [0, 4] {
        assert!(pool.assign_lane(lane, 0));
        pool.lane_mut(lane).expect("home lane").active = true;
    }
    assert_eq!(owned_lanes(&mut pool), [0, 4]);

    pool.lane_mut(4).expect("home lane").active = false;
    assert!(pool.compact_slot_lanes(0));
    assert!(pool.assign_lane(6, 1));
    pool.lane_mut(6).expect("home lane").active = true;

    assert_eq!(owned_lanes(&mut pool), [0, 6]);
}

#[test]
fn active_total_tracks_compaction_removal_and_routing_bank_ownership() {
    let mut pool = SynthVoicePool::new(SYNTH_VOICE_LANE_CAPACITY);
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
    pool.assert_invariants();

    #[cfg(feature = "routing-tree-executor")]
    {
        let mut bank = Box::new([Voice::off(); SYNTH_VOICE_LANE_CAPACITY]);
        assert!(pool.take_lanes_into(&mut bank));
        assert_eq!(pool.active_total(), None);
        assert!(pool.install_lanes_from(&mut bank));
        assert_eq!(pool.active_total(), Some(1));
    }
    pool.assert_invariants();
}
