use super::*;
use realtime_engine::synth::{
    default_synth_config, prepare_instruments_config, FxBusConfig, FxBusSlotConfig,
    InstrumentMixerConfig, InstrumentSlotConfig, InstrumentsConfig, MixerConfig, MixerRoute,
    SignalListener, SignalSet, SignalSource, DEFAULT_PAN_POSITIONS,
};

fn sounding_source(tap: &'static SignalTap) -> EngineSource {
    let (tx, rx) = event_queue();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 1_000,
        at: None,
    })
    .unwrap();
    let mut source =
        EngineSource::with_block_frames(rx, 48_000, 32, AutoStartLoads::RASPBERRY_LATENCY);
    source.set_signal_tap_for_test(tap);
    source
}

#[test]
fn a_selected_tap_receives_the_mono_average_of_each_final_frame() {
    let tap: &'static SignalTap = Box::leak(Box::new(SignalTap::new()));
    tap.select(SignalListener::Display, SignalSource::Master.into());
    let mut source = sounding_source(tap);

    let jack: Vec<f32> = (0..128).map(|_| source.next().unwrap()).collect();
    assert_eq!(tap.written(SignalSource::Master), 64);
    assert_eq!(tap.sample_rate(), 48_000);
    let mut tapped = [0.0_f32; 64];
    assert_eq!(tap.read_latest(SignalSource::Master, 0, &mut tapped), 64);
    let expected: Vec<f32> = jack
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[left, right]| (left + right) * 0.5)
        .collect();
    assert_eq!(tapped.to_vec(), expected);
    assert!(tapped.iter().any(|sample| *sample != 0.0));
}

#[test]
fn an_unselected_tap_stays_untouched_while_the_source_renders() {
    let tap: &'static SignalTap = Box::leak(Box::new(SignalTap::new()));
    let mut source = sounding_source(tap);
    for _ in 0..128 {
        source.next();
    }
    assert_eq!(tap.written(SignalSource::Master), 0);
}

/// Events that route a sounding synth on slot 0 through a reverb on bus 1.
fn bus_routed_synth_events(count: usize) -> (EngineEventSender, EngineEventReceiver) {
    let instruments = InstrumentsConfig {
        instruments: (0..count)
            .map(|slot| InstrumentSlotConfig {
                fm: None,
                pluck: None,
                drum: None,
                kind: "synth".into(),
                synth: default_synth_config(),
                mixer: Some(InstrumentMixerConfig {
                    route: MixerRoute::FxBus(slot % 4),
                    pan_pos: DEFAULT_PAN_POSITIONS / 2,
                    volume: 100.0,
                }),
                vibrato: Default::default(),
                voicing: Default::default(),
            })
            .collect(),
        mixer: Some(MixerConfig {
            buses: (0..count.min(4))
                .map(|_| FxBusConfig {
                    slots: vec![FxBusSlotConfig::Kind("reverb".into())],
                    pan_pos: DEFAULT_PAN_POSITIONS / 2,
                    volume_pct: 100.0,
                })
                .collect(),
            master: None,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    };
    let (tx, rx) = event_queue();
    tx.send(EngineEvent::SetPreparedInstruments {
        generation: 0,
        config: prepare_instruments_config(instruments, 48_000),
    })
    .unwrap();
    tx.send(EngineEvent::NoteOn {
        instrument_slot: 0,
        note: 60,
        velocity: 100,
        duration_ms: 2_000,
        at: None,
    })
    .unwrap();
    (tx, rx)
}

/// The samples `signal` gets while `source` renders eight 128-frame blocks, after two blocks
/// that let a quantum the workers render ahead with the previous selection land.
fn tapped(source: &mut EngineSource, tap: &SignalTap, signal: SignalSource) -> Vec<f32> {
    tap.select(SignalListener::Display, signal.into());
    for _ in 0..128 * 2 * 2 {
        source.next();
    }
    let since = tap.written(signal);
    for _ in 0..128 * 2 * 8 {
        source.next();
    }
    let mut samples = vec![0.0_f32; 1024];
    let count = tap.read_latest(signal, since, &mut samples);
    samples.split_off(samples.len() - count)
}

fn assert_instrument_and_bus_taps(source: &mut EngineSource) {
    let tap: &'static SignalTap = Box::leak(Box::new(SignalTap::new()));
    source.set_signal_tap_for_test(tap);
    let instrument = tapped(source, tap, SignalSource::Instrument(0));
    assert!(instrument.iter().any(|sample| sample.abs() > 1.0e-3));
    let bus = tapped(source, tap, SignalSource::Bus(0));
    assert!(bus.iter().any(|sample| sample.abs() > 1.0e-4));
    let silent = tapped(source, tap, SignalSource::Instrument(1));
    assert!(silent.iter().all(|sample| *sample == 0.0));
    assert_eq!(tapped(source, tap, SignalSource::Master).len(), 1024);
    assert_eq!(tap.sample_rate(), 48_000);
}

#[test]
fn the_inline_engine_taps_its_instrument_and_bus_blocks() {
    let (_tx, rx) = bus_routed_synth_events(1);
    let mut source =
        EngineSource::with_block_frames(rx, 48_000, 128, AutoStartLoads::RASPBERRY_LATENCY);
    assert_instrument_and_bus_taps(&mut source);
}

/// The peaks of instrument 1, instrument 2, bus 1 and the master over the next 64 blocks.
fn peaks_of_64_blocks(source: &mut EngineSource, tap: &SignalTap) -> [Option<f32>; 4] {
    for _ in 0..128 * 2 * 64 {
        source.next();
    }
    [
        SignalSource::Instrument(0),
        SignalSource::Instrument(1),
        SignalSource::Bus(0),
        SignalSource::Master,
    ]
    .map(|source| tap.take_peak(source))
}

/// Peaks count the volume: the instrument is muted while its reverb still rings on the bus.
fn assert_peaks_after_volume(source: &mut EngineSource, tx: &EngineEventSender) -> [f32; 3] {
    let tap: &'static SignalTap = Box::leak(Box::new(SignalTap::new()));
    source.set_signal_tap_for_test(tap);
    assert_eq!(peaks_of_64_blocks(source, tap), [None; 4]);
    tap.measure_peaks(true);
    let [Some(loud), Some(other), Some(bus), Some(master)] = peaks_of_64_blocks(source, tap) else {
        panic!("every source is measured");
    };
    assert!(
        loud > 0.01 && bus > 1.0e-3 && master > 1.0e-3,
        "{loud} {bus} {master}"
    );
    assert_eq!(other, 0.0);
    let volume = |volume_pct| EngineEvent::SetInstrumentMixer {
        instrument_slot: 0,
        generation: 0,
        volume_pct: Some(volume_pct),
        pan_pos: None,
    };
    tx.send(volume(50.0)).unwrap();
    let _ = peaks_of_64_blocks(source, tap);
    let half = peaks_of_64_blocks(source, tap)[0].unwrap();
    assert!((half / loud - 0.5).abs() < 0.1, "{half} of {loud}");
    tx.send(volume(0.0)).unwrap();
    let _ = peaks_of_64_blocks(source, tap);
    let [muted, _, tail, _] = peaks_of_64_blocks(source, tap);
    assert_eq!(muted, Some(0.0));
    assert!(tail.unwrap() > 0.0);
    [loud, bus, master]
}

fn inline_peaks() -> [f32; 3] {
    let (tx, rx) = bus_routed_synth_events(1);
    let mut source =
        EngineSource::with_block_frames(rx, 48_000, 128, AutoStartLoads::RASPBERRY_LATENCY);
    assert_peaks_after_volume(&mut source, &tx)
}

#[test]
fn the_inline_engine_measures_peaks_after_the_volume() {
    inline_peaks();
}

#[cfg(feature = "routing-tree-executor")]
#[test]
fn routing_tree_workers_measure_the_peaks_the_inline_engine_does() {
    let (tx, rx) = bus_routed_synth_events(1);
    let (mut source, shutdown) = EngineSource::with_routing_tree_persistent_workers(
        rx,
        48_000,
        128,
        None,
        AutoStartLoads::RASPBERRY_LATENCY,
    )
    .expect("routing-tree runtime");
    let peaks = assert_peaks_after_volume(&mut source, &tx);
    drop(source);
    assert_eq!(shutdown.shutdown().joined_workers, 2);
    for (tree, inline) in peaks.into_iter().zip(inline_peaks()) {
        assert!(
            (tree / inline - 1.0).abs() < 0.05,
            "{tree} against {inline}"
        );
    }
}

#[cfg(feature = "routing-tree-executor")]
#[test]
fn routing_tree_workers_tap_the_instrument_and_bus_they_own() {
    let (_tx, rx) = bus_routed_synth_events(1);
    let (mut source, shutdown) = EngineSource::with_routing_tree_persistent_workers(
        rx,
        48_000,
        128,
        None,
        AutoStartLoads::RASPBERRY_LATENCY,
    )
    .expect("routing-tree runtime");
    assert_instrument_and_bus_taps(&mut source);
    drop(source);
    assert_eq!(shutdown.shutdown().joined_workers, 2);
}

/// Prints what listening costs the audio output, eight reverbed synths sounding, on `source`.
fn print_listening_costs(name: &str, source: &mut EngineSource, tx: &EngineEventSender) {
    const BLOCKS: usize = 1_000;
    const ROUNDS: usize = 41;
    let tap: &'static SignalTap = Box::leak(Box::new(SignalTap::new()));
    source.set_signal_tap_for_test(tap);
    let instruments = (0..8)
        .map(SignalSource::Instrument)
        .fold(SignalSet::default(), SignalSet::with);
    let cases = [
        ("nobody", SignalSet::default(), false),
        ("peaks", SignalSet::default(), true),
        ("8 signals", instruments, false),
        ("both", instruments, true),
    ];
    let mut spent = [const { Vec::new() }; 4];
    // The cases take turns, so what else runs on the machine meets them alike.
    for _ in 0..ROUNDS {
        for ((_, signals, peaks), spent) in cases.iter().zip(&mut spent) {
            tap.select(SignalListener::Layers, *signals);
            tap.measure_peaks(*peaks);
            for instrument_slot in 0..8 {
                tx.send(EngineEvent::NoteOn {
                    instrument_slot,
                    note: 60,
                    velocity: 100,
                    duration_ms: 6_000,
                    at: None,
                })
                .unwrap();
            }
            for _ in 0..128 * 2 * 20 {
                source.next();
            }
            let started = Instant::now();
            for _ in 0..128 * 2 * BLOCKS {
                std::hint::black_box(source.next());
            }
            spent.push(started.elapsed().as_secs_f64() * 1.0e6 / BLOCKS as f64);
        }
    }
    for ((case, ..), mut spent) in cases.into_iter().zip(spent) {
        spent.sort_by(f64::total_cmp);
        println!(
            "{name}, {case}: best {:.2}, median {:.2} us per 128 frames",
            spent[0],
            spent[ROUNDS / 2]
        );
    }
}

/// Run with `cargo test --release -p rodio-engine-source --features routing-tree-executor
/// listening_costs -- --ignored --nocapture --test-threads 1`.
#[test]
#[ignore = "release-mode micro-benchmark"]
fn listening_costs_inline() {
    let (tx, rx) = bus_routed_synth_events(8);
    let mut source =
        EngineSource::with_block_frames(rx, 48_000, 128, AutoStartLoads::RASPBERRY_LATENCY);
    print_listening_costs("inline", &mut source, &tx);
}

#[cfg(feature = "routing-tree-executor")]
#[test]
#[ignore = "release-mode micro-benchmark"]
fn listening_costs_on_the_routing_tree() {
    let (tx, rx) = bus_routed_synth_events(8);
    let (mut source, shutdown) = EngineSource::with_routing_tree_persistent_workers(
        rx,
        48_000,
        128,
        None,
        AutoStartLoads::RASPBERRY_LATENCY,
    )
    .expect("routing-tree runtime");
    print_listening_costs("routing tree", &mut source, &tx);
    drop(source);
    assert_eq!(shutdown.shutdown().joined_workers, 2);
}
