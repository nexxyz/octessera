use super::*;

#[test]
fn prepared_delay_matches_reference_without_callback_growth() {
    let mut actual = FxBusState::Delay {
        buf: vec![0.0; DelayCache::new(11.75, 44_100).min_len],
        idx: 0,
        cache: DelayCache::new(3.25, 44_100),
    };
    let mut expected = FxBusState::Delay {
        buf: vec![0.0; DelayCache::new(11.75, 44_100).min_len],
        idx: 0,
        cache: DelayCache::new(3.25, 44_100),
    };

    let mut current = f64::from(3.25_f32 / 1000.0 * 44_100.0);
    for frame in 0..2048 {
        let time_ms = if frame < 700 {
            3.25
        } else if frame < 1400 {
            11.75
        } else {
            4.5
        };
        let input = ((frame as f32) * 0.023).sin() * 0.5;
        let actual_out = process_delay(&mut actual, input, time_ms, 0.35, 0.6, 44_100);
        let expected_out = reference_process_delay(
            &mut expected,
            &mut current,
            input,
            time_ms,
            (0.35, 0.6),
            44_100,
        );
        assert_eq!(
            actual_out.to_bits(),
            expected_out.to_bits(),
            "sample {frame}"
        );
        assert_delay_state_eq(&actual, &expected, frame);
    }
}

#[test]
fn prepared_mod_delay_matches_reference_without_callback_growth() {
    let maximum = ModDelayParams {
        rate_hz: 0.7,
        depth_ms: 12.0,
        base_ms: 18.0,
        feedback: 0.2,
        mix: 0.45,
    };
    let mut actual = FxBusState::ModDelay {
        buf: vec![0.0; ModDelayCache::new(&maximum, 44_100).min_len],
        idx: 0,
        phase: 0.0,
        cache: ModDelayCache::new(
            &ModDelayParams {
                rate_hz: 0.7,
                depth_ms: 4.0,
                base_ms: 8.0,
                feedback: 0.2,
                mix: 0.45,
            },
            44_100,
        ),
    };
    let mut expected = FxBusState::ModDelay {
        buf: vec![0.0; ModDelayCache::new(&maximum, 44_100).min_len],
        idx: 0,
        phase: 0.0,
        cache: ModDelayCache::new(
            &ModDelayParams {
                rate_hz: 0.7,
                depth_ms: 4.0,
                base_ms: 8.0,
                feedback: 0.2,
                mix: 0.45,
            },
            44_100,
        ),
    };

    for frame in 0..2048 {
        let (base_ms, depth_ms) = if frame < 700 {
            (8.0, 4.0)
        } else if frame < 1400 {
            (18.0, 12.0)
        } else {
            (6.0, 2.0)
        };
        let params = ModDelayParams {
            rate_hz: 0.7,
            depth_ms,
            base_ms,
            feedback: 0.2,
            mix: 0.45,
        };
        let input = ((frame as f32) * 0.017).sin() * 0.4 + ((frame as f32) * 0.031).cos() * 0.1;
        let actual_out = process_mod_delay(&mut actual, input, params, 44_100);
        let expected_out = reference_process_mod_delay(&mut expected, input, params, 44_100);
        assert_eq!(
            actual_out.to_bits(),
            expected_out.to_bits(),
            "sample {frame}"
        );
        assert_mod_delay_state_eq(&actual, &expected, frame);
    }
}

#[test]
fn delay_caches_refresh_across_param_and_sample_rate_changes() {
    let maximum_delay = DelayCache::new(8.0, 48_000);
    let mut delay = FxBusState::Delay {
        buf: vec![0.0; maximum_delay.min_len],
        idx: 0,
        cache: DelayCache::new(2.0, 44_100),
    };
    let maximum_mod_delay = ModDelayParams {
        rate_hz: 0.9,
        depth_ms: 12.0,
        base_ms: 18.0,
        feedback: 0.1,
        mix: 0.5,
    };
    let mut mod_delay = FxBusState::ModDelay {
        buf: vec![0.0; ModDelayCache::new(&maximum_mod_delay, 48_000).min_len],
        idx: 0,
        phase: 0.0,
        cache: ModDelayCache::new(
            &ModDelayParams {
                rate_hz: 0.3,
                depth_ms: 2.0,
                base_ms: 4.0,
                feedback: 0.1,
                mix: 0.5,
            },
            44_100,
        ),
    };
    let first_mod_params = ModDelayParams {
        rate_hz: 0.3,
        depth_ms: 2.0,
        base_ms: 4.0,
        feedback: 0.1,
        mix: 0.5,
    };
    let ((delay_outputs, mod_delay_outputs), allocations, deallocations) =
        crate::synth::test_allocator::count_allocations_and_deallocations(|| {
            let first_delay = process_delay(&mut delay, 0.8, 2.0, 0.2, 0.5, 44_100);
            assert_delay_cache(&delay, 2.0, 44_100);
            let refreshed_delay = process_delay(&mut delay, 0.0, 8.0, 0.2, 0.5, 48_000);
            assert_delay_cache(&delay, 8.0, 48_000);

            let first_mod_delay = process_mod_delay(&mut mod_delay, 0.6, first_mod_params, 44_100);
            assert_mod_delay_cache(&mod_delay, &first_mod_params, 44_100);
            let refreshed_mod_delay =
                process_mod_delay(&mut mod_delay, 0.2, maximum_mod_delay, 48_000);
            assert_mod_delay_cache(&mod_delay, &maximum_mod_delay, 48_000);
            (
                (first_delay, refreshed_delay),
                (first_mod_delay, refreshed_mod_delay),
            )
        });
    assert_eq!((allocations, deallocations), (0, 0));
    assert!(delay_outputs.0 > delay_outputs.1);
    assert!(mod_delay_outputs.0 > mod_delay_outputs.1);
}

#[test]
fn plain_delay_feedback_stays_bounded_like_the_mod_delay() {
    let cache = DelayCache::new(5.0, 44_100);
    let mut state = FxBusState::Delay {
        buf: vec![0.0; cache.min_len],
        idx: 0,
        cache,
    };
    for _ in 0..44_100 {
        process_delay(&mut state, 1.0, 5.0, 0.98, 0.5, 44_100);
    }
    let FxBusState::Delay { buf, .. } = &state else {
        unreachable!();
    };
    let peak = buf
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    assert_eq!(peak, 2.0);
}

#[test]
fn silencing_a_delay_leaves_no_old_sample_readable() {
    let cache = DelayCache::new(20.0, 44_100);
    let mut state = FxBusState::Delay {
        buf: vec![0.0; cache.min_len],
        idx: 0,
        cache,
    };
    for _ in 0..4_000 {
        process_delay(&mut state, 1.0, 20.0, 0.9, 1.0, 44_100);
    }
    if let FxBusState::Delay { buf, .. } = &mut state {
        buf[0] = f32::NAN;
    }
    state.silence();
    for frame in 0..4_000 {
        let out = process_delay(&mut state, 0.0, 20.0, 0.9, 1.0, 44_100);
        assert!(out.is_finite() && out == 0.0, "frame {frame}: {out}");
    }
}

fn assert_delay_cache(state: &FxBusState, time_ms: f32, sample_rate: u32) {
    let FxBusState::Delay { cache, .. } = state else {
        panic!("delay state mismatch")
    };
    let expected = DelayCache::new(time_ms, sample_rate);
    assert_eq!(cache.time_ms.to_bits(), expected.time_ms.to_bits());
    assert_eq!(cache.sample_rate, expected.sample_rate);
    assert_eq!(
        cache.delay_samples.to_bits(),
        expected.delay_samples.to_bits()
    );
    assert_eq!(cache.min_len, expected.min_len);
}

fn assert_mod_delay_cache(state: &FxBusState, params: &ModDelayParams, sample_rate: u32) {
    let FxBusState::ModDelay { cache, .. } = state else {
        panic!("mod-delay state mismatch")
    };
    let expected = ModDelayCache::new(params, sample_rate);
    assert_eq!(cache.rate_hz.to_bits(), expected.rate_hz.to_bits());
    assert_eq!(cache.base_ms.to_bits(), expected.base_ms.to_bits());
    assert_eq!(cache.depth_ms.to_bits(), expected.depth_ms.to_bits());
    assert_eq!(cache.sample_rate, expected.sample_rate);
    assert_eq!(cache.min_len, expected.min_len);
    assert_eq!(cache.phase_inc.to_bits(), expected.phase_inc.to_bits());
}

/// The delay as it grew its line in the callback, with its 50 ms one-pole Time glide.
fn reference_process_delay(
    state: &mut FxBusState,
    current: &mut f64,
    input: f32,
    time_ms: f32,
    (feedback, mix): (f32, f32),
    sample_rate: u32,
) -> f32 {
    let delay_samples = (time_ms / 1000.0) * sample_rate as f32;
    let desired_len = delay_samples.ceil() as usize + 1;
    let FxBusState::Delay { buf, idx, .. } = state else {
        *state = FxBusState::Delay {
            buf: vec![0.0; desired_len.max(2)],
            idx: 0,
            cache: DelayCache::new(time_ms, sample_rate),
        };
        return input;
    };
    if buf.len() < desired_len.max(2) {
        buf.resize(desired_len.max(2), 0.0);
    }
    let target = f64::from(delay_samples.min((buf.len() - 1) as f32));
    let diff = target - *current;
    let next = *current + diff * (1.0 / f64::from(50.0 * sample_rate as f32 / 1000.0));
    *current = if diff.abs() < 0.05 || next == *current {
        target
    } else {
        next
    };
    let delayed = reference_read_delay(buf, *idx, *current as f32);
    buf[*idx] = (input + delayed * feedback).clamp(-2.0, 2.0);
    *idx = (*idx + 1) % buf.len();
    (input * (1.0 - mix) + delayed * mix).clamp(-1.5, 1.5)
}

fn reference_process_mod_delay(
    state: &mut FxBusState,
    input: f32,
    params: ModDelayParams,
    sample_rate: u32,
) -> f32 {
    let FxBusState::ModDelay {
        buf, idx, phase, ..
    } = state
    else {
        *state = FxBusState::ModDelay {
            buf: vec![0.0; ((sample_rate as f32) * 0.08) as usize],
            idx: 0,
            phase: 0.0,
            cache: ModDelayCache::new(&params, sample_rate),
        };
        return input;
    };
    let need =
        (((params.base_ms + params.depth_ms + 5.0) / 1000.0) * sample_rate as f32).ceil() as usize;
    if buf.len() < need.max(2) {
        buf.resize(need.max(2), 0.0);
    }
    let delay_ms = (params.base_ms
        + params.depth_ms * (crate::sine::sin_radians(*phase) + 1.0) * 0.5)
        .clamp(0.1, 100.0);
    let delayed = reference_read_delay(buf, *idx, delay_ms * sample_rate as f32 / 1000.0);
    buf[*idx] = (input + delayed * params.feedback).clamp(-2.0, 2.0);
    *idx = (*idx + 1) % buf.len();
    *phase = wrap_phase(*phase + 2.0 * PI * params.rate_hz / sample_rate as f32);
    (input * (1.0 - params.mix) + delayed * params.mix).clamp(-1.5, 1.5)
}

fn reference_read_delay(buf: &[f32], write_idx: usize, delay_samples: f32) -> f32 {
    let whole = delay_samples.floor() as usize;
    let back = delay_samples - delay_samples.floor();
    let len = buf.len();
    let newer = (write_idx + len * 2 - whole) % len;
    let older = (newer + len - 1) % len;
    buf[newer] * (1.0 - back) + buf[older] * back
}

fn assert_delay_state_eq(actual: &FxBusState, expected: &FxBusState, frame: usize) {
    let FxBusState::Delay {
        buf: actual_buf,
        idx: actual_idx,
        ..
    } = actual
    else {
        panic!("actual state mismatch")
    };
    let FxBusState::Delay {
        buf: expected_buf,
        idx: expected_idx,
        ..
    } = expected
    else {
        panic!("expected state mismatch")
    };
    assert_eq!(actual_idx, expected_idx, "idx {frame}");
    assert_eq!(actual_buf.len(), expected_buf.len(), "len {frame}");
    for (idx, (actual, expected)) in actual_buf.iter().zip(expected_buf).enumerate() {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "buf {idx} sample {frame}"
        );
    }
}

fn assert_mod_delay_state_eq(actual: &FxBusState, expected: &FxBusState, frame: usize) {
    let FxBusState::ModDelay {
        buf: actual_buf,
        idx: actual_idx,
        phase: actual_phase,
        ..
    } = actual
    else {
        panic!("actual state mismatch")
    };
    let FxBusState::ModDelay {
        buf: expected_buf,
        idx: expected_idx,
        phase: expected_phase,
        ..
    } = expected
    else {
        panic!("expected state mismatch")
    };
    assert_eq!(actual_idx, expected_idx, "idx {frame}");
    assert_eq!(
        actual_phase.to_bits(),
        expected_phase.to_bits(),
        "phase {frame}"
    );
    assert_eq!(actual_buf.len(), expected_buf.len(), "len {frame}");
    for (idx, (actual, expected)) in actual_buf.iter().zip(expected_buf).enumerate() {
        assert_eq!(
            actual.to_bits(),
            expected.to_bits(),
            "buf {idx} sample {frame}"
        );
    }
}
