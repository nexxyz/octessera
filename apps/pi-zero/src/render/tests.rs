use super::*;
use std::time::{Duration, Instant};

#[test]
fn glyphs_cover_common_menu_sample_and_help_text() {
    for ch in "Voice FX/Aux sample_1 (empty) Swing % Help=Sh+Fn/Enter 1!Map ▶■●".chars() {
        if ch != ' ' {
            assert_ne!(glyph_rows(ch), [0; 7], "missing glyph {ch}");
        }
    }
}

#[test]
fn sleeping_leds_are_deterministic_sparse_and_brightness_bounded() {
    let start = Instant::now();
    let mut first = SleepLedAnimation::with_seed(42);
    let mut second = SleepLedAnimation::with_seed(42);
    first.enter(start, 0.5, 0.5);
    second.enter(start, 0.5, 0.5);

    let first_frame = first.frames_at(start + Duration::from_secs(1));
    let second_frame = second.frames_at(start + Duration::from_secs(1));
    assert_eq!(first_frame.grid, second_frame.grid);
    assert_eq!(first_frame.keys, second_frame.keys);
    assert!(
        first_frame
            .grid
            .iter()
            .filter(|color| **color != [0; 3])
            .count()
            <= 4
    );
    assert!(
        first_frame
            .keys
            .iter()
            .filter(|color| **color != [0; 3])
            .count()
            <= 1
    );

    let maximum = scale([u8::MAX; 3], sleep_dim_brightness(0.5));
    for color in first_frame.grid.into_iter().chain(first_frame.keys) {
        assert!(color
            .iter()
            .zip(maximum)
            .all(|(value, limit)| *value <= limit));
    }

    let mut blackout = SleepLedAnimation::with_seed(42);
    blackout.enter(start, 0.0, 0.0);
    let blackout_frame = blackout.frames_at(start + Duration::from_secs(1));
    assert!(blackout_frame.grid.iter().all(|color| *color == [0; 3]));
    assert!(blackout_frame.keys.iter().all(|color| *color == [0; 3]));
}

#[test]
fn repeated_sleep_entries_do_not_restart_the_animation() {
    let start = Instant::now();
    let first_time = start + Duration::from_secs(1);
    let second_time = start + Duration::from_millis(1_200);

    let mut repeated = SleepLedAnimation::with_seed(7);
    repeated.enter(start, 1.0, 1.0);
    let _ = repeated.frames_at(first_time);
    repeated.enter(first_time, 1.0, 1.0);
    let repeated_frame = repeated.frames_at(second_time);

    let mut uninterrupted = SleepLedAnimation::with_seed(7);
    uninterrupted.enter(start, 1.0, 1.0);
    let _ = uninterrupted.frames_at(first_time);
    let uninterrupted_frame = uninterrupted.frames_at(second_time);

    assert_eq!(repeated_frame.grid, uninterrupted_frame.grid);
    assert_eq!(repeated_frame.keys, uninterrupted_frame.keys);
}

#[test]
fn waking_clears_sleep_animation_and_output_cache() {
    let mut cache = HardwareRenderCache {
        led_frame: Some([[1; 3]; 64]),
        neokey_colors: Some([[2; 3]; 4]),
        ..Default::default()
    };
    cache.sleep_leds.enter(Instant::now(), 1.0, 1.0);

    cache.clear_sleep_animation();

    assert!(!cache.sleep_leds.active());
    assert!(cache.led_frame.is_none());
    assert!(cache.neokey_colors.is_none());
}

#[test]
fn sleeping_animation_has_nonzero_rise_fall_expiry_and_tick_deadlines() {
    let start = Instant::now();
    let mut animation = SleepLedAnimation::with_seed(9);
    assert!(animation.enter(start, 1.0, 1.0));
    let entry = animation.frames_at(start);
    assert!(entry.grid.iter().all(|color| *color == [0; 3]));
    let first_key = animation.key_pulse_windows()[0];
    let next_tick = animation.next_deadline().unwrap();
    assert_eq!(next_tick, start + Duration::from_millis(100));
    assert!(animation
        .frames_if_due(start + Duration::from_millis(50))
        .is_none());

    let key = first_key.0;
    let rise = animation.frames_at(first_key.1 + first_key.2.duration_since(first_key.1) / 4);
    let peak = animation.frames_at(first_key.1 + first_key.2.duration_since(first_key.1) / 2);
    let fall = animation.frames_at(first_key.1 + first_key.2.duration_since(first_key.1) * 3 / 4);
    assert!(rise.keys[key].iter().any(|value| *value != 0));
    assert!(peak.keys[key].iter().any(|value| *value != 0));
    assert!(fall.keys[key].iter().any(|value| *value != 0));
    let level = |color: [u8; 3]| u16::from(color[0]) + u16::from(color[1]) + u16::from(color[2]);
    assert!(level(peak.keys[key]) > level(rise.keys[key]));
    assert!(level(peak.keys[key]) > level(fall.keys[key]));

    let expired = animation.frames_at(first_key.2);
    assert_eq!(expired.keys[key], [0; 3]);
}

#[test]
fn sleeping_stars_stay_few_slow_and_spaced_over_ten_minutes() {
    let start = Instant::now();
    let end = start + Duration::from_secs(600);
    let mut animation = SleepLedAnimation::with_seed(11);
    animation.enter(start, 0.25, 0.35);
    let mut grid_windows = std::collections::BTreeSet::new();
    let mut key_windows = std::collections::BTreeSet::new();
    let mut now = start;
    let mut most_grid_stars = 0;
    let mut grid_star_time = Duration::ZERO;
    while now < end {
        let frames = animation.frames_at(now);
        let lit = |colors: &[[u8; 3]]| colors.iter().filter(|color| **color != [0; 3]).count();
        assert!(lit(&frames.grid) <= 3);
        assert!(lit(&frames.keys) <= 1);
        grid_windows.extend(animation.grid_pulse_windows());
        key_windows.extend(animation.key_pulse_windows());
        let grid_stars = animation.grid_pulse_windows().len();
        assert!(grid_stars <= 3);
        most_grid_stars = most_grid_stars.max(grid_stars);
        let deadline = animation.next_deadline().unwrap();
        assert!(deadline > now && deadline <= now + Duration::from_secs(2));
        grid_star_time += deadline.duration_since(now) * grid_stars as u32;
        now = deadline;
    }
    assert_eq!(most_grid_stars, 3);
    let mean_grid_stars = grid_star_time.as_secs_f32() / 600.0;
    assert!(
        (1.6..=2.5).contains(&mean_grid_stars),
        "mean {mean_grid_stars}"
    );

    for (_, started, ended) in grid_windows.iter().chain(&key_windows) {
        let length = ended.duration_since(*started);
        assert!((Duration::from_secs(2)..=Duration::from_secs(4)).contains(&length));
    }
    let starts = |windows: &std::collections::BTreeSet<(usize, Instant, Instant)>| {
        let mut starts = windows.iter().map(|window| window.1).collect::<Vec<_>>();
        starts.sort();
        starts
    };
    let grid_starts = starts(&grid_windows);
    assert!(grid_starts
        .windows(2)
        .all(|pair| pair[1].duration_since(pair[0]) >= Duration::from_millis(750)));
    assert!((300..=480).contains(&grid_starts.len()));
    let key_starts = starts(&key_windows);
    assert!(key_starts
        .windows(2)
        .all(|pair| pair[1].duration_since(pair[0]) >= Duration::from_millis(2_500)));
    assert!((90..=170).contains(&key_starts.len()));
}

#[test]
fn sleeping_star_fades_in_and_out_two_steps_per_tick_at_most_with_a_slow_start() {
    let mut shortest = Duration::MAX;
    for seed in 1..=200 {
        let start = Instant::now();
        let mut animation = SleepLedAnimation::with_seed(seed);
        animation.enter(start, 0.25, 0.25);
        let _ = animation.frames_at(start);
        let (key, started, ended) = animation.key_pulse_windows()[0];
        shortest = shortest.min(ended.duration_since(started));
        let ticks = ended.duration_since(started).as_millis() / 100;
        let levels = (0..=ticks as u32)
            .map(|tick| {
                let frame = animation.frames_at(started + Duration::from_millis(100) * tick);
                frame.keys[key].into_iter().max().unwrap()
            })
            .collect::<Vec<_>>();

        let peak_at = levels.len() / 2;
        let peak = levels[peak_at];
        assert!(peak > 0 && peak <= scale([255; 3], sleep_dim_brightness(0.25))[0]);
        assert!(levels[..=peak_at].windows(2).all(|pair| pair[0] <= pair[1]));
        assert!(levels[peak_at..].windows(2).all(|pair| pair[0] >= pair[1]));
        assert!(levels.windows(2).all(|pair| pair[0].abs_diff(pair[1]) <= 2));
        let first_lit = levels.iter().position(|level| *level != 0).unwrap();
        assert!(
            first_lit * 100 >= levels.len() * 6,
            "seed {seed}: first lit at tick {first_lit}"
        );
    }
    assert!(
        shortest <= Duration::from_millis(2_100),
        "shortest {shortest:?}"
    );
}

#[cfg(board_host)]
mod hardware_render_tests {
    use super::*;
    use crate::render_loop::test_scenes::test_scene;
    use platform_core::palette;
    use playback_runtime::oled_frame::OledPresentationMetrics;
    use std::sync::mpsc;

    fn presentation(off: bool) -> LatestPresentation {
        let mut hardware =
            test_scene().into_hardware_presentation(OledPresentationMetrics::default(), None);
        hardware.leds.grid.rgb = palette::YELLOW.repeat(64);
        hardware.leds.brightness = 50;
        hardware.leds.off = off;
        hardware.neo_key.colors = [
            palette::MAGENTA,
            palette::MAGENTA,
            dim(palette::GRAY, 3),
            dim(palette::GRAY, 3),
        ];
        hardware.neo_key.brightness = 100;
        let pixels = playback_runtime::oled_frame::render_oled_frame(&hardware.oled);
        LatestPresentation {
            hardware: Box::new(hardware),
            oled: OledFramePublication::test_native(1, pixels),
            completion: None,
        }
    }

    fn fake_targets() -> (
        HardwareRenderTargets,
        mpsc::Receiver<crate::seesaw_io::SeesawCommand>,
    ) {
        let (seesaw_tx, seesaw_rx) = mpsc::channel();
        let targets = HardwareRenderTargets {
            oled: crate::render::test_oled_output::fake_oled_output(),
            seesaw_tx,
            oled_handoff: None,
            hdmi: hdmi::HdmiFramebuffer::new(),
        };
        (targets, seesaw_rx)
    }

    #[test]
    fn hdmi_failure_does_not_block_oled_publication() {
        let (mut targets, _seesaw_rx) = fake_targets();
        let mut cache = HardwareRenderCache::default();
        let mut live = presentation(false);
        live.hardware.hdmi.mode = playback_runtime::NativeHdmiMode::LiveGrid;
        let now = Instant::now();

        let _ = live.render_oled_leds(&mut targets, &mut cache, now);
        let _ = live.render_hdmi(&mut targets, &mut cache, now);

        assert_eq!(cache.oled_render_count(), 1);
        assert_eq!(cache.hdmi_signature, 0);
    }

    #[test]
    fn sleeping_animation_emits_at_entry_and_deadlines_only() {
        let (mut targets, command_rx) = fake_targets();
        let sleeping = presentation(true);
        let mut cache = HardwareRenderCache::default();
        let now = Instant::now();

        let deadline = sleeping.render_leds(&mut targets, &mut cache, now).unwrap();
        assert_eq!(command_rx.try_iter().count(), 2);

        let repeated_deadline = sleeping.render_leds(&mut targets, &mut cache, now).unwrap();
        assert_eq!(repeated_deadline, deadline);
        assert_eq!(command_rx.try_iter().count(), 0);

        let mut deadline = deadline;
        let mut emitted = 0;
        while emitted == 0 && deadline < now + Duration::from_secs(4) {
            let early = cache.render_sleep_tick(&mut targets, deadline - Duration::from_millis(1));
            assert_eq!(early, Some(deadline));
            assert_eq!(command_rx.try_iter().count(), 0);
            deadline = cache.render_sleep_tick(&mut targets, deadline).unwrap();
            emitted = command_rx.try_iter().count();
        }
        assert!(emitted > 0);
    }

    #[test]
    fn sleeping_animation_restores_once_on_wake_and_stays_cached_awake() {
        let (mut targets, command_rx) = fake_targets();
        let sleeping = presentation(true);
        let awake = presentation(false);
        let mut cache = HardwareRenderCache::default();
        let now = Instant::now();

        sleeping.render_leds(&mut targets, &mut cache, now);
        let _ = command_rx.try_iter().count();
        awake.render_leds(&mut targets, &mut cache, now);
        let wake_commands = command_rx.try_iter().collect::<Vec<_>>();
        assert_eq!(wake_commands.len(), 2);
        let expected_grid = native_leds::native_grid_frame(&awake.hardware.leds);
        let expected_keys = native_leds::native_control_colors(&awake.hardware.neo_key, false);
        assert!(wake_commands.iter().any(|command| matches!(
            command,
            crate::seesaw_io::SeesawCommand::GridFrame(frame) if *frame == expected_grid
        )));
        assert!(wake_commands.iter().any(|command| matches!(
            command,
            crate::seesaw_io::SeesawCommand::NeoKeyColors(colors) if *colors == expected_keys
        )));

        awake.render_leds(&mut targets, &mut cache, now);
        assert_eq!(command_rx.try_iter().count(), 0);
    }
}
