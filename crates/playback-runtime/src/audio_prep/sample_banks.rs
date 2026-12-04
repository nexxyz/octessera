use super::AudioPrepHost;
use realtime_engine::synth::{
    NormalizedAudioConfig, NormalizedInstrumentSlot, SampleBankConfig, SampleSlotConfig,
    INSTRUMENT_SLOT_COUNT, SAMPLE_SLOTS_PER_INSTRUMENT,
};

pub(super) fn sample_banks<H: AudioPrepHost>(
    config: &NormalizedAudioConfig,
    root: &H::SampleRoot,
    host: &H,
    missing: &mut Vec<String>,
) -> Vec<SampleBankConfig> {
    config
        .instruments
        .iter()
        .take(INSTRUMENT_SLOT_COUNT)
        .map(|instrument| {
            sample_bank_for_instrument(instrument, root, host, missing).unwrap_or_default()
        })
        .collect()
}

/// The instrument's sample bank, each path loaded through the host; a path that does not load
/// leaves its slot silent and is reported missing.
pub(super) fn sample_bank_for_instrument<H: AudioPrepHost>(
    instrument: &NormalizedInstrumentSlot,
    root: &H::SampleRoot,
    host: &H,
    missing: &mut Vec<String>,
) -> Option<SampleBankConfig> {
    let sample = instrument.active_sample()?;
    let mut slots = vec![SampleSlotConfig::default(); SAMPLE_SLOTS_PER_INSTRUMENT];
    for (index, path) in sample.slots.iter().enumerate() {
        let Some(path) = path.as_deref() else {
            continue;
        };
        let buffer = host.load_sample(root, path).ok();
        if buffer.is_none() {
            missing.push(path.into());
        }
        slots[index].buffer = buffer;
    }
    Some(sample.bank(slots))
}
