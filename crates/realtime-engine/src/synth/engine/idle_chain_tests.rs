use super::super::dsp_config::BusIdleThreshold;
use super::super::fx::{fx_bus_state_from_params, FxBusState, MasterFxState};
use super::super::fx_param::FxParamId;
use super::super::fx_params::{compile_fx_bus_params, FxBusParams, FxSource, FxSourceTap};
use super::bus_chain_owner::{BusChainBlockScratch, BusChainSlot};
use super::*;
use crate::synth::fx_params::ClockSync;
use serde_json::json;

const RATE: u32 = 48_000;
const BLOCK: usize = 128;
const HOLD_FRAMES: u32 = 1_024;

fn one_slot_chain(params: FxBusParams) -> (BusChainOwner, BusChainBlockScratch) {
    let slot = BusChainSlot {
        params,
        state: fx_bus_state_from_params(&params, RATE),
        cost: 1,
    };
    (
        BusChainOwner::from_slot(0, 0, slot),
        BusChainBlockScratch::new(),
    )
}

fn run_block(
    chain: &mut BusChainOwner,
    scratch: &mut BusChainBlockScratch,
    input: f32,
    duck: f32,
) -> f32 {
    scratch.source_signal[0][..BLOCK].fill(duck);
    chain.follow_tempo(&crate::synth::tempo_clock::Beat::DEFAULT, RATE);
    chain
        .process_block(
            scratch,
            &[input; BLOCK],
            BLOCK,
            RATE,
            BusIdleThreshold::Db120,
            HOLD_FRAMES,
        )
        .unwrap();
    scratch.mono_output[0]
}

fn slot_env(chain: &BusChainOwner) -> f32 {
    match chain.slot_state[0] {
        FxBusState::Duck { env } | FxBusState::Compressor { env } => env,
        _ => panic!("not a gain envelope"),
    }
}

#[test]
fn a_bus_compressor_lets_go_when_its_bus_goes_idle() {
    let (mut chain, mut scratch) = one_slot_chain(FxBusParams::Compressor {
        threshold_db: -30.0,
        ratio: 8.0,
        attack_ms: 1.0,
        release_ms: 2_000.0,
        makeup_db: 0.0,
        mix: 1.0,
    });
    for _ in 0..20 {
        run_block(&mut chain, &mut scratch, 0.8, 0.0);
    }
    assert!(slot_env(&chain) > 0.5);
    while chain.is_active() {
        run_block(&mut chain, &mut scratch, 0.0, 0.0);
    }

    assert_eq!(slot_env(&chain), 0.0);
    let first = run_block(&mut chain, &mut scratch, 0.05, 0.0);
    assert!((first - 0.05).abs() < 1.0e-3, "{first}");
}

#[test]
fn a_duck_follows_its_sidechain_while_its_own_bus_is_idle() {
    let (mut chain, mut scratch) = one_slot_chain(FxBusParams::Duck {
        source: FxSource::Bus(1),
        source_tap: FxSourceTap::Pre,
        threshold: 0.1,
        amount: 1.0,
        attack_ms: 1.0,
        release_ms: 200.0,
        release_sync: ClockSync::FIXED,
    });
    run_block(&mut chain, &mut scratch, 0.05, 0.0);
    while chain.is_active() {
        run_block(&mut chain, &mut scratch, 0.0, 0.0);
    }

    for _ in 0..4 {
        run_block(&mut chain, &mut scratch, 0.0, 0.8);
    }
    assert!(!chain.is_active());
    assert!(slot_env(&chain) > 0.75, "{}", slot_env(&chain));
    let ducked = run_block(&mut chain, &mut scratch, 0.05, 0.8);
    assert!(ducked.abs() < 1.0e-3, "{ducked}");

    while chain.is_active() {
        run_block(&mut chain, &mut scratch, 0.0, 0.0);
    }
    for _ in 0..(RATE as usize * 2 / BLOCK) {
        run_block(&mut chain, &mut scratch, 0.0, 0.0);
    }
    assert!(slot_env(&chain) < 1.0e-3, "{}", slot_env(&chain));
}

/// An FX that slept through its source's hit and its fade stands exactly where one that ran all
/// along does.
#[test]
fn an_idle_fx_follows_its_source_as_a_running_one_does() {
    for kind in ["duck", "gate", "filter_follow", "vocoder"] {
        let params = compile_fx_bus_params(&FxBusSlotConfig::Kind(kind.into()));
        let (mut idle, mut idle_scratch) = one_slot_chain(params);
        let (mut running, mut running_scratch) = one_slot_chain(params);
        let fresh = heard(&idle);
        for source in [0.8, 0.8, 0.3, 0.04, 0.0, 0.0, 0.0] {
            run_block(&mut idle, &mut idle_scratch, 0.0, source);
            run_block(&mut running, &mut running_scratch, 0.5, source);
            assert!(!idle.is_active() && running.is_active());
            assert_eq!(heard(&idle), heard(&running), "{kind}");
        }
        assert_ne!(heard(&idle), fresh, "{kind}");
    }
}

/// An idle bus reports what its Vocoder's listening costs, and nothing once the source has faded.
#[test]
fn an_idle_vocoder_costs_only_while_there_is_something_to_hear() {
    let params = compile_fx_bus_params(&FxBusSlotConfig::Kind("vocoder".into()));
    let (mut chain, mut scratch) = one_slot_chain(params);
    let mut cost = |source: f32| {
        scratch.source_signal[0][..BLOCK].fill(source);
        chain
            .process_block(
                &mut scratch,
                &[0.0; BLOCK],
                BLOCK,
                RATE,
                BusIdleThreshold::Db120,
                HOLD_FRAMES,
            )
            .unwrap()
    };
    assert_eq!(cost(0.0), 0);
    assert_eq!(cost(0.8), 3);
    assert_eq!(cost(0.0), 3);
    for _ in 0..RATE as usize / BLOCK {
        cost(0.0);
    }
    assert_eq!(cost(0.0), 0);
    assert!(heard(&chain).chars().all(|c| "[0., ]".contains(c)));
}

/// A level that fell into denormals would make every later frame of silence dearer than sound.
#[test]
fn an_envelope_stays_clear_of_denormals_after_the_sound() {
    for kind in ["duck", "compressor"] {
        let params = compile_fx_bus_params(&FxBusSlotConfig::Kind(kind.into()));
        let (mut chain, mut scratch) = one_slot_chain(params);
        run_block(&mut chain, &mut scratch, 0.8, 0.8);
        chain.observe_render_hold(false, true, u32::MAX);
        for _ in 0..RATE as usize * 20 / BLOCK {
            run_block(&mut chain, &mut scratch, 0.0, 0.0);
        }
        let env = slot_env(&chain);
        assert!(env.is_normal() && env < 1.0e-12, "{kind}: {env:e}");
    }
}

/// What a slot's FX has made of its source so far.
fn heard(chain: &BusChainOwner) -> String {
    match &chain.slot_state[0] {
        FxBusState::Duck { env } => format!("{env:?}"),
        FxBusState::Gate(gate) => format!("{gate:?}"),
        FxBusState::FilterFollow(filter) => format!("{:?}", filter.heard()),
        FxBusState::Vocoder(vocoder) => format!("{:?}", vocoder.heard()),
        _ => panic!("not an FX that listens"),
    }
}

#[test]
fn a_longer_delay_time_after_the_bus_went_idle_does_not_replay_old_audio() {
    let (mut chain, mut scratch) = one_slot_chain(FxBusParams::Delay {
        time_ms: 100.0,
        time_sync: ClockSync {
            pulses: 12.0,
            lock: false,
            ..ClockSync::FIXED
        },
        feedback: 0.0,
        mix: 1.0,
        spread: 0.0,
    });
    for _ in 0..RATE as usize / BLOCK {
        run_block(&mut chain, &mut scratch, 0.5, 0.0);
    }
    while chain.is_active() {
        run_block(&mut chain, &mut scratch, 0.0, 0.0);
    }

    chain.set_slot_param(0, FxParamId::TimeMs, 1_000.0, 0);
    run_block(&mut chain, &mut scratch, 0.01, 0.0);
    let peak = (0..RATE as usize * 9 / 10 / BLOCK)
        .map(|_| {
            run_block(&mut chain, &mut scratch, 0.0, 0.0);
            scratch.mono_output[..BLOCK]
                .iter()
                .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
        })
        .fold(0.0_f32, f32::max);
    assert_eq!(peak, 0.0);
}

#[test]
fn the_master_compressor_lets_go_when_the_master_goes_idle() {
    let mut engine = SynthEngine::new(RATE);
    engine.set_instruments(InstrumentsConfig {
        instruments: Vec::new(),
        mixer: Some(MixerConfig {
            buses: Vec::new(),
            master: Some(MasterFxConfig {
                slots: vec![FxBusSlotConfig::Config {
                    kind: "compressor".into(),
                    params: [
                        ("thresholdDb", -30.0),
                        ("attackMs", 1.0),
                        ("releaseMs", 2_000.0),
                        ("makeupDb", 0.0),
                        ("mixPct", 100.0),
                    ]
                    .into_iter()
                    .map(|(key, value)| (key.to_string(), json!(value)))
                    .collect(),
                }],
            }),
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    let block = |engine: &mut SynthEngine, level: f32| {
        let (mut left, mut right) = ([level; BLOCK], [level; BLOCK]);
        engine.finish_master_block(BLOCK, &mut left, &mut right);
        left[0]
    };
    for _ in 0..20 {
        block(&mut engine, 0.8);
    }
    let MasterFxState::Compressor { env } = engine.master_slot_state[0] else {
        panic!("master compressor");
    };
    assert!(env > 0.5);
    while engine.master_activity_frames > 0 {
        block(&mut engine, 0.0);
    }

    let MasterFxState::Compressor { env } = engine.master_slot_state[0] else {
        panic!("master compressor");
    };
    assert_eq!(env, 0.0);
    let first = block(&mut engine, 0.05);
    assert!((first - 0.05).abs() < 1.0e-3, "{first}");
}
