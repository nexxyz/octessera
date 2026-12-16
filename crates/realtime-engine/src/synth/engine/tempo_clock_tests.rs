use super::*;
use crate::synth::TempoAnchor;
use serde_json::json;

const RATE: u32 = 48_000;
const BLOCK: usize = 256;

fn render(engine: &mut SynthEngine, blocks: usize) {
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..blocks {
        engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
    }
}

fn press(engine: &mut SynthEngine, fx_type: &str, pulses: (&str, f64), target: MomentaryFxTarget) {
    engine.momentary_fx_start(
        fx_type.into(),
        fx_type.into(),
        BTreeMap::from([(pulses.0.to_string(), json!(pulses.1))]),
        target,
    );
}

fn voice<'a>(engine: &'a SynthEngine, id: &str) -> &'a super::momentary_fx_voice::MomentaryFxVoice {
    &engine
        .momentary_fx
        .iter()
        .find(|fx| fx.id == id)
        .expect("a running Play FX")
        .voice
}

/// A Play FX on the master and one on an instrument time their note values at 120 BPM before
/// any anchor, and at an anchor's tempo from the block its frame falls in on.
#[test]
fn play_fx_on_every_target_follow_the_clock_from_the_anchor_frame_on() {
    let mut engine = SynthEngine::new(RATE);
    press(
        &mut engine,
        "stutter",
        ("ratePulses", 6.0),
        MomentaryFxTarget::Global,
    );
    press(
        &mut engine,
        "trance_gate",
        ("ratePulses", 6.0),
        MomentaryFxTarget::Instrument { index: 0 },
    );
    let lengths = |engine: &SynthEngine| {
        (
            voice(engine, "stutter").stutter().segment_len,
            voice(engine, "trance_gate").trance_gate().period,
        )
    };
    render(&mut engine, 1);
    assert_eq!(lengths(&engine), (6_000, 6_000.0));
    engine.with_event_frame_offset(BLOCK as u32 + 10, |engine| {
        engine.tempo_anchor(TempoAnchor::Snap {
            bpm: 60.0,
            pulse: 0.0,
        })
    });
    render(&mut engine, 1);
    assert_eq!(
        lengths(&engine),
        (6_000, 6_000.0),
        "the anchor is a block ahead"
    );
    render(&mut engine, 1);
    assert_eq!(
        lengths(&engine),
        (6_000, 6_000.0),
        "it falls inside this block"
    );
    render(&mut engine, 1);
    assert_eq!(lengths(&engine), (12_000, 12_000.0));
}

/// A let-go Dub Throw's tail takes a retime's tempo while it rings.
#[test]
fn a_released_dub_throw_takes_a_retime() {
    let mut engine = SynthEngine::new(RATE);
    press(
        &mut engine,
        "dub_throw",
        ("timePulses", 24.0),
        MomentaryFxTarget::Global,
    );
    render(&mut engine, 1);
    drop(engine.momentary_fx_stop("dub_throw"));
    assert!(engine.momentary_fx[0].releasing);
    engine.tempo_anchor(TempoAnchor::Tempo { bpm: 90.0 });
    render(&mut engine, 1);
    assert_eq!(voice(&engine, "dub_throw").dub_throw().delay_len, 32_000.0);
}
