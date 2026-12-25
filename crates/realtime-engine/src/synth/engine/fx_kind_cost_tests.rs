//! What a bus slot of each FX type costs, the measurement `fx_kind_cost` stands on.
use super::super::dsp_config::BusIdleThreshold;
use super::super::fx::fx_bus_state_from_params;
use super::super::fx_params::compile_fx_bus_params;
use super::super::tests::FX_KIND_NAMES;
use super::bus_chain_owner::{BusChainBlockScratch, BusChainOwner, BusChainSlot};
use super::*;
use crate::synth::tempo_clock::Beat;
use std::hint::black_box;

const RATE: u32 = 48_000;
const BLOCK: usize = 128;
const BLOCKS: usize = 6_000;

/// The microseconds one 128-frame block of a bus with only `kind` takes, its input and its
/// source each sounding or silent; the best of five runs. The hold is endless, so a silent bus
/// still runs its chain.
fn block_us(kind: &str, input_level: f32, source_level: f32) -> f64 {
    let params = compile_fx_bus_params(&FxBusSlotConfig::Kind(kind.into()));
    let mut chain = BusChainOwner::from_slot(
        0,
        0,
        BusChainSlot {
            params,
            state: fx_bus_state_from_params(&params, RATE),
            cost: 1,
        },
    );
    let mut scratch = BusChainBlockScratch::new();
    let noise = |frame: usize| ((frame * 7_919 % 1_013) as f32 / 1_013.0 - 0.5) * 2.0;
    let sound: Vec<f32> = (0..BLOCK).map(noise).collect();
    let mut run = |blocks: usize, input_level: f32, source_level: f32| {
        let input: Vec<f32> = sound.iter().map(|x| x * input_level).collect();
        for (source, x) in scratch.source_signal[0].iter_mut().zip(&sound) {
            *source = x * source_level;
        }
        let started = std::time::Instant::now();
        for _ in 0..blocks {
            chain.follow_tempo(&Beat::DEFAULT, RATE);
            chain
                .process_block(
                    &mut scratch,
                    black_box(&input),
                    BLOCK,
                    RATE,
                    BusIdleThreshold::Db120,
                    u32::MAX,
                )
                .unwrap();
            black_box(&scratch.mono_output);
        }
        started.elapsed().as_secs_f64() * 1.0e6 / blocks as f64
    };
    run(BLOCKS, 0.5, 0.5);
    (0..5)
        .map(|_| run(BLOCKS, input_level, source_level))
        .fold(f64::MAX, f64::min)
}

/// Prints the cost of every FX type on sound and on the silence after it; run with
/// `cargo test --release -p realtime-engine --lib fx_kind_block_costs -- --ignored --nocapture`.
#[test]
#[ignore = "release-mode micro-benchmark"]
fn fx_kind_block_costs() {
    for kind in FX_KIND_NAMES {
        println!(
            "{kind:>14}: sound {:.3}, source silent {:.3}, all silent {:.3} us per block",
            block_us(kind, 0.5, 0.5),
            block_us(kind, 0.5, 0.0),
            block_us(kind, 0.0, 0.0),
        );
    }
}
