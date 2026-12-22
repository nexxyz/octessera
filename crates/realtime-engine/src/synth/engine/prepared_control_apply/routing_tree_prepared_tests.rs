use super::prepared_control_tests::{install_prepared_config, prepared_engine};
use super::*;
use crate::synth::{FxBusConfig, SampleBankConfig, BUS_COUNT};
use std::collections::BTreeMap;

#[test]
fn rejected_routing_tree_bus_fx_retires_incoming_state() {
    let mut engine = prepared_engine(super::prepared_control_tests::test_config());
    assert!(engine.enable_routing_tree());
    engine.note_on(0, 60, 100, 1_000);

    let retired = engine.apply_prepared_fx_bus_slot(
        0,
        0,
        prepare_fx_bus_slot("reverb".into(), BTreeMap::new(), 44_100),
    );

    assert!(engine.take_routing_tree_rejection());
    assert_eq!(retired.bus_mix.chains.len(), 1);
    assert!(matches!(
        &retired.bus_mix.chains[0].slot_state[0],
        FxBusState::Reverb { .. }
    ));
    assert!(matches!(
        &engine.bus_mix.chains[0].slot_state[0],
        FxBusState::Delay { .. }
    ));
}

#[test]
fn oversized_routing_tree_prepared_bus_config_is_rejected_before_mutation() {
    let mut engine = prepared_engine(super::prepared_control_tests::test_config());
    assert!(engine.enable_routing_tree());
    engine.note_on(0, 60, 100, 1_000);
    let mut oversized = super::prepared_control_tests::test_config();
    oversized.mixer.as_mut().unwrap().buses =
        (0..=BUS_COUNT).map(|_| FxBusConfig::default()).collect();

    let retired = install_prepared_config(&mut engine, oversized);

    assert!(engine.take_routing_tree_rejection());
    assert_eq!(engine.bus_mix.chains.len(), 1);
    assert_eq!(retired.bus_mix.chains.len(), BUS_COUNT + 1);
}

#[test]
fn a_rejected_routing_tree_config_still_brings_its_miss_epoch() {
    let mut engine = prepared_engine(super::prepared_control_tests::test_config());
    assert!(engine.enable_routing_tree());
    engine.note_audio_miss();
    let mut oversized = super::prepared_control_tests::test_config();
    oversized.mixer.as_mut().unwrap().buses =
        (0..=BUS_COUNT).map(|_| FxBusConfig::default()).collect();

    engine.apply_prepared_audio_config(
        prepare_audio_config(oversized, None, None, 44_100).for_miss_epoch(4),
    );

    assert!(engine.take_routing_tree_rejection());
    let status = engine.audio_load_status();
    assert_eq!((status.audio_misses, status.audio_miss_epoch), (0, 4));
}

#[test]
fn instrument_owner_requires_source_clock_and_retires_both_on_rejection() {
    let mut engine = prepared_engine(super::prepared_control_tests::test_config());
    assert!(engine.enable_routing_tree());
    let rejected = engine.apply_prepared_instrument_owner(
        0,
        prepare_instrument_slot_config(super::prepared_control_tests::test_slot("sampler", false)),
        Some(SampleBankConfig::default()),
    );
    assert!(engine.take_routing_tree_rejection());
    assert!(rejected.prepared_instrument_slot.is_some());
    assert!(rejected.sample_bank.is_some());

    let accepted = engine.with_routing_tree_source_event_sample_clock(42, |engine| {
        engine.apply_prepared_instrument_owner(
            0,
            prepare_instrument_slot_config(super::prepared_control_tests::test_slot(
                "sampler", false,
            )),
            Some(SampleBankConfig::default()),
        )
    });
    assert!(!engine.take_routing_tree_rejection());
    assert!(accepted.prepared_instrument_slot.is_none());
    assert!(accepted.sample_bank.is_some());
    assert_eq!(engine.slot_kind[0], InstrumentKind::Sample);
}

#[test]
fn routing_tree_press_past_a_ringing_tail_is_admitted_and_the_tail_fades() {
    let mut engine = prepared_engine(super::prepared_control_tests::test_config());
    assert!(engine.enable_routing_tree());
    let press = |engine: &mut SynthEngine, epoch: u64, target: MomentaryFxTarget| {
        let start = prepare_momentary_fx_start_with_epoch(
            format!("fx-{epoch}"),
            epoch,
            "dub_throw".into(),
            BTreeMap::new(),
            target,
            44_100,
        )
        .unwrap();
        drop(
            engine.with_routing_tree_source_event_sample_clock(0, |engine| {
                engine.apply_prepared_momentary_fx_start(start)
            }),
        );
    };
    let ring = |engine: &mut SynthEngine, frames: usize| {
        for _ in 0..frames {
            engine.process_momentary_frame_for_test(MomentaryFxTarget::Global, 0.4, 0.4);
        }
    };
    press(&mut engine, 1, MomentaryFxTarget::Global);
    ring(&mut engine, 2_000);
    drop(
        engine.with_routing_tree_source_event_sample_clock(0, |engine| {
            engine.momentary_fx_stop_by_epoch(1)
        }),
    );
    ring(&mut engine, 64);

    press(&mut engine, 2, MomentaryFxTarget::Instrument { index: 0 });
    assert!(!engine.take_routing_tree_rejection());
    let epochs: Vec<u64> = engine.momentary_fx.iter().map(|fx| fx.epoch).collect();
    assert_eq!(epochs, vec![1, 2]);
    ring(&mut engine, 441);
    let epochs: Vec<u64> = engine.momentary_fx.iter().map(|fx| fx.epoch).collect();
    assert_eq!(epochs, vec![2]);
}

#[test]
fn routing_tree_global_fx_type_change_keeps_the_assignment_valid() {
    let mut config = super::prepared_control_tests::test_config();
    config.mixer.as_mut().unwrap().master = Some(crate::synth::MasterFxConfig {
        slots: vec![crate::synth::FxBusSlotConfig::Kind("none".into())],
    });
    let mut engine = prepared_engine(config);
    assert!(engine.enable_routing_tree());
    engine.note_on(0, 60, 100, 1_000);

    for kind in ["compressor", "eq"] {
        drop(engine.apply_prepared_global_fx_slot(
            0,
            prepare_global_fx_slot(kind.into(), BTreeMap::new()),
        ));
        assert!(!engine.take_routing_tree_rejection(), "{kind}");
        assert!(engine.routing_tree_assignment_is_valid(), "{kind}");
        let assignment = engine.routing_tree_assignment().unwrap();
        assert!(
            super::super::routing_tree::worker::RoutingTreeWorkerContext::from_engine(
                &engine,
                &assignment,
                0
            )
            .is_some(),
            "{kind}"
        );
    }
}
