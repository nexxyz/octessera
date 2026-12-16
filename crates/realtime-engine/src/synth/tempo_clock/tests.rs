use super::{pulse_frames, TempoAnchor, TempoClock, BAR_PULSES};

const RATE: u32 = 48_000;

/// Frames per pulse at `bpm`.
fn pulse_len(bpm: f32) -> f64 {
    60.0 * f64::from(RATE) / (f64::from(bpm) * 24.0)
}

fn frame_of(pulse: f64, bpm: f32) -> u64 {
    (pulse * pulse_len(bpm)).round() as u64
}

#[test]
fn runs_at_120_from_pulse_0_before_the_first_anchor() {
    let clock = TempoClock::new(RATE);
    assert_eq!(clock.bpm(), 120.0);
    assert_eq!(clock.pulse_at(0), 0.0);
    assert!((clock.pulse_at(RATE as u64) - 48.0).abs() < 1e-9);
}

#[test]
fn a_snap_puts_its_pulse_on_its_frame_and_extrapolates_at_its_tempo() {
    let mut clock = TempoClock::new(RATE);
    clock.anchor(
        TempoAnchor::Snap {
            bpm: 90.0,
            pulse: 0.0,
        },
        10_000,
    );
    clock.advance_to(10_000);
    assert_eq!(clock.pulse_at(10_000), 0.0);
    assert_eq!(clock.bpm(), 90.0);
    let bar = 10_000 + frame_of(BAR_PULSES, 90.0);
    assert!((clock.pulse_at(bar) - BAR_PULSES).abs() < 1e-9);
    assert_eq!(
        pulse_frames(24.0, 90.0, RATE),
        (pulse_len(90.0) * 24.0) as f32
    );
}

#[test]
fn a_follow_anchor_keeps_the_pulse_and_folds_a_small_error_into_the_next_bar() {
    let mut clock = TempoClock::new(RATE);
    clock.anchor(
        TempoAnchor::Snap {
            bpm: 120.0,
            pulse: 0.0,
        },
        0,
    );
    let bar = frame_of(BAR_PULSES, 120.0);
    clock.anchor(
        TempoAnchor::Follow {
            bpm: 120.0,
            pulse: BAR_PULSES + 0.5,
        },
        bar,
    );
    clock.advance_to(bar);
    assert!((clock.pulse_at(bar) - BAR_PULSES).abs() < 1e-9, "no jump");
    let fold = clock.phase_bpm_at(bar);
    assert!((fold - 120.0 * (1.0 + 0.5 / BAR_PULSES)).abs() < 1e-9);
    let next_bar = bar + frame_of(BAR_PULSES, 120.0);
    assert!(
        (clock.pulse_at(next_bar) - (2.0 * BAR_PULSES + 0.5)).abs() < 1e-6,
        "lands on the runner's pulse a bar later"
    );
    assert_eq!(clock.bpm(), 120.0, "lengths keep the anchor tempo");
}

#[test]
fn an_error_over_one_pulse_snaps_instead() {
    let mut clock = TempoClock::new(RATE);
    clock.anchor(
        TempoAnchor::Follow {
            bpm: 100.0,
            pulse: 960.0,
        },
        5_000,
    );
    clock.advance_to(5_000);
    assert_eq!(clock.pulse_at(5_000), 960.0);
    assert_eq!(clock.phase_bpm_at(5_000), 100.0);
}

#[test]
fn a_tempo_anchor_moves_only_the_tempo() {
    let mut clock = TempoClock::new(RATE);
    clock.anchor(
        TempoAnchor::Snap {
            bpm: 120.0,
            pulse: 0.0,
        },
        0,
    );
    let at = 12_345;
    let before = clock.pulse_at(at);
    clock.anchor(TempoAnchor::Tempo { bpm: 90.0 }, at);
    clock.advance_to(at);
    assert!((clock.pulse_at(at) - before).abs() < 1e-9);
    assert_eq!(clock.bpm(), 90.0);
    let later = at + frame_of(24.0, 90.0);
    assert!((clock.pulse_at(later) - before - 24.0).abs() < 1e-9);
}

#[test]
fn an_anchor_applied_twice_changes_nothing() {
    for anchor in [
        TempoAnchor::Snap {
            bpm: 133.0,
            pulse: 192.0,
        },
        TempoAnchor::Follow {
            bpm: 133.0,
            pulse: 96.3,
        },
        TempoAnchor::Tempo { bpm: 77.0 },
    ] {
        let mut clock = TempoClock::new(RATE);
        clock.anchor(
            TempoAnchor::Snap {
                bpm: 120.0,
                pulse: 0.0,
            },
            0,
        );
        clock.advance_to(0);
        let frame = frame_of(96.0, 120.0);
        clock.anchor(anchor, frame);
        let once = clock;
        clock.anchor(anchor, frame);
        assert_eq!(clock, once, "{anchor:?}");
        clock.advance_to(frame);
        clock.anchor(anchor, frame);
        clock.advance_to(frame);
        let mut applied = once;
        applied.advance_to(frame);
        assert_eq!(clock, applied, "{anchor:?} after it took over");
    }
}

#[test]
fn a_waiting_anchor_takes_over_at_its_frame() {
    let mut clock = TempoClock::new(RATE);
    clock.anchor(
        TempoAnchor::Snap {
            bpm: 90.0,
            pulse: 48.0,
        },
        4_096,
    );
    let mut master = clock;
    master.advance_to(3_840);
    assert_eq!(master.bpm(), 120.0, "the master is still a block behind");
    let mut source = clock;
    source.advance_to(4_096);
    assert_eq!(source.bpm(), 90.0);
    assert_eq!(source.pulse_at(4_096), 48.0);
    master.advance_to(4_096);
    assert_eq!(master, source);
}

#[test]
fn a_later_anchor_lets_the_waiting_one_take_over_first() {
    let mut clock = TempoClock::new(RATE);
    clock.anchor(
        TempoAnchor::Snap {
            bpm: 90.0,
            pulse: 0.0,
        },
        1_000,
    );
    clock.anchor(TempoAnchor::Tempo { bpm: 100.0 }, 2_000);
    assert_eq!(clock.bpm(), 90.0);
    assert_eq!(clock.pulse_at(1_000), 0.0);
    clock.advance_to(2_000);
    assert_eq!(clock.bpm(), 100.0);
    assert!((clock.pulse_at(2_000) - 1_000.0 / pulse_len(90.0)).abs() < 1e-9);
}

/// Panic drops the anchors parked for later and an output rebuild starts a fresh clock at 120
/// from pulse 0; either way the next bar anchor puts the clock on the beat within that bar, and
/// the phase tempo never strays from the anchor tempo by more than the one-pulse fold.
#[test]
fn the_next_bar_anchor_recovers_from_a_panic_or_a_rebuild_without_a_tempo_swing() {
    let bpm = 90.0;
    let bar = |index: u64| 1_000 + frame_of(BAR_PULSES * index as f64, bpm);
    let mut playing = TempoClock::new(RATE);
    playing.anchor(TempoAnchor::Snap { bpm, pulse: 0.0 }, bar(0));
    playing.advance_to(bar(0));
    let mut panicked = playing;
    panicked.anchor(TempoAnchor::Tempo { bpm: 120.0 }, bar(1) - 200);
    panicked.advance_to(bar(1) - 200);
    let rebuilt = TempoClock::new(RATE);
    for mut clock in [panicked, rebuilt] {
        let pulse = 2.0 * BAR_PULSES;
        clock.anchor(TempoAnchor::Follow { bpm, pulse }, bar(2));
        clock.advance_to(bar(2));
        let fold = clock.phase_bpm_at(bar(2));
        assert!(
            (fold - f64::from(bpm)).abs() <= f64::from(bpm) / BAR_PULSES,
            "{fold}"
        );
        assert!((clock.pulse_at(bar(3)) - 3.0 * BAR_PULSES).abs() < 1e-6);
        assert_eq!(clock.bpm(), bpm);
    }
}
