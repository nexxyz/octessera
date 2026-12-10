use super::super::steal_declick::StealDeclick;
use super::{PooledVoice, VoicePool};

impl<V: PooledVoice, const LANES: usize> VoicePool<V, LANES> {
    pub(in crate::synth) fn deactivate_lane(&mut self, lane: usize) -> bool {
        let slot = self.lane_slots.get(lane).copied().flatten();
        if let Some(slot) = slot {
            self.remove_lane(slot, lane);
            self.lane_slots[lane] = None;
        }
        let Some(voice) = self.lane_mut(lane) else {
            return false;
        };
        voice.deactivate();
        true
    }

    /// Starts a steal fade: the voice keeps its lane until it is silent, then frees it.
    pub(in crate::synth) fn fade_out_lane(&mut self, lane: usize) -> bool {
        let Some(voice) = self.lane_mut(lane).filter(|voice| voice.is_active()) else {
            return false;
        };
        voice.declick_mut().begin_fade();
        true
    }

    /// The declick for a new `slot` voice taking over the busy `victim` lane. The victim's last
    /// output decays where it was heard: in the new voice for the same slot, otherwise in another
    /// sounding voice of the victim's slot, which `hand_off_steal_output` gives it once the new
    /// voice is admitted.
    pub(in crate::synth) fn steal_declick(
        &self,
        victim: usize,
        slot: usize,
    ) -> (StealDeclick, Option<(usize, f32)>) {
        let Some((victim_slot, output)) = self
            .lane(victim)
            .map(|voice| (voice.instrument_slot(), voice.last_output()))
        else {
            return (StealDeclick::default(), None);
        };
        if victim_slot == slot {
            return (StealDeclick::from_output(output), None);
        }
        let carrier = self.slot_lanes(victim_slot).and_then(|lanes| {
            lanes
                .iter()
                .copied()
                .find(|lane| *lane != victim && self.lane(*lane).is_some_and(is_sounding))
        });
        (StealDeclick::default(), carrier.map(|lane| (lane, output)))
    }

    pub(in crate::synth) fn hand_off_steal_output(&mut self, hand_off: Option<(usize, f32)>) {
        if let Some((lane, output)) = hand_off {
            if let Some(voice) = self.lane_mut(lane) {
                voice.declick_mut().absorb_output(output);
            }
        }
    }

    /// Active voices a steal has not started fading out.
    pub(in crate::synth) fn sounding_count_for_slot(&self, slot: usize) -> usize {
        self.slot_lanes(slot).map_or(0, |lanes| {
            lanes
                .iter()
                .filter(|lane| self.lane(**lane).is_some_and(is_sounding))
                .count()
        })
    }
}

fn is_sounding<V: PooledVoice>(voice: &V) -> bool {
    voice.is_active() && !voice.declick().is_fading()
}
