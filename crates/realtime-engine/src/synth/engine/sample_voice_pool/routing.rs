use super::super::super::types::SAMPLE_VOICE_LANE_CAPACITY;
use super::super::super::voice_pool::routing_bank_is_valid;
use super::super::sample_voice::SampleVoice;
use super::SampleVoicePool;

impl SampleVoicePool {
    pub(in crate::synth::engine) fn take_routing_bank_into(
        &mut self,
        bank: &mut Box<[SampleVoice; SAMPLE_VOICE_LANE_CAPACITY]>,
    ) -> bool {
        if bank.iter().any(|voice| voice.active) {
            return false;
        }
        self.drain_home_lanes(|lane, partition, local| {
            let source = std::mem::replace(&mut partition.lanes[local], SampleVoice::off());
            bank[lane] = if source.active {
                source
            } else {
                SampleVoice::off()
            };
        })
    }

    pub(in crate::synth::engine) fn install_routing_bank(
        &mut self,
        bank: &mut Box<[SampleVoice; SAMPLE_VOICE_LANE_CAPACITY]>,
    ) -> bool {
        if !routing_bank_is_valid(bank.as_slice()) {
            return false;
        }
        self.fill_home_lanes(|lane, partition, local| {
            partition.lanes[local] = std::mem::replace(&mut bank[lane], SampleVoice::off());
        })
    }
}
