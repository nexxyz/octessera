use super::super::instrument_payload_owns_sample_bank;
use crate::protocol::RuntimeAudioCommand;
use realtime_engine::synth::VoiceParam;

/// A part of the sound that a structural command replaces whole. Each has its own generations,
/// which tell the engine which queued command for it is the latest.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum SoundOwner {
    Instrument(usize),
    /// A Sampler's bank, which stays when its slot becomes another type.
    SampleBank(usize),
    FxBusMixer(usize),
    FxBusSlot(usize, usize),
    GlobalFxSlot(usize),
}

impl SoundOwner {
    /// The owner `command` replaces or sets a value of.
    pub(super) fn of(command: &RuntimeAudioCommand) -> Option<Self> {
        Some(match command {
            RuntimeAudioCommand::SetVoiceParam {
                instrument_slot,
                param: VoiceParam::SampleBank(_),
                ..
            } => Self::SampleBank(*instrument_slot),
            RuntimeAudioCommand::SetInstrumentSlot {
                instrument_slot, ..
            }
            | RuntimeAudioCommand::SetInstrumentMixer {
                instrument_slot, ..
            }
            | RuntimeAudioCommand::SetVoiceParam {
                instrument_slot, ..
            } => Self::Instrument(*instrument_slot),
            RuntimeAudioCommand::SetFxBusMixer { bus_index, .. } => Self::FxBusMixer(*bus_index),
            RuntimeAudioCommand::SetFxBusSlot {
                bus_index,
                slot_index,
                ..
            }
            | RuntimeAudioCommand::SetFxBusParam {
                bus_index,
                slot_index,
                ..
            } => Self::FxBusSlot(*bus_index, *slot_index),
            RuntimeAudioCommand::SetGlobalFxSlot { slot_index, .. }
            | RuntimeAudioCommand::SetGlobalFxParam { slot_index, .. } => {
                Self::GlobalFxSlot(*slot_index)
            }
            _ => return None,
        })
    }

    /// The owners a structural `command` replaces: a Sampler slot brings its bank along.
    pub(super) fn replaced_by(command: &RuntimeAudioCommand) -> [Option<Self>; 2] {
        match command {
            RuntimeAudioCommand::SetInstrumentSlot {
                instrument_slot,
                config,
                ..
            } => [
                Self::of(command),
                instrument_payload_owns_sample_bank(config)
                    .then_some(Self::SampleBank(*instrument_slot)),
            ],
            RuntimeAudioCommand::SetFxBusSlot { .. }
            | RuntimeAudioCommand::SetGlobalFxSlot { .. } => [Self::of(command), None],
            _ => [None, None],
        }
    }
}
