use super::super::retired_state::RetiredSampleVoices;
use super::super::sample_voice::SampleVoice;
use super::executor::RoutingTreeAssignment;
use crate::synth::pluck_string::PluckRings;
use crate::synth::runtime_state::Voice;
use crate::synth::types::{SAMPLE_VOICE_LANE_CAPACITY, SYNTH_VOICE_LANE_CAPACITY};
use crate::synth::voice_pool::PooledVoice;

pub(in crate::synth::engine) struct RoutingTreeSourceBank {
    pub(in crate::synth::engine) synth: Box<[Voice; SYNTH_VOICE_LANE_CAPACITY]>,
    pub(super) rings: PluckRings,
    pub(in crate::synth::engine) sample: Box<[SampleVoice; SAMPLE_VOICE_LANE_CAPACITY]>,
    /// The lanes the engine's voice cap lets voices take; the render looks no further.
    pub(super) lanes: usize,
}

impl RoutingTreeSourceBank {
    /// Ends every synth voice whose output or filter history went non-finite and every sample
    /// voice whose filter history did.
    pub(super) fn end_poisoned_voices(&mut self) {
        for voice in self.synth.iter_mut().filter(|voice| voice.is_poisoned()) {
            voice.active = false;
        }
        for voice in self.sample.iter_mut().filter(|voice| voice.is_poisoned()) {
            voice.active = false;
        }
    }

    pub(super) fn empty(lanes: usize) -> Box<Self> {
        Box::new(Self {
            synth: Box::new([Voice::off(); SYNTH_VOICE_LANE_CAPACITY]),
            rings: std::array::from_fn(|_| None),
            sample: Box::new(std::array::from_fn(|_| SampleVoice::off())),
            lanes,
        })
    }

    pub(super) fn split_for_assignment(
        &mut self,
        assignment: &RoutingTreeAssignment,
    ) -> Option<[Box<Self>; 2]> {
        for voice in self.synth.iter().filter(|voice| voice.active) {
            assignment.worker_for_slot(voice.instrument_slot as usize)?;
        }
        for voice in self.sample.iter().filter(|voice| voice.active) {
            assignment.worker_for_slot(voice.instrument_slot as usize)?;
        }
        let mut banks = [Self::empty(self.lanes), Self::empty(self.lanes)];
        for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
            if !self.synth[lane].active {
                continue;
            }
            let slot = self.synth[lane].instrument_slot as usize;
            let worker = assignment
                .worker_for_slot(slot)
                .expect("validated instrument worker");
            let voice = std::mem::replace(&mut self.synth[lane], Voice::off());
            if banks[worker].synth[lane].active {
                return None;
            }
            banks[worker].synth[lane] = voice;
            banks[worker].rings[lane] = self.rings[lane].take();
        }
        for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
            if let Some(ring) = self.rings[lane].take() {
                banks[0].rings[lane] = Some(ring);
            }
        }
        for lane in 0..SAMPLE_VOICE_LANE_CAPACITY {
            if !self.sample[lane].active {
                continue;
            }
            let slot = self.sample[lane].instrument_slot as usize;
            let worker = assignment
                .worker_for_slot(slot)
                .expect("validated instrument worker");
            let voice = std::mem::replace(&mut self.sample[lane], SampleVoice::off());
            if banks[worker].sample[lane].active {
                return None;
            }
            banks[worker].sample[lane] = voice;
        }
        Some(banks)
    }

    /// Moves `other`'s voices and rings here. A finished sample voice left in `other` hands its
    /// buffer to `retired`, so the audio thread never drops it and it does not stay pinned there.
    pub(super) fn merge_from(
        &mut self,
        other: &mut Self,
        retired: &mut RetiredSampleVoices,
    ) -> bool {
        for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
            if !other.synth[lane].active {
                continue;
            }
            if self.synth[lane].active {
                return false;
            }
            self.synth[lane] = std::mem::replace(&mut other.synth[lane], Voice::off());
        }
        for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
            if let Some(ring) = other.rings[lane].take() {
                if self.rings[lane].is_some() {
                    return false;
                }
                self.rings[lane] = Some(ring);
            }
        }
        for (own, moved) in self.sample.iter_mut().zip(other.sample.iter_mut()) {
            if moved.active {
                if own.active {
                    return false;
                }
                std::mem::swap(own, moved);
            }
            if moved.buffer.is_some() && retired.can_push_count(1) {
                let pushed = retired.push(moved);
                debug_assert!(pushed);
            }
        }
        true
    }

    pub(super) fn reassign_to(
        &mut self,
        other: &mut Self,
        assignment: &RoutingTreeAssignment,
    ) -> bool {
        for lane in 0..self.synth.len() {
            if !self.synth[lane].active {
                continue;
            }
            let worker = assignment.worker_for_slot(self.synth[lane].instrument_slot as usize);
            let Some(worker) = worker else {
                return false;
            };
            if worker == 1 {
                if other.synth[lane].active {
                    return false;
                }
                other.synth[lane] = std::mem::replace(&mut self.synth[lane], Voice::off());
                other.rings[lane] = self.rings[lane].take();
            }
        }
        for lane in 0..self.sample.len() {
            if !self.sample[lane].active {
                continue;
            }
            let worker = assignment.worker_for_slot(self.sample[lane].instrument_slot as usize);
            let Some(worker) = worker else {
                return false;
            };
            if worker == 1 {
                if other.sample[lane].active {
                    return false;
                }
                std::mem::swap(&mut other.sample[lane], &mut self.sample[lane]);
            }
        }
        true
    }
}
