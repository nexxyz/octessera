//! A note-off after the slot changed instrument type twice still ends the first type's voice.
use super::*;

#[test]
fn ordered_note_off_after_synth_to_sample_to_none_has_no_old_voice() {
    let (tx, mut source) = source();
    let sample = sample_config().instruments[0].clone();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: prepared_with_bank(synth_config(), long_sample_bank()),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 50_000,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);

    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 0,
        config: prepare_instrument_slot_config(sample),
        sample_bank: None,
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 50_000,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);
    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 0,
        config: prepare_instrument_slot_config(none_slot()),
        sample_bank: None,
    })
    .unwrap();
    tx.send(EngineEvent::NoteOff {
        instrument_slot: 0,
        note: 36,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);

    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
    assert_eq!(source.engine.profile_snapshot().active_synth_voices, 0);
}

#[test]
fn ordered_note_off_after_sample_to_synth_to_none_has_no_old_voice() {
    let (tx, mut source) = source();
    let synth = synth_config().instruments[0].clone();
    tx.send(EngineEvent::SetPreparedAudioConfig {
        generation: 0,
        config: prepared_with_bank(sample_config(), long_sample_bank()),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 50_000,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);

    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 0,
        config: prepare_instrument_slot_config(synth),
        sample_bank: None,
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 36,
        velocity: 100,
        duration_ms: 50_000,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);
    tx.send(EngineEvent::SetPreparedInstrumentOwner {
        instrument_slot: 0,
        generation: 0,
        config: prepare_instrument_slot_config(none_slot()),
        sample_bank: None,
    })
    .unwrap();
    tx.send(EngineEvent::NoteOff {
        instrument_slot: 0,
        note: 36,
        at: None,
    })
    .unwrap();
    let _ = block(&mut source);

    assert_eq!(source.engine.profile_snapshot().active_sample_voices, 0);
    assert_eq!(source.engine.profile_snapshot().active_synth_voices, 0);
}

fn none_slot() -> InstrumentSlotConfig {
    InstrumentSlotConfig {
        fm: None,
        pluck: None,
        drum: None,
        kind: "none".into(),
        synth: default_synth_config(),
        mixer: None,
        vibrato: Default::default(),
        voicing: Default::default(),
    }
}

fn long_sample_bank() -> SampleBankConfig {
    let mut bank = sample_bank();
    bank.slots[0].buffer = Some(SampleBuffer {
        samples: vec![0.8; 16_384].into(),
        channels: 1,
        sample_rate: RATE,
    });
    bank
}
