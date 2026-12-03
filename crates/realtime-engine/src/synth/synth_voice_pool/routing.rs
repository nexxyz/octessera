use super::super::pluck_string::PluckRings;
use super::super::runtime_state::Voice;
use super::super::types::SYNTH_VOICE_LANE_CAPACITY;
use super::super::voice_pool::routing_bank_is_valid;
use super::SynthVoicePool;

impl SynthVoicePool {
    pub(in crate::synth) fn take_routing_bank_into(
        &mut self,
        bank: &mut Box<[Voice; SYNTH_VOICE_LANE_CAPACITY]>,
        rings: &mut PluckRings,
    ) -> bool {
        if bank.iter().any(|voice| voice.active)
            || rings.iter().any(Option::is_some)
            || self
                .partitions
                .iter()
                .flatten()
                .any(|partition| partition.rings.iter().any(Option::is_none))
        {
            return false;
        }
        self.drain_home_lanes(|lane, partition, local| {
            let source = std::mem::replace(&mut partition.lanes[local], Voice::off());
            bank[lane] = if source.active { source } else { Voice::off() };
            rings[lane] = partition.rings[local].take();
        })
    }

    pub(in crate::synth) fn install_routing_bank(
        &mut self,
        bank: &mut Box<[Voice; SYNTH_VOICE_LANE_CAPACITY]>,
        rings: &mut PluckRings,
    ) -> bool {
        if !routing_bank_is_valid(bank.as_slice())
            || rings.iter().any(Option::is_none)
            || self
                .partitions
                .iter()
                .flatten()
                .any(|partition| partition.rings.iter().any(Option::is_some))
        {
            return false;
        }
        self.fill_home_lanes(|lane, partition, local| {
            partition.lanes[local] = std::mem::replace(&mut bank[lane], Voice::off());
            partition.rings[local] = rings[lane].take();
        })
    }
}
