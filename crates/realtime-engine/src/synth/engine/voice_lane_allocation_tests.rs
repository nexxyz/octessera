use super::*;
use crate::synth::types::{SAMPLE_VOICE_LANE_CAPACITY, SYNTH_VOICE_LANE_CAPACITY};
use crate::synth::{SampleBankConfig, SampleBuffer, VoiceStealingMode};

const STEPS: usize = 128;
const BLOCK: usize = 128;
/// Four Synths at the top Max Voices fill the 256-lane synth pool, so the bursts and the 5-s
/// notes fill instruments and the pool.
const MAX_VOICES: u8 = 64;

fn allocation_config() -> InstrumentsConfig {
    let mut synth = default_synth_config();
    synth.amp_env.release_ms = 10.0;
    InstrumentsConfig {
        instruments: (0..INSTRUMENT_SLOT_COUNT)
            .map(|slot| InstrumentSlotConfig {
                fm: None,
                pluck: None,
                drum: None,
                kind: if slot < 4 { "synth" } else { "sampler" }.into(),
                synth,
                mixer: None,
                vibrato: Default::default(),
                voicing: crate::synth::VoicingConfig {
                    max_voices: MAX_VOICES,
                    ..Default::default()
                },
            })
            .collect(),
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    }
}

fn allocation_engine(mode: VoiceStealingMode) -> SynthEngine {
    let mut engine = SynthEngine::new(48_000);
    engine.set_instruments(allocation_config());
    let mut banks = vec![SampleBankConfig::default(); INSTRUMENT_SLOT_COUNT];
    for bank in &mut banks {
        bank.slots[0].buffer = Some(SampleBuffer {
            samples: vec![0.25; 2_400].into(),
            channels: 1,
            sample_rate: 48_000,
        });
    }
    drop(engine.set_sample_banks(banks));
    engine.set_voice_stealing_mode(mode);
    engine
}

/// The notes of one step, drawn from a fixed LCG so every run plays the same burst.
fn step_notes(seed: &mut u32) -> Vec<(u8, u8, u8, u32)> {
    let mut next = || {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *seed >> 8
    };
    let count = 1 + next() % 24;
    (0..count)
        .map(|_| {
            let slot = (next() % INSTRUMENT_SLOT_COUNT as u32) as u8;
            let note = if slot < 4 {
                36 + (next() % 36) as u8
            } else {
                36
            };
            let velocity = 20 + (next() % 100) as u8;
            let duration = [0, 3, 20, 60, 400, 5_000][(next() % 6) as usize];
            (slot, note, velocity, duration)
        })
        .collect()
}

/// Every lane's owner, note and fade, folded into one FNV-1a digest. A sample voice's start clock
/// stays out: the routing tree starts the same notes a block later on its clock.
fn fold_lanes(engine: &SynthEngine, digest: &mut u64) {
    let mut fold = |byte: u64| {
        *digest ^= byte;
        *digest = digest.wrapping_mul(0x100_0000_01b3);
    };
    for lane in 0..SYNTH_VOICE_LANE_CAPACITY {
        let voice = engine.synth_voice_pool.lane(lane).expect("synth lane");
        fold(u64::from(voice.active));
        if voice.active {
            fold(u64::from(voice.instrument_slot));
            fold(u64::from(voice.midi_note));
            fold(u64::from(voice.declick.is_fading()));
        }
    }
    for lane in 0..SAMPLE_VOICE_LANE_CAPACITY {
        let voice = engine.sample_voice_pool.lane(lane).expect("sample lane");
        fold(u64::from(voice.active));
        if voice.active {
            fold(u64::from(voice.instrument_slot));
            fold(u64::from(voice.declick.is_fading()));
        }
    }
}

fn play_step(engine: &mut SynthEngine, notes: &[(u8, u8, u8, u32)], digest: &mut u64) {
    for &(slot, note, velocity, duration) in notes {
        engine.note_on(slot, note, velocity, duration);
    }
    fold_lanes(engine, digest);
}

fn inline_allocation_digest(mode: VoiceStealingMode) -> u64 {
    let mut engine = allocation_engine(mode);
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let mut seed = 0x5eed;
    let mut digest = 0xcbf2_9ce4_8422_2325;
    for _ in 0..STEPS {
        play_step(&mut engine, &step_notes(&mut seed), &mut digest);
        engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
    }
    digest
}

/// One digest per `VoiceStealingMode::ALL` entry; the three Auto modes share one budget at the
/// zero load these runs report.
#[test]
fn inline_voice_allocation_and_stealing_pick_the_same_lanes() {
    let digests = VoiceStealingMode::ALL.map(inline_allocation_digest);
    assert_eq!(
        digests,
        [
            12_520_374_106_728_668_638,
            11_306_459_796_593_087_153,
            13_102_673_742_735_314_580,
            14_774_550_026_950_604_677,
            14_774_550_026_950_604_677,
            14_774_550_026_950_604_677
        ]
    );
}

#[cfg(feature = "routing-tree-executor")]
fn routing_tree_allocation_digest(mode: VoiceStealingMode) -> u64 {
    use super::source_worker_protocol::SourceWorkerRenderDisposition;
    let mut engine = allocation_engine(mode);
    let (lifecycle, mut runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut engine, BLOCK)
            .expect("routing-tree runtime");
    runtime.set_deadline_for_test(std::time::Duration::from_secs(1));
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let mut seed = 0x5eed;
    let mut digest = 0xcbf2_9ce4_8422_2325;
    for _ in 0..STEPS {
        let notes = step_notes(&mut seed);
        let disposition = engine.render_interleaved_block_with_source_runtime_ready_with_controls(
            &mut runtime,
            BLOCK,
            &mut left,
            &mut right,
            &mut out,
            |engine| {
                play_step(engine, &notes, &mut digest);
                Ok(())
            },
        );
        assert_ne!(disposition, SourceWorkerRenderDisposition::Fatal);
    }
    let retirement = runtime.retire();
    assert_eq!(lifecycle.shutdown(retirement).joined_workers, 2);
    digest
}

/// The routing tree places and steals voices exactly as the inline render does.
#[cfg(feature = "routing-tree-executor")]
#[test]
fn routing_tree_voice_allocation_and_stealing_match_the_inline_render() {
    for mode in VoiceStealingMode::ALL {
        assert_eq!(
            routing_tree_allocation_digest(mode),
            inline_allocation_digest(mode),
            "{mode:?}"
        );
    }
}
