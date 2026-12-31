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
        self.reset_lane_ownership();
        Some(self.retire_voices(|_| true))
    }

    pub(super) fn clear_slot(&mut self, slot: usize) -> Option<RetiredSampleVoices> {
        if !self.has_home() || slot >= INSTRUMENT_SLOT_COUNT {
            return None;
        }
        self.release_slot_lanes(slot);
        Some(self.retire_voices(|voice| voice.instrument_slot as usize == slot))
    }

    fn retire_voices(&mut self, ends: impl Fn(&SampleVoice) -> bool) -> RetiredSampleVoices {
        const { assert!(SAMPLE_VOICE_RETIREMENT_CAPACITY >= SAMPLE_VOICE_LANE_CAPACITY) };
        let mut retired = RetiredSampleVoices::default();
        for lane in 0..SAMPLE_VOICE_LANE_CAPACITY {
            if let Some(voice) = self.lane_mut(lane).filter(|voice| ends(voice)) {
                retired.push(voice);
                *voice = SampleVoice::off();
            }
        }
        retired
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
