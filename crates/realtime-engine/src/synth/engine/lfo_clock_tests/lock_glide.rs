//! A locked LFO off its grid, from a clamp, a tempo sweep or a Rate Note, Phase Lock, Phase or
//! Rate Mode change, glides back to it rather than stepping.

use super::*;

#[test]
fn a_clamped_locked_lfo_only_advances_and_glides_back_once_in_range() {
    let fastest = [
        ("rateMode", json!(1)),
        ("ratePulses", json!(2)),
        ("phaseLock", json!(1)),
    ];
    let mut engine = holding("tremolo", &fastest);
    engine.tempo_anchor(TempoAnchor::Snap {
        bpm: 240.0,
        pulse: 0.0,
    });
    render(&mut engine);
    let block_turns = BLOCK as f64 / f64::from(SAMPLE_RATE);
    for _ in 0..40 {
        let before = phase(&engine);
        render(&mut engine);
        let advanced = (phase(&engine) - before - TAU * 40.0 * block_turns).rem_euclid(TAU);
        let advanced = advanced.min(TAU - advanced);
        assert!(advanced < 1.0e-3, "48 Hz is past 40 Hz: {advanced} rad off");
    }
    let back = engine.sample_clock;
    let pulse_at_back = back as f64 * 96.0 / f64::from(SAMPLE_RATE);
    engine.tempo_anchor(TempoAnchor::Tempo { bpm: 120.0 });
    // Back at 24 Hz it glides to its grid at no more than 2 Hz off its rate.
    let largest_glide = TAU * 2.0 * block_turns + 1.0e-4;
    for _ in 0..400 {
        let before = phase(&engine);
        render(&mut engine);
        let off_rate = (phase(&engine) - before - TAU * 24.0 * block_turns).rem_euclid(TAU);
        let off_rate = off_rate.min(TAU - off_rate);
        assert!(off_rate <= largest_glide, "{off_rate} rad off its rate");
    }
    let pulse = pulse_at_back + (engine.sample_clock - back) as f64 * 48.0 / 48_000.0;
    let expected = TAU * ((pulse / 2.0) + 0.75).rem_euclid(1.0);
    let off = (phase(&engine) - expected).rem_euclid(TAU);
    let off = off.min(TAU - off);
    assert!(
        off < 1.0e-3,
        "24 Hz at 120 BPM is back on its grid: {off} rad off"
    );
}

#[test]
fn a_locked_tremolo_under_a_tempo_sweep_never_steps() {
    let unmodulated_step = |engine: &mut SynthEngine| {
        let mut largest = 0.0_f64;
        let mut last = phase(engine);
        for _ in 0..200 {
            render(engine);
            let step = (phase(engine) - last).rem_euclid(TAU);
            largest = largest.max(step);
            last = phase(engine);
        }
        largest
    };
    let mut steady = holding("tremolo", &locked_quarter());
    let steady_step = unmodulated_step(&mut steady);
    let mut swept = holding("tremolo", &locked_quarter());
    let mut largest = 0.0_f64;
    let mut last = phase(&swept);
    for block in 0..200 {
        let bpm = 120.0 + 6.0 * (block as f32 * 0.05).sin();
        swept.tempo_anchor(TempoAnchor::Tempo { bpm });
        render(&mut swept);
        let step = (phase(&swept) - last).rem_euclid(TAU);
        largest = largest.max(step);
        last = phase(&swept);
    }
    assert!(
        largest <= steady_step * 1.06,
        "{largest} rad per block against {steady_step}"
    );
}

/// A Rate Note, Phase Lock, Phase or Rate Mode change while a locked Tremolo, Chorus or Flanger
/// plays glides it to its new grid: no block moves its phase more than its rate plus the 2 Hz
/// glide, so its gain or delay read never steps, and it ends on the grid.
#[test]
fn a_locked_lfo_glides_to_its_grid_after_a_note_lock_phase_or_mode_change() {
    let block_turns = BLOCK as f64 / f64::from(SAMPLE_RATE);
    let largest_step = TAU * (2.0 + 2.0) * block_turns + 1.0e-4;
    let changes = [
        (FxParamId::RatePulses, 48.0),
        (FxParamId::PhaseLock, 0.0),
        (FxParamId::PhaseLock, 1.0),
        (FxParamId::PhaseDeg, 90.0),
        (FxParamId::PhaseDeg, 270.0),
        (FxParamId::RateMode, 0.0),
        (FxParamId::RateMode, 1.0),
        (FxParamId::RatePulses, 24.0),
    ];
    for kind in ["tremolo", "chorus", "flanger"] {
        let mut engine = holding(
            kind,
            &[
                ("rateHz", json!(1.3)),
                ("rateMode", json!(1)),
                ("ratePulses", json!(24)),
            ],
        );
        for _ in 0..20 {
            render(&mut engine);
        }
        let mut largest = 0.0_f64;
        for (id, value) in changes {
            engine.set_fx_bus_param(0, 0, id, value);
            for _ in 0..61 {
                let before = lfo_phase(&engine);
                render(&mut engine);
                let step = (lfo_phase(&engine) - before).rem_euclid(TAU);
                largest = largest.max(step.min(TAU - step));
            }
        }
        assert!(
            largest <= largest_step,
            "{kind}: {largest} rad in one block"
        );
        for _ in 0..400 {
            render(&mut engine);
        }
        let pulse = engine.sample_clock as f64 * 48.0 / f64::from(SAMPLE_RATE);
        let expected = TAU * ((pulse / 24.0) + 0.75).rem_euclid(1.0);
        let off = (lfo_phase(&engine) - expected).rem_euclid(TAU);
        assert!(
            off.min(TAU - off) < 1.0e-3,
            "{kind}: {off} rad off its grid"
        );
    }
}

/// A slow locked LFO (2/1 and 8/1 at 120 BPM) whose Phase edit leaves it most of half a wave
/// behind its grid lands there within about a second and a half instead of halting until the grid
/// comes round, and no block moves it faster than 4 Hz.
#[test]
fn a_slow_locked_lfo_far_behind_its_grid_lands_within_a_second_and_a_half() {
    let block_seconds = BLOCK as f64 / f64::from(SAMPLE_RATE);
    for pulses in [192_u32, 768] {
        let mut engine = holding(
            "tremolo",
            &[("rateMode", json!(1)), ("ratePulses", json!(pulses))],
        );
        for _ in 0..20 {
            render(&mut engine);
        }
        engine.set_fx_bus_param(0, 0, FxParamId::PhaseDeg, 100.0);
        let mut largest = 0.0_f64;
        for _ in 0..(1.65 / block_seconds) as usize {
            let before = lfo_phase(&engine);
            render(&mut engine);
            largest = largest.max((lfo_phase(&engine) - before).rem_euclid(TAU));
        }
        assert!(
            largest <= TAU * 4.0 * block_seconds + 1.0e-4,
            "{pulses}: {largest} rad in one block"
        );
        let pulse = engine.sample_clock as f64 * 48.0 / f64::from(SAMPLE_RATE);
        let expected = TAU * ((pulse / f64::from(pulses)) + 100.0 / 360.0).rem_euclid(1.0);
        let off = (lfo_phase(&engine) - expected).rem_euclid(TAU);
        assert!(
            off.min(TAU - off) < 1.0e-3,
            "{pulses}: {off} rad off its grid"
        );
    }
}

/// A locked 8/1 Chorus at 60 BPM (1/32 Hz) whose Phase steps back 5 or 10 degrees slows down
/// until its grid catches up, landing within about a second and a half: no block moves it by more
/// than twice its own step (the sample-by-sample phase rounds a slow LFO's steps) or back by more
/// than the 0.01 radians it lands from, so it never sweeps the cycle round to the grid.
#[test]
fn a_slow_locked_lfo_a_little_ahead_of_its_grid_slows_down_to_it() {
    let block_seconds = BLOCK as f64 / f64::from(SAMPLE_RATE);
    let own_step = TAU * block_seconds / 32.0;
    for back in [5.0_f32, 10.0] {
        let mut engine = holding(
            "chorus",
            &[("rateMode", json!(1)), ("ratePulses", json!(768))],
        );
        engine.tempo_anchor(TempoAnchor::Snap {
            bpm: 60.0,
            pulse: 0.0,
        });
        for _ in 0..20 {
            render(&mut engine);
        }
        engine.set_fx_bus_param(0, 0, FxParamId::PhaseDeg, 270.0 - back);
        let (start, mut elapsed) = (lfo_phase(&engine), 0.0_f64);
        for _ in 0..(1.5 / block_seconds) as usize {
            let before = lfo_phase(&engine);
            render(&mut engine);
            elapsed += block_seconds;
            let step = (lfo_phase(&engine) - before + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
            assert!(
                step > -0.01 && step < 2.0 * own_step,
                "{back}°: {step} rad in one block against {own_step}"
            );
        }
        let expected = start + TAU * (elapsed / 32.0 - f64::from(back) / 360.0);
        let off = (lfo_phase(&engine) - expected).rem_euclid(TAU);
        assert!(
            off.min(TAU - off) < 1.0e-3,
            "{back}°: {off} rad off its grid"
        );
    }
}
