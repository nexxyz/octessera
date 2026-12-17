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

/// Two anchors waiting at once each take over at their own frame, not the first one early.
#[test]
fn waiting_anchors_take_over_in_frame_order() {
    let mut clock = TempoClock::new(RATE);
    clock.anchor(
        TempoAnchor::Snap {
            bpm: 90.0,
            pulse: 0.0,
        },
        1_000,
    );
    clock.anchor(TempoAnchor::Tempo { bpm: 100.0 }, 2_000);
    assert_eq!(clock.bpm(), 120.0);
    assert_eq!(clock.pulse_at(1_000), 0.0);
    clock.advance_to(999);
    assert_eq!(clock.bpm(), 120.0, "neither frame is reached");
    clock.advance_to(1_500);
    assert_eq!(clock.bpm(), 90.0);
    clock.advance_to(2_000);
    assert_eq!(clock.bpm(), 100.0);
    assert!((clock.pulse_at(2_000) - 1_000.0 / pulse_len(90.0)).abs() < 1e-9);
}

/// An anchor that arrives after one with a later frame goes before it, and the later one
/// re-anchors on it: a retime placed early still moves the bar anchor's tempo base.
#[test]
fn an_anchor_before_a_waiting_one_goes_first_and_the_later_one_builds_on_it() {
    let snap = TempoAnchor::Snap {
        bpm: 90.0,
        pulse: 0.0,
    };
    let tempo = TempoAnchor::Tempo { bpm: 100.0 };
    let mut in_order = TempoClock::new(RATE);
    in_order.anchor(snap, 1_000);
    in_order.anchor(tempo, 2_000);
    let mut out_of_order = TempoClock::new(RATE);
    out_of_order.anchor(tempo, 2_000);
    out_of_order.anchor(snap, 1_000);
    assert_eq!(out_of_order, in_order);
}

/// With every waiting place taken, the earliest waiting anchor takes over to make room.
#[test]
fn a_full_wait_lets_the_earliest_anchor_take_over() {
    let mut clock = TempoClock::new(RATE);
    for (index, bpm) in [60.0, 70.0, 80.0, 90.0, 100.0].into_iter().enumerate() {
        clock.anchor(TempoAnchor::Tempo { bpm }, 1_000 * (index as u64 + 1));
    }
    assert_eq!(clock.bpm(), 60.0);
    clock.advance_to(4_000);
    assert_eq!(clock.bpm(), 90.0);
    clock.advance_to(5_000);
    assert_eq!(clock.bpm(), 100.0);
}

/// With every waiting place taken, an anchor before all of them takes the earliest one's place
/// instead of building on a clock from after its own frame.
#[test]
fn a_full_wait_never_builds_an_earlier_anchor_on_a_later_one() {
    let mut clock = TempoClock::new(RATE);
    for (index, bpm) in [60.0, 70.0, 80.0, 90.0].into_iter().enumerate() {
        clock.anchor(TempoAnchor::Tempo { bpm }, 2_000 * (index as u64 + 1));
    }
    clock.anchor(
        TempoAnchor::Snap {
            bpm: 100.0,
            pulse: 12.0,
        },
        1_000,
    );
    assert_eq!(clock.bpm(), 120.0, "nothing took over early");
    assert_eq!(clock.pulse_at(999), 999.0 / pulse_len(120.0));
    assert_eq!(clock.pulse_at(1_000), 12.0);
    clock.advance_to(1_000);
    assert_eq!(clock.bpm(), 100.0);
    clock.advance_to(4_000);
    assert_eq!(clock.bpm(), 70.0, "the 60 BPM anchor gave up its place");
    let expected = 12.0 + 3_000.0 / pulse_len(100.0);
    assert!((clock.pulse_at(4_000) - expected).abs() < 1e-9);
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

/// A retime on the frame of a waiting Snap keeps the Snap: the pulse lands there, at the retime's
/// tempo, as a Snap and then a Tempo in turn would leave it.
#[test]
fn a_tempo_on_a_waiting_snaps_frame_keeps_the_snap_and_takes_its_tempo() {
    let mut clock = TempoClock::new(RATE);
    clock.advance_to(1_000);
    let snap = TempoAnchor::Snap {
        bpm: 100.0,
        pulse: 48.0,
    };
    clock.anchor(snap, 5_000);
    clock.anchor(TempoAnchor::Tempo { bpm: 140.0 }, 5_000);
    clock.advance_to(5_000);
    assert_eq!(clock.pulse_at(5_000), 48.0);
    assert_eq!(clock.bpm(), 140.0);
    assert_eq!(clock.beat_at(5_000).phase_bpm, 140.0);
}
