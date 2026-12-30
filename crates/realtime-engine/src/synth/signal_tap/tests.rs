use super::super::test_allocator::count_allocations_and_deallocations;
use super::*;
use crate::synth::types::{BUS_COUNT, INSTRUMENT_SLOT_COUNT};

fn block(frames: usize, first: f32) -> Vec<f32> {
    (0..frames)
        .flat_map(|frame| {
            let value = first + frame as f32;
            [value, value + 0.5]
        })
        .collect()
}

#[test]
fn an_unselected_tap_takes_nothing() {
    let tap = SignalTap::new();
    tap.publish_master(&block(128, 1.0), 128, 48_000);
    assert_eq!(tap.written(SignalSource::Master), 0);
    assert_eq!(tap.sample_rate(), 0);
    let mut out = [9.0_f32; 4];
    assert_eq!(tap.read_latest(SignalSource::Master, 0, &mut out), 0);
    assert_eq!(out, [0.0; 4]);

    tap.select(SignalListener::Display, SignalSource::Master.into());
    tap.select(SignalListener::Display, SignalSet::default());
    tap.publish_master(&block(128, 1.0), 128, 48_000);
    assert_eq!(tap.written(SignalSource::Master), 0);
}

#[test]
fn the_master_tap_keeps_the_mono_average_of_every_frame_at_the_output_rate() {
    let tap = SignalTap::new();
    tap.select(SignalListener::Display, SignalSource::Master.into());
    tap.publish_master(&block(4, 0.0), 4, 48_000);
    assert_eq!(tap.written(SignalSource::Master), 4);
    assert_eq!(tap.sample_rate(), 48_000);
    let mut out = [0.0_f32; 6];
    assert_eq!(tap.read_latest(SignalSource::Master, 0, &mut out), 4);
    assert_eq!(out, [0.0, 0.0, 0.25, 1.25, 2.25, 3.25]);
}

#[test]
fn reads_count_only_samples_after_since_and_wrap_around_the_ring() {
    let tap = SignalTap::new();
    tap.select(SignalListener::Display, SignalSource::Master.into());
    let frames = RING_CAPACITY;
    tap.publish_master(&block(frames, 0.0), frames, 48_000);
    let since = tap.written(SignalSource::Master);
    tap.publish_master(&block(10, 10_000.0), 10, 48_000);
    assert_eq!(tap.written(SignalSource::Master), since + 10);

    let mut out = [0.0_f32; 16];
    assert_eq!(tap.read_latest(SignalSource::Master, since, &mut out), 10);
    assert_eq!(out[..6], [0.0; 6]);
    assert_eq!(out[6], 10_000.25);
    assert_eq!(out[15], 10_009.25);

    let mut all = vec![0.0_f32; RING_CAPACITY + 8];
    assert_eq!(
        tap.read_latest(SignalSource::Master, 0, &mut all),
        RING_CAPACITY
    );
    assert_eq!(all[..8], [0.0; 8]);
    assert_eq!(*all.last().unwrap(), 10_009.25);
    assert_eq!(all[8 + RING_CAPACITY - 11], (frames - 1) as f32 + 0.25);
}

#[test]
fn publishing_a_block_allocates_nothing() {
    let tap = SignalTap::new();
    tap.select(SignalListener::Display, SignalSource::Master.into());
    let samples = block(256, 0.0);
    let ((), allocations, deallocations) = count_allocations_and_deallocations(|| {
        tap.publish_master(&samples, 256, 48_000);
        tap.publish_mono(SignalSource::Master, samples.iter().copied(), 48_000);
        tap.select(SignalListener::Display, SignalSet::default());
        tap.publish_master(&samples, 256, 48_000);
    });
    assert_eq!((allocations, deallocations), (0, 0));
}

#[test]
fn a_set_holds_every_source_it_was_given_and_none_that_does_not_exist() {
    let sources = [SignalSource::Master]
        .into_iter()
        .chain((0..INSTRUMENT_SLOT_COUNT).map(SignalSource::Instrument))
        .chain((0..BUS_COUNT).map(SignalSource::Bus))
        .collect::<Vec<_>>();
    for source in &sources {
        let set = SignalSet::from(*source);
        for other in &sources {
            assert_eq!(set.contains(*other), other == source);
        }
    }
    for source in [
        SignalSource::Instrument(INSTRUMENT_SLOT_COUNT),
        SignalSource::Bus(BUS_COUNT),
    ] {
        assert!(SignalSet::from(source).is_empty());
        assert!(!SignalSet(u16::MAX).contains(source));
    }
}

#[test]
fn listeners_select_their_sources_apart_and_each_source_keeps_its_own_samples() {
    let tap = SignalTap::new();
    let (synth, bus) = (SignalSource::Instrument(3), SignalSource::Bus(1));
    tap.select(SignalListener::Display, synth.into());
    tap.select(SignalListener::Layers, SignalSet::from(synth).with(bus));
    tap.select(SignalListener::Display, SignalSet::default());
    assert!(tap.selected().contains(synth) && tap.selected().contains(bus));

    tap.publish_mono(synth, [1.0, 2.0].into_iter(), 48_000);
    tap.publish_mono(bus, [7.0].into_iter(), 48_000);
    let mut out = [0.0_f32; 2];
    assert_eq!(tap.read_latest(synth, 0, &mut out), 2);
    assert_eq!(out, [1.0, 2.0]);
    assert_eq!(tap.read_latest(bus, 0, &mut out), 1);
    assert_eq!(out, [0.0, 7.0]);
    tap.select(SignalListener::Layers, SignalSet::default());
    assert!(tap.selected().is_empty());
}

#[test]
fn mono_blocks_are_copied_sample_for_sample() {
    let tap = SignalTap::new();
    tap.publish_mono(
        SignalSource::Master,
        [1.0, 3.0, -2.0, 0.0, 5.0].into_iter(),
        48_000,
    );
    let mut out = [0.0_f32; 5];
    assert_eq!(tap.read_latest(SignalSource::Master, 0, &mut out), 5);
    assert_eq!(out, [1.0, 3.0, -2.0, 0.0, 5.0]);
    assert_eq!(tap.sample_rate(), 48_000);
}

#[test]
fn a_peak_is_the_loudest_block_since_it_was_last_taken() {
    let tap = SignalTap::new();
    let source = SignalSource::Instrument(2);
    tap.publish_master(&[0.5, -0.75], 1, 48_000);
    assert_eq!(tap.take_peak(SignalSource::Master), None);
    tap.measure_peaks(true);
    assert_eq!(tap.take_peak(source), None);
    for peak in [0.25, 0.5, 0.125] {
        tap.raise_peak(source, peak);
    }
    assert_eq!(tap.take_peak(source), Some(0.5));
    assert_eq!(tap.take_peak(source), None);
    tap.raise_peak(source, 0.0);
    assert_eq!(tap.take_peak(source), Some(0.0));
    tap.publish_master(&[0.5, -0.75], 1, 48_000);
    assert_eq!(tap.take_peak(SignalSource::Master), Some(0.75));

    tap.raise_peak(source, 0.5);
    tap.measure_peaks(false);
    tap.measure_peaks(true);
    assert_eq!(tap.take_peak(source), None);
}

#[test]
fn an_engine_block_with_an_instrument_or_bus_tapped_allocates_nothing() {
    use crate::synth::SynthEngine;
    let tap: &'static SignalTap = Box::leak(Box::new(SignalTap::new()));
    let mut engine = SynthEngine::new(48_000);
    engine.set_signal_tap(tap);
    engine.note_on(0, 60, 100, 1_000);
    tap.measure_peaks(true);
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    engine.render_interleaved_block(128, &mut left, &mut right, &mut out);
    for source in [SignalSource::Instrument(0), SignalSource::Bus(0)] {
        tap.select(SignalListener::Display, source.into());
        let written = tap.written(source);
        let ((), allocations, deallocations) = count_allocations_and_deallocations(|| {
            engine.render_interleaved_block(128, &mut left, &mut right, &mut out);
        });
        assert_eq!((allocations, deallocations), (0, 0), "{source:?}");
        assert_eq!(tap.written(source), written + 128);
    }
}

/// Prints what listening costs the audio thread, with a voice on every instrument; run with
/// `cargo test --release -p realtime-engine --lib listening_block_costs -- --ignored --nocapture`.
#[test]
#[ignore = "release-mode micro-benchmark"]
fn listening_block_costs() {
    use crate::synth::SynthEngine;
    const BLOCKS: usize = 2_000;
    let tap: &'static SignalTap = Box::leak(Box::new(SignalTap::new()));
    let mut engine = SynthEngine::new(48_000);
    engine.set_signal_tap(tap);
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let mut block_us = |sources: usize, peaks: bool| {
        let sources = (0..sources)
            .map(SignalSource::Instrument)
            .fold(SignalSet::default(), SignalSet::with);
        tap.select(SignalListener::Layers, sources);
        tap.measure_peaks(peaks);
        (0..9)
            .map(|_| {
                for slot in 0..INSTRUMENT_SLOT_COUNT as u8 {
                    engine.note_on(slot, 60, 100, 6_000);
                }
                let started = std::time::Instant::now();
                for _ in 0..BLOCKS {
                    engine.render_interleaved_block(128, &mut left, &mut right, &mut out);
                    tap.publish_master(&out, 128, 48_000);
                }
                started.elapsed().as_secs_f64() * 1.0e6 / BLOCKS as f64
            })
            .fold(f64::MAX, f64::min)
    };
    for _ in 0..2 {
        println!(
            "nobody {:.3}, peaks {:.3}, 8 signals {:.3}, both {:.3} us per 128 frames",
            block_us(0, false),
            block_us(0, true),
            block_us(8, false),
            block_us(8, true),
        );
    }
}

#[test]
fn a_past_block_reads_the_same_however_much_came_after_it() {
    let tap = SignalTap::new();
    let source = SignalSource::Bus(2);
    let ramp = |from: usize| (from..from + 3000).map(|sample| sample as f32);
    tap.publish_mono(source, ramp(0), 48_000);
    tap.touch_rings();
    let mut block = [0.0; 1000];
    for more in [3000, 6000] {
        tap.read_before(source, 2000, &mut block);
        assert_eq!((block[0], block[999]), (1000.0, 1999.0));
        tap.publish_mono(source, ramp(more), 48_000);
    }
}
