use super::factory_sound_renders::read_sample;
use super::*;
use crate::{musical_engine_event, PadEvent};
use realtime_engine::synth::{
    normalize_audio_config, EngineEvent, SampleSlotConfig, SynthEngine, SAMPLE_SLOTS_PER_INSTRUMENT,
};

const RATE: u32 = 48_000;
const WINDOW: usize = 240;
const AUDIBLE_RMS: f32 = 1e-4;

fn factory_engine(runner: &NativeRunner, bus: usize, with_duck: bool) -> SynthEngine {
    let mut payload = runner.audio_snapshot_payload();
    if !with_duck {
        for slot in ["slot1", "slot2", "slot3"] {
            if payload["mixer"]["buses"][bus][slot]["type"] == "duck" {
                payload["mixer"]["buses"][bus][slot] = json!({ "type": "none", "params": {} });
            }
        }
    }
    let audio = normalize_audio_config(&payload).unwrap();
    let mut engine = SynthEngine::new(RATE);
    engine.set_instruments(audio.instruments_config());
    for (slot, instrument) in audio.instruments.iter().enumerate() {
        if let Some(sample) = instrument.active_sample() {
            let slots = (0..SAMPLE_SLOTS_PER_INSTRUMENT)
                .map(|index| SampleSlotConfig {
                    buffer: sample.slots[index].as_deref().map(read_sample),
                    ..Default::default()
                })
                .collect();
            let _ = engine.set_sample_bank(slot, sample.bank(slots));
        }
    }
    engine
}

/// The factory patch's first bars through the runner into an engine with every Duck on `bus` and
/// one without; only the `audible` instruments sound, so the outputs are what `bus` carries.
/// Returns both mono outputs and the frames of I2's kick hits.
fn play_factory(audible: &[usize], bus: usize, bars: u32) -> (Vec<f32>, Vec<f32>, Vec<usize>) {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    for slot in (0..8).filter(|slot| !audible.contains(slot)) {
        runner.instruments[slot].volume = 0;
    }
    let bpm = runner.config_payload()["runtimeConfig"]["transport"]["bpm"]
        .as_f64()
        .unwrap();
    let pulse_frames = (f64::from(RATE) * 60.0 / (bpm * 24.0)).round() as usize;
    let mut dry = factory_engine(&runner, bus, false);
    let mut ducked = factory_engine(&runner, bus, true);
    runner.skip_startup_splash();
    runner.send(HostMessage::TransportStop).unwrap();
    let play = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    let (mut dry_out, mut duck_out, mut kicks) = (Vec::new(), Vec::new(), Vec::new());
    for pulse in 0..=bars * 96 {
        let messages = if pulse == 0 {
            play.clone()
        } else {
            internal_pulses(&mut runner, 1)
        };
        for message in &messages {
            match message {
                RunnerMessage::MusicalEvents { events } => {
                    for event in events {
                        for engine in [&mut dry, &mut ducked] {
                            match musical_engine_event(event, None) {
                                EngineEvent::NoteOn {
                                    instrument_slot,
                                    note,
                                    velocity,
                                    duration_ms,
                                    ..
                                } => engine.note_on(instrument_slot, note, velocity, duration_ms),
                                EngineEvent::NoteOff {
                                    instrument_slot,
                                    note,
                                    ..
                                } => engine.note_off(instrument_slot, note),
                                _ => {}
                            }
                        }
                    }
                }
                RunnerMessage::PadEvents { events } => {
                    for event in events {
                        event.engine_event(None).unwrap();
                        let PadEvent::Hit(hit) = event else {
                            continue;
                        };
                        if hit.instrument_slot == 1 && hit.voice == 0 {
                            kicks.push(dry_out.len());
                        }
                        for engine in [&mut dry, &mut ducked] {
                            engine.pad_hit(
                                hit.instrument_slot,
                                hit.voice,
                                hit.pad,
                                hit.pitch_cents,
                                hit.velocity,
                                None,
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        for (engine, out) in [(&mut dry, &mut dry_out), (&mut ducked, &mut duck_out)] {
            let (mut left, mut right, mut block) = (Vec::new(), Vec::new(), Vec::new());
            engine.render_interleaved_block(pulse_frames, &mut left, &mut right, &mut block);
            out.extend(block.chunks(2).map(|frame| (frame[0] + frame[1]) * 0.5));
        }
    }
    (dry_out, duck_out, kicks)
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

/// Ducked against unducked level in dB over the window starting at `start`; `None` while the
/// unducked window is silent, so silence cannot pass as a dip.
fn gain_db(dry: &[f32], ducked: &[f32], start: usize) -> Option<f32> {
    let range = start..start + WINDOW;
    let reference = rms(&dry[range.clone()]);
    (reference > AUDIBLE_RMS).then(|| 20.0 * (rms(&ducked[range]) / reference).log10())
}

/// Every kick after the first: the bus dips 5 to 9 dB within 50 ms and is back within 2 dB
/// just before the next kick. Kicks whose windows are silent in the unducked render are not
/// counted, and at least four of each must be heard.
fn assert_pumps(audible: &[usize], bus: usize) {
    let (dry, ducked, kicks) = play_factory(audible, bus, 4);
    assert!(
        kicks.len() >= 6,
        "the factory patch plays I2's kick every half second"
    );
    let (mut dipped, mut recovered) = (0, 0);
    for pair in kicks.windows(2).skip(1) {
        let heard: Vec<f32> = (0..50 * RATE as usize / 1000 / WINDOW)
            .filter_map(|n| gain_db(&dry, &ducked, pair[0] + n * WINDOW))
            .collect();
        if !heard.is_empty() {
            let deepest = heard.iter().copied().fold(0.0_f32, f32::min);
            assert!(
                (-9.0..=-5.0).contains(&deepest),
                "bus {bus} dips {deepest:.1} dB after the kick at {}, not between -5 and -9 dB",
                pair[0]
            );
            dipped += 1;
        }
        if let Some(before_next) = gain_db(&dry, &ducked, pair[1] - WINDOW) {
            assert!(
                before_next >= -2.0,
                "bus {bus} is still {before_next:.1} dB down before the kick at {}",
                pair[1]
            );
            recovered += 1;
        }
    }
    assert!(
        dipped >= 4 && recovered >= 4,
        "bus {bus} heard {dipped} dips, {recovered} recoveries"
    );
}

#[test]
fn factory_duck_pumps_on_the_kick() {
    assert_pumps(&[0], 2);
}

#[test]
fn factory_bus_one_duck_pumps_on_the_kick() {
    assert_pumps(&[2, 4], 0);
}
