use super::*;

/// Inline sums every instrument, the preview and every bus into one stereo pair; the routing
/// tree sums each worker's share in the same order and then adds the two shares. When the
/// instruments land on both workers, only that regrouping differs: at most one rounding per
/// summed term.
const WORKER_REGROUPING_TOLERANCE: f32 =
    (INSTRUMENT_SLOT_COUNT + BUS_COUNT + 1) as f32 * f32::EPSILON;

fn instrument(kind: &str, route: &str, pan_pos: usize) -> InstrumentSlotConfig {
    let mut config = one_instrument_config(kind, route).instruments.remove(0);
    config.mixer.as_mut().unwrap().pan_pos = pan_pos;
    config
}

fn delay_bus(spread_pct: f64) -> FxBusConfig {
    FxBusConfig {
        slots: vec![FxBusSlotConfig::Config {
            kind: "delay".into(),
            params: [
                ("spreadPct".into(), Value::from(spread_pct)),
                ("mixPct".into(), Value::from(50.0)),
            ]
            .into_iter()
            .collect(),
        }],
        ..FxBusConfig::default()
    }
}

fn preview_buffer() -> SampleBuffer {
    SampleBuffer {
        samples: (0..20_000)
            .map(|frame| (frame as f32 * 0.031).sin() * 0.4)
            .collect::<Vec<_>>()
            .into(),
        channels: 1,
        sample_rate: SAMPLE_BUFFER_RATE,
    }
}

fn several_instruments_config() -> InstrumentsConfig {
    let mut config = one_instrument_config("synth", "direct");
    config.instruments = vec![
        instrument("synth", "direct", 3),
        instrument("fm", "fx_bus_1", 9),
        instrument("pluck", "direct", 12),
        instrument("synth", "fx_bus_2", 5),
        instrument("drum", "direct", 7),
    ];
    let mixer = config.mixer.as_mut().unwrap();
    mixer.buses = vec![
        delay_bus(70.0),
        FxBusConfig {
            slots: vec![FxBusSlotConfig::Kind("reverb".into())],
            ..FxBusConfig::default()
        },
    ];
    config
}

fn start_notes(engine: &mut SynthEngine, config: &InstrumentsConfig) {
    for slot in 0..config.instruments.len() as u8 {
        engine.note_on(slot, 55 + slot * 5, 100, 400);
    }
}

#[test]
fn several_instruments_on_two_buses_differ_only_by_the_worker_regrouping() {
    let config = several_instruments_config();
    for rate in RATES {
        let mut routed = SynthEngine::new(rate);
        let mut inline = SynthEngine::new(rate);
        for engine in [&mut routed, &mut inline] {
            engine.set_instruments(config.clone());
            start_notes(engine, &config);
        }
        assert_worker_render_within(
            &mut routed,
            &mut inline,
            &format!("five instruments, two buses at {rate} Hz"),
            WORKER_REGROUPING_TOLERANCE,
            |engine, block, routed| {
                if routed && block == 0 {
                    let assignment = engine.routing_tree_assignment().expect("assignment");
                    let workers: Vec<_> = (0..config.instruments.len())
                        .filter_map(|slot| assignment.worker_for_slot(slot))
                        .collect();
                    assert!(
                        workers.contains(&0) && workers.contains(&1),
                        "the instruments split across both workers: {workers:?}"
                    );
                }
                if block + usize::from(routed) == 30 {
                    start_notes(engine, &config);
                }
            },
        );
    }
}

#[test]
fn delay_spread_with_gliding_mix_and_spread_renders_the_same_on_the_routing_tree_workers() {
    let mut config = one_instrument_config("synth", "fx_bus_1");
    config.mixer.as_mut().unwrap().buses = vec![delay_bus(60.0)];
    for rate in RATES {
        let mut routed = SynthEngine::new(rate);
        let mut inline = SynthEngine::new(rate);
        for engine in [&mut routed, &mut inline] {
            engine.set_instruments(config.clone());
            engine.note_on(0, 60, 100, 600);
        }
        assert_worker_render_matches_inline(
            &mut routed,
            &mut inline,
            &format!("delay spread glide at {rate} Hz"),
            |engine, block, routed| match block + usize::from(routed) {
                20 => {
                    for (id, value) in [(FxParamId::SpreadPct, 15.0), (FxParamId::MixPct, 90.0)] {
                        assert_eq!(
                            engine.set_fx_bus_param(0, 0, id, value),
                            FxParamMutation::Changed
                        );
                    }
                }
                40 => assert_eq!(
                    engine.set_fx_bus_param(0, 0, FxParamId::SpreadPct, 100.0),
                    FxParamMutation::Changed
                ),
                _ => {}
            },
        );
    }
}

#[test]
fn a_sample_preview_beside_a_delay_bus_renders_the_same_on_the_routing_tree_workers() {
    let mut config = one_instrument_config("synth", "fx_bus_1");
    config.instruments.push(instrument("pluck", "direct", 11));
    let mut bus = delay_bus(40.0);
    bus.slots.push(FxBusSlotConfig::Config {
        kind: "duck".into(),
        params: [
            ("source".into(), Value::from("I2")),
            ("amountPct".into(), Value::from(30.0)),
        ]
        .into_iter()
        .collect(),
    });
    config.mixer.as_mut().unwrap().buses = vec![bus];
    for rate in RATES {
        let mut routed = SynthEngine::new(rate);
        let mut inline = SynthEngine::new(rate);
        for engine in [&mut routed, &mut inline] {
            engine.set_instruments(config.clone());
            start_notes(engine, &config);
            drop(engine.preview_sample(preview_buffer()));
        }
        assert_worker_render_matches_inline(
            &mut routed,
            &mut inline,
            &format!("preview beside a bus at {rate} Hz"),
            |_, _, _| {},
        );
    }
}

#[test]
fn a_duck_listening_to_a_missing_bus_or_instrument_hears_silence_on_both_executors() {
    for source in ["B4", "I9"] {
        let mut config = one_instrument_config("synth", "fx_bus_1");
        let mut bus = delay_bus(30.0);
        bus.slots.insert(
            0,
            FxBusSlotConfig::Config {
                kind: "duck".into(),
                params: [
                    ("source".into(), Value::from(source)),
                    ("amountPct".into(), Value::from(90.0)),
                ]
                .into_iter()
                .collect(),
            },
        );
        config.mixer.as_mut().unwrap().buses = vec![bus];
        let mut reference = one_instrument_config("synth", "fx_bus_1");
        reference.mixer.as_mut().unwrap().buses = vec![delay_bus(30.0)];
        for rate in RATES {
            let mut routed = SynthEngine::new(rate);
            let mut inline = SynthEngine::new(rate);
            let mut probe = SynthEngine::new(rate);
            let mut undocked = SynthEngine::new(rate);
            for (engine, config) in [
                (&mut routed, &config),
                (&mut inline, &config),
                (&mut probe, &config),
                (&mut undocked, &reference),
            ] {
                engine.set_instruments(config.clone());
                engine.note_on(0, 60, 100, 400);
            }
            assert!(matches!(
                routed.bus_mix.chains[0].slot_params[0],
                crate::synth::fx_params::FxBusParams::Duck { .. }
            ));
            let (mut left, mut right, mut ducked, mut plain) =
                (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for _ in 0..40 {
                probe.render_interleaved_block(BLOCK, &mut left, &mut right, &mut ducked);
                undocked.render_interleaved_block(BLOCK, &mut left, &mut right, &mut plain);
                assert_eq!(
                    ducked, plain,
                    "a Duck on missing {source} at {rate} Hz ducks nothing"
                );
            }
            assert_worker_render_matches_inline(
                &mut routed,
                &mut inline,
                &format!("Duck on missing {source} at {rate} Hz"),
                |_, _, _| {},
            );
        }
    }
}
