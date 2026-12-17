//! A plucked string's controls: prepared and live values sound alike, change the audio within
//! bounds and leave a ringing string ringing.

use super::super::*;
use super::pluck_tests::{pluck_engine, pluck_slot};
use super::VoiceSource;
use crate::synth::{PluckConfig, PluckParamId, ScalarMutation};

#[test]
fn pluck_held_live_coefficients_and_next_pick_do_not_restart_ring() {
    let mut engine = pluck_engine(PluckConfig::default(), 44_100);
    engine.note_on(0, 69, 100, 10_000);
    for _ in 0..300 {
        engine.next_sample();
    }
    let held = *engine.synth_voice_pool.lane(0).unwrap();
    let VoiceSource::Pluck { settings } = engine.synth_render_configs[0].source else {
        panic!("expected Plucked source");
    };
    assert_eq!(
        (
            settings.decay_ms,
            settings.brightness_pct,
            settings.pick_position_pct
        ),
        (1070.0, 65.0, 25.0)
    );
    for (id, value) in [
        (PluckParamId::DecayMs, 200.0),
        (PluckParamId::BrightnessPct, 10.0),
        (PluckParamId::PickPositionPct, 40.0),
    ] {
        assert_eq!(
            engine.set_pluck_param_typed(0, id, value),
            ScalarMutation::Changed
        );
    }
    engine.land_live_param_glides();
    let before = engine.synth_voice_pool.lane(0).unwrap();
    assert_eq!(before.pluck.write, held.pluck.write);
    assert_eq!(before.pluck.emitted, held.pluck.emitted);
    assert_eq!(before.pluck.pick_offset, held.pluck.pick_offset);
    engine.next_sample();
    let after = engine.synth_voice_pool.lane(0).unwrap();
    assert_eq!(
        after.pluck.write,
        (held.pluck.write + 1) % crate::synth::pluck_string::RING_LEN
    );
    assert!(after.pluck.loss < held.pluck.loss);
    assert!(after.pluck.brightness < held.pluck.brightness);
    assert_eq!(after.pluck.pick_offset, held.pluck.pick_offset);
    let retuned = crate::synth::pluck_string::PluckState::note_on(
        after.freq_hz,
        44_100,
        69,
        100,
        crate::synth::pluck_string::PluckStringSettings {
            decay_ms: 200.0,
            brightness_pct: 10.0,
            ..settings
        },
    );
    assert_eq!(
        (after.pluck.delay, after.pluck.fraction.to_bits()),
        (retuned.delay, retuned.fraction.to_bits())
    );
    assert_ne!(
        (after.pluck.delay, after.pluck.fraction),
        (held.pluck.delay, held.pluck.fraction)
    );
    engine.note_on(0, 69, 100, 10_000);
    let new_voice = engine.synth_voice_pool.lane(1).unwrap();
    assert_ne!(new_voice.pluck.pick_offset, held.pluck.pick_offset);
}

#[test]
fn pluck_string_controls_affect_audio_without_unbounded_output() {
    let defaults = PluckConfig::default();
    for (field, changed) in [
        (
            "decay",
            PluckConfig {
                decay_ms: 150.0,
                ..defaults
            },
        ),
        (
            "brightness",
            PluckConfig {
                brightness_pct: 0.0,
                ..defaults
            },
        ),
        (
            "pick",
            PluckConfig {
                pick_position_pct: 50.0,
                ..defaults
            },
        ),
        (
            "pick depth",
            PluckConfig {
                pick_depth_pct: 15,
                ..defaults
            },
        ),
    ] {
        let mut original = pluck_engine(defaults, 44_100);
        let mut edited = pluck_engine(changed, 44_100);
        for engine in [&mut original, &mut edited] {
            engine.note_on(0, 69, 127, 10_000);
        }
        let mut difference = 0.0;
        for _ in 0..2_048 {
            let a = original.next_sample();
            let b = edited.next_sample();
            assert!(a.is_finite() && b.is_finite() && a.abs() < 4.0 && b.abs() < 4.0);
            difference += (a - b).abs();
        }
        assert!(difference > 0.05, "{field}: {difference}");
    }
}

#[test]
fn pluck_prepared_and_live_controls_match_with_held_ring_continuity() {
    let cfg = PluckConfig::default();
    for (param, value) in [
        (PluckParamId::DecayMs, 220.0),
        (PluckParamId::BrightnessPct, 10.0),
        (PluckParamId::PickPositionPct, 40.0),
    ] {
        let mut prepared = pluck_engine(cfg, 44_100);
        let mut live = pluck_engine(cfg, 44_100);
        for engine in [&mut prepared, &mut live] {
            engine.note_on(0, 69, 120, 10_000);
            for _ in 0..500 {
                engine.next_sample();
            }
        }
        let before = *live.synth_voice_pool.lane(0).unwrap();
        let mut patch = cfg;
        match param {
            PluckParamId::DecayMs => patch.decay_ms = value,
            PluckParamId::BrightnessPct => patch.brightness_pct = value,
            PluckParamId::PickPositionPct => patch.pick_position_pct = value,
            _ => unreachable!(),
        }
        let _ = prepared.apply_prepared_instrument_owner(
            0,
            prepare_instrument_slot_config(pluck_slot(patch, "direct")),
            None,
        );
        assert_eq!(
            live.set_pluck_param_typed(0, param, value),
            ScalarMutation::Changed
        );
        live.land_live_param_glides();
        for engine in [&prepared, &live] {
            let held = engine.synth_voice_pool.lane(0).unwrap();
            assert_eq!(held.pluck.write, before.pluck.write);
            assert_eq!(held.pluck.emitted, before.pluck.emitted);
            assert_eq!(held.pluck.pick_offset, before.pluck.pick_offset);
        }
        for _ in 0..512 {
            assert_eq!(
                prepared.next_sample().to_bits(),
                live.next_sample().to_bits()
            );
        }
    }
}
