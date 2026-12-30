use super::*;
use realtime_engine::synth::{
    default_synth_config, prepare_instruments_config, FxBusConfig, FxBusSlotConfig,
    InstrumentMixerConfig, InstrumentSlotConfig, InstrumentsConfig, MixerConfig, MixerRoute,
    SignalListener, SignalSource, DEFAULT_PAN_POSITIONS,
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
fn bus_routed_synth_events() -> (EngineEventSender, EngineEventReceiver) {
    let instruments = InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "synth".into(),
            synth: default_synth_config(),
            mixer: Some(InstrumentMixerConfig {
                route: MixerRoute::FxBus(0),
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume: 100.0,
            }),
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: Some(MixerConfig {
            buses: vec![FxBusConfig {
                slots: vec![FxBusSlotConfig::Kind("reverb".into())],
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume_pct: 100.0,
            }],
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
    let (_tx, rx) = bus_routed_synth_events();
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
    let (tx, rx) = bus_routed_synth_events();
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
    let (tx, rx) = bus_routed_synth_events();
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
    let (_tx, rx) = bus_routed_synth_events();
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
