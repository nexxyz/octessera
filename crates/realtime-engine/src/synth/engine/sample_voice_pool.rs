#[cfg(test)]
use super::super::types::SampleBuffer;
use super::super::types::{
    INSTRUMENT_SLOT_COUNT, SAMPLE_VOICE_LANE_CAPACITY, SAMPLE_VOICE_PARTITION_LANE_CAPACITY,
    SAMPLE_VOICE_RETIREMENT_CAPACITY,
};
use super::super::voice_pool::{collect_render_lanes, VoicePartition, VoicePool};
use super::retired_state::RetiredSampleVoices;
use super::sample_voice::SampleVoice;

mod filter;
#[cfg(feature = "routing-tree-executor")]
mod routing;

pub(super) struct SampleVoicePartition {
    parity: usize,
    lanes: [SampleVoice; SAMPLE_VOICE_PARTITION_LANE_CAPACITY],
    pub(super) render_lanes: [usize; SAMPLE_VOICE_PARTITION_LANE_CAPACITY],
    pub(super) render_lane_count: usize,
}

impl SampleVoicePartition {
    #[cfg(all(any(test, feature = "test-support"), feature = "routing-tree-executor"))]
    pub(super) fn active_sample_buffer_address_for_test(&self) -> Option<usize> {
        self.lanes.iter().find_map(|voice| {
            voice
                .buffer
                .as_ref()
                .map(|buffer| std::sync::Arc::as_ptr(&buffer.samples) as *const f32 as usize)
        })
    }
}

impl VoicePartition for SampleVoicePartition {
    type Voice = SampleVoice;

    fn new(parity: usize) -> Self {
        Self {
            parity,
            lanes: std::array::from_fn(|_| SampleVoice::off()),
            render_lanes: [0; SAMPLE_VOICE_PARTITION_LANE_CAPACITY],
            render_lane_count: 0,
        }
    }

    fn parity(&self) -> usize {
        self.parity
    }

    fn lanes(&self) -> &[SampleVoice] {
        &self.lanes
    }

    fn lanes_mut(&mut self) -> &mut [SampleVoice] {
        &mut self.lanes
    }

    fn rebuild_render_lanes(&mut self, lane_slots: &[Option<usize>]) {
        self.render_lane_count =
            collect_render_lanes(self.parity, lane_slots, &mut self.render_lanes);
    }

    #[cfg(feature = "routing-tree-executor")]
    fn routing_home(parity: usize) -> Self {
        Self::new(parity)
    }

    #[cfg(feature = "routing-tree-executor")]
    fn clear_lanes(&mut self) {
        self.lanes.fill(SampleVoice::off());
        self.render_lanes.fill(0);
        self.render_lane_count = 0;
    }
}

pub(super) type SampleVoicePool = VoicePool<SampleVoicePartition, SAMPLE_VOICE_LANE_CAPACITY>;

/// Sample-only pool work: oldest-first stealing, and clearing or replacing voices that hold a
/// sample buffer, whose handles go to the retirement queue instead of being dropped here.
impl SampleVoicePool {
    /// The slot's oldest sounding voice that is not already fading out.
    pub(super) fn oldest_stealable_lane_for_slot(&self, slot: usize) -> Option<usize> {
        self.slot_lanes(slot)?
            .iter()
            .copied()
            .filter_map(|lane| self.stealable_start(lane).map(|started| (started, lane)))
            .min()
            .map(|(_, lane)| lane)
    }

    /// The oldest sounding voice of any slot that is not already fading out.
    pub(super) fn oldest_stealable_lane_global(&self) -> Option<(usize, usize)> {
        if !self.partitions_home() {
            return None;
        }
        (0..INSTRUMENT_SLOT_COUNT)
            .filter_map(|slot| {
                let lane = self.oldest_stealable_lane_for_slot(slot)?;
                Some((self.stealable_start(lane)?, lane, slot))
            })
            .min()
            .map(|(_, lane, slot)| (slot, lane))
    }

    fn stealable_start(&self, lane: usize) -> Option<u64> {
        self.lane(lane)
            .filter(|voice| voice.active && !voice.declick.is_fading())
            .map(|voice| voice.started_sample)
    }

    pub(super) fn clear_all(&mut self) -> Option<RetiredSampleVoices> {
        if !self.partitions_home() {
            return None;
        }
        let held_count = (0..SAMPLE_VOICE_LANE_CAPACITY)
            .filter(|lane| self.lane(*lane).is_some_and(|voice| voice.buffer.is_some()))
            .count();
        if held_count > SAMPLE_VOICE_RETIREMENT_CAPACITY {
            debug_assert!(false, "sample voice retirement capacity exceeded");
            return None;
        }
        self.reset_lane_ownership();
        let mut retired = RetiredSampleVoices::default();
        for lane in 0..SAMPLE_VOICE_LANE_CAPACITY {
            let has_buffer = self.lane(lane).is_some_and(|voice| voice.buffer.is_some());
            if has_buffer && retired.is_full() {
                return None;
            }
            let voice = self.lane_mut(lane)?;
            let mut previous = std::mem::replace(voice, SampleVoice::off());
            if has_buffer && !retired.push(&mut previous) {
                *voice = previous;
                return Some(retired);
            }
        }
        Some(retired)
    }

    pub(super) fn clear_slot(&mut self, slot: usize) -> Option<RetiredSampleVoices> {
        if !self.partitions_home() || slot >= INSTRUMENT_SLOT_COUNT {
            return None;
        }
        let held_count = (0..SAMPLE_VOICE_LANE_CAPACITY)
            .filter(|lane| {
                self.lane(*lane).is_some_and(|voice| {
                    voice.instrument_slot as usize == slot && voice.buffer.is_some()
                })
            })
            .count();
        if held_count > SAMPLE_VOICE_RETIREMENT_CAPACITY {
            debug_assert!(false, "sample voice retirement capacity exceeded");
            return None;
        }
        self.release_slot_lanes(slot);
        let mut retired = RetiredSampleVoices::default();
        for lane in 0..SAMPLE_VOICE_LANE_CAPACITY {
            let belongs_to_slot = self
                .lane(lane)
                .is_some_and(|voice| voice.instrument_slot as usize == slot);
            if !belongs_to_slot {
                continue;
            }
            if retired.is_full() {
                return None;
            }
            let voice = self.lane_mut(lane)?;
            let mut previous = std::mem::replace(voice, SampleVoice::off());
            if previous.buffer.is_some() && !retired.push(&mut previous) {
                *voice = previous;
                return Some(retired);
            }
        }
        Some(retired)
    }

    pub(super) fn replace_lane_for_admission(
        &mut self,
        lane: usize,
        slot: usize,
        victim_lane: Option<usize>,
        voice: SampleVoice,
        retired: &mut RetiredSampleVoices,
    ) -> bool {
        if !self.admission_target_is_valid(lane, slot, victim_lane) {
            return false;
        }
        let target_has_buffer = self
            .lane(lane)
            .is_some_and(|current| current.buffer.is_some());
        if !retired.can_push_count(usize::from(target_has_buffer)) {
            return false;
        }
        let assigned = self.assign_lane(lane, slot);
        debug_assert!(assigned);
        if !assigned {
            return false;
        }
        let target = self.lane_mut(lane).expect("validated target lane");
        let mut previous = std::mem::replace(target, voice);
        let retired_target = retired.push(&mut previous);
        debug_assert!(retired_target || previous.buffer.is_none());
        if !retired_target && previous.buffer.is_some() {
            *target = previous;
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests;
