#[cfg(test)]
use super::super::types::SampleBuffer;
use super::super::types::{
    INSTRUMENT_SLOT_COUNT, SAMPLE_VOICE_LANE_CAPACITY, SAMPLE_VOICE_RETIREMENT_CAPACITY,
};
use super::super::voice_pool::VoicePool;
use super::retired_state::RetiredSampleVoices;
use super::sample_voice::SampleVoice;

mod filter;

pub(super) type SampleVoicePool = VoicePool<SampleVoice, SAMPLE_VOICE_LANE_CAPACITY>;

/// Sample-only pool work: clearing or replacing voices that hold a sample buffer, whose handles
/// go to the retirement queue instead of being dropped here.
impl SampleVoicePool {
    pub(super) fn clear_all(&mut self) -> Option<RetiredSampleVoices> {
        if !self.has_home() {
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
        if !self.has_home() || slot >= INSTRUMENT_SLOT_COUNT {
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
