use super::factory_sound_renders::read_sample;
use super::*;
use platform_core::MusicalEvent;
use realtime_engine::synth::{
    normalize_audio_config, SampleSlotConfig, SynthEngine, SAMPLE_SLOTS_PER_INSTRUMENT,
};

const RATE: u32 = 48_000;
const PULSE_FRAMES: usize = 1_000;
const WINDOW: usize = 240;
const KICK_SPACING: usize = 24 * PULSE_FRAMES;

fn factory_engine(runner: &NativeRunner, with_duck: bool) -> SynthEngine {
    let mut payload = runner.audio_snapshot_payload();
    if !with_duck {
        for slot in ["slot1", "slot2", "slot3"] {
            if payload["mixer"]["buses"][2][slot]["type"] == "duck" {
                payload["mixer"]["buses"][2][slot] = json!({ "type": "none", "params": {} });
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

/// The factory patch's first bars through the runner into an engine with the bus 3 Duck and one
/// without; returns both mono outputs and the frames of I2's kick hits. Only I1 is audible, so
/// the outputs are I1 on its Delay+Duck bus.
fn play_factory(bars: u32) -> (Vec<f32>, Vec<f32>, Vec<usize>) {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    for slot in 1..8 {
        runner.instruments[slot].volume = 0;
    }
    let mut dry = factory_engine(&runner, false);
    let mut ducked = factory_engine(&runner, true);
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
                            match event {
                                MusicalEvent::NoteOn {
                                    channel,
                                    note,
                                    velocity,
                                    duration_ms,
                                } => engine.note_on(
                                    *channel,
                                    *note,
                                    *velocity,
                                    duration_ms.unwrap_or(60_000),
                                ),
                                MusicalEvent::NoteOff { channel, note } => {
                                    engine.note_off(*channel, *note)
                                }
                                MusicalEvent::Cc { .. } => {}
                            }
                        }
                    }
                }
                RunnerMessage::TileHits { hits } => {
                    for hit in hits {
                        if hit.instrument_slot == 1 && hit.voice == 0 {
                            kicks.push(dry_out.len());
                        }
                        for engine in [&mut dry, &mut ducked] {
                            engine.tile_hit(
                                hit.instrument_slot,
                                hit.voice,
                                hit.tile,
                                hit.pitch_cents,
                                hit.velocity,
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        for (engine, out) in [(&mut dry, &mut dry_out), (&mut ducked, &mut duck_out)] {
            let (mut left, mut right, mut block) = (Vec::new(), Vec::new(), Vec::new());
            engine.render_interleaved_block(PULSE_FRAMES, &mut left, &mut right, &mut block);
            out.extend(block.chunks(2).map(|frame| (frame[0] + frame[1]) * 0.5));
        }
    }
    (dry_out, duck_out, kicks)
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

/// Ducked against unducked level in dB over the window starting at `start`.
fn gain_db(dry: &[f32], ducked: &[f32], start: usize) -> f32 {
    let range = start..start + WINDOW;
    20.0 * (rms(&ducked[range.clone()]) / rms(&dry[range]).max(1e-9)).log10()
}

#[test]
fn factory_duck_pumps_on_the_kick() {
    let (dry, ducked, kicks) = play_factory(4);
    assert!(
        kicks.len() >= 6,
        "the factory patch plays I2's kick every half second"
    );
    // I1 is silent until its first chord, so the first kick has nothing to dip.
    for pair in kicks.windows(2).skip(1) {
        assert_eq!(pair[1] - pair[0], KICK_SPACING);
        let kick = pair[0];
        let deepest = (0..50 * RATE as usize / 1000 / WINDOW)
            .map(|n| gain_db(&dry, &ducked, kick + n * WINDOW))
            .fold(0.0_f32, f32::min);
        assert!(
            deepest <= -8.0,
            "I1 dips {deepest:.1} dB after the kick at {kick}"
        );
        let before_next = gain_db(&dry, &ducked, pair[1] - WINDOW);
        assert!(
            before_next >= -2.0,
            "I1 is still {before_next:.1} dB down before the kick at {}",
            pair[1]
        );
    }
}
