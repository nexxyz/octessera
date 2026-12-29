use super::bend_strip::{bend_events, position, strip_runner};
use super::*;
use realtime_engine::synth::{bend_position, BEND_MSB, MIRROR_BEND_MSB};
use std::time::{Duration, Instant};

const TICK_MS: u64 = 8;

fn midi_strip_runner() -> NativeRunner {
    let mut runner = strip_runner();
    runner.test_set_midi_enabled(true);
    runner.instruments[0].kind = InstrumentType::Midi;
    runner.instruments[0].midi_enabled = true;
    runner.instruments[0].midi_channel = 3;
    runner.rebuild_menu();
    runner
}

fn set_glide(runner: &mut NativeRunner, ms: i32) {
    runner
        .menu
        .set_number_value_for_key("play.transpose.bendGlideMs", ms);
    runner
        .apply_or_schedule_menu_key("play.transpose.bendGlideMs")
        .unwrap();
    assert_eq!(runner.played_bends.glide_ms, ms as u16);
}

/// The 14-bit pitch bends a MIDI Inst. slot sent.
fn midi_bends(messages: &[RunnerMessage]) -> Vec<u16> {
    let mut msb = None;
    let mut bends = Vec::new();
    for message in messages {
        let RunnerMessage::MidiEvents { events } = message else {
            continue;
        };
        for event in events {
            if let MusicalEvent::Cc {
                controller, value, ..
            } = event
            {
                if *controller == BEND_MSB {
                    msb = Some(u16::from(*value));
                } else if let Some(msb) = msb.take() {
                    bends.push(msb << 7 | u16::from(*value));
                }
            }
        }
    }
    bends
}

/// The Send MIDI All copies of an internal slot's bend.
fn mirrors(messages: &[RunnerMessage]) -> Vec<u8> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(events),
            _ => None,
        })
        .flatten()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                controller, value, ..
            } if *controller == MIRROR_BEND_MSB => Some(*value),
            _ => None,
        })
        .collect()
}

/// Presses or releases strip column 7 at `now`, so nothing a test measures depends on the real clock.
fn move_strip(runner: &mut NativeRunner, press: bool, now: Instant) {
    if press {
        runner.press_bend_strip(7, now);
    } else {
        runner.release_bend_strip(7, now);
    }
}

/// Presses or releases strip column 7, then ticks the host every 8 ms for `ms`: what `sent` makes
/// of each batch of messages, the first batch being the press itself.
fn run_strip<T>(
    runner: &mut NativeRunner,
    press: bool,
    ms: u64,
    sent: impl Fn(&[RunnerMessage]) -> Vec<T>,
) -> Vec<(u64, T)> {
    let start = Instant::now();
    move_strip(runner, press, start);
    let messages = runner.messages_without_snapshot().unwrap();
    let mut out: Vec<_> = sent(&messages).into_iter().map(|item| (0, item)).collect();
    for at in (TICK_MS..=ms).step_by(TICK_MS as usize) {
        runner
            .advance_xy_smoothing_at(start + Duration::from_millis(at))
            .unwrap();
        let messages = runner.messages_without_snapshot().unwrap();
        out.extend(sent(&messages).into_iter().map(|item| (at, item)));
    }
    out
}

#[test]
fn bend_glide_defaults_to_80_in_and_150_out_and_400_gives_400_in_and_750_out() {
    let mut runner = strip_runner();
    assert_eq!(runner.played_bends.glide_ms, 80);
    for (glide, ms_in, ms_out) in [
        (None, 80, 150),
        (Some(400), 400, 750),
        (Some(1000), 1000, 1875),
    ] {
        if let Some(glide) = glide {
            set_glide(&mut runner, glide);
        }
        for (press, expected) in [(true, ms_in), (false, ms_out)] {
            let now = Instant::now();
            move_strip(&mut runner, press, now);
            let deadline = runner.next_xy_glide_deadline().unwrap();
            assert_eq!(
                deadline - now,
                Duration::from_millis(expected),
                "press {press}"
            );
        }
    }
}

#[test]
fn bend_glide_0_makes_the_strip_instant_both_ways() {
    let mut runner = strip_runner();
    runner.instruments[0].bend_range = 12;
    set_glide(&mut runner, 0);
    let pressed = device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
    assert_eq!(position(&bend_events(&pressed)), Some(bend_position(12.0)));
    assert!(runner.next_xy_glide_deadline().is_none());
    let released = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 7, "y": 7 }),
    );
    assert_eq!(position(&bend_events(&released)), Some(8192));
    assert!(runner.next_xy_glide_deadline().is_none());
}

#[test]
fn a_midi_inst_slot_ramps_over_the_glide_with_as_many_steps_a_second_at_any_length() {
    let mut steps_per_second = Vec::new();
    for (glide, spring) in [(80, 150), (400, 750)] {
        let mut runner = midi_strip_runner();
        set_glide(&mut runner, glide);
        let up = run_strip(&mut runner, true, glide as u64 + 100, midi_bends);
        let reached = up
            .iter()
            .find(|(_, bend)| *bend == 16383)
            .map(|(at, _)| *at);
        assert!(
            reached.is_some_and(|at| at.abs_diff(glide as u64) <= 2 * TICK_MS),
            "the ramp in ends near {glide} ms, not {reached:?}"
        );
        assert!(up.windows(2).all(|pair| pair[0].1 <= pair[1].1));
        let ramp = up
            .iter()
            .filter(|(at, bend)| *at <= glide as u64 && *bend < 16383)
            .count();
        steps_per_second.push(ramp as f64 * 1000.0 / glide as f64);

        let down = run_strip(&mut runner, false, spring + 100, midi_bends);
        let back = down
            .iter()
            .find(|(_, bend)| *bend == 8192)
            .map(|(at, _)| *at);
        assert!(
            back.is_some_and(|at| at.abs_diff(spring) <= 2 * TICK_MS),
            "the ramp out ends near {spring} ms, not {back:?}"
        );
        assert!(down.windows(2).all(|pair| pair[0].1 >= pair[1].1));
    }
    assert!(
        (steps_per_second[0] - steps_per_second[1]).abs() < 25.0,
        "a long glide is not coarser: {steps_per_second:?}"
    );
    assert!(steps_per_second[1] > 80.0, "{steps_per_second:?}");
}

#[test]
fn a_midi_inst_slot_at_bend_glide_0_sends_one_bend_in_and_one_center_out() {
    let mut runner = midi_strip_runner();
    set_glide(&mut runner, 0);
    let up = run_strip(&mut runner, true, 100, midi_bends);
    assert_eq!(
        up.into_iter().map(|(_, bend)| bend).collect::<Vec<_>>(),
        [16383]
    );
    let down = run_strip(&mut runner, false, 100, midi_bends);
    assert_eq!(
        down.into_iter().map(|(_, bend)| bend).collect::<Vec<_>>(),
        [8192]
    );
}

#[test]
fn the_send_midi_all_copy_of_an_internal_bend_follows_the_glide() {
    for glide in [0, 80, 400] {
        let mut runner = strip_runner();
        runner.test_set_midi_enabled(true);
        runner.midi.send_instruments =
            crate::native_runner::midi_settings::MidiSendInstruments::All;
        runner.instruments[0].bend_range = 12;
        set_glide(&mut runner, glide);
        let up = run_strip(&mut runner, true, glide as u64 + 100, mirrors);
        let down = run_strip(&mut runner, false, glide as u64 * 2 + 100, mirrors);
        if glide == 0 {
            assert_eq!(up.len(), 1, "{up:?}");
            assert_eq!(down.len(), 1, "{down:?}");
            assert_eq!((up[0].1, down[0].1), (127, 64));
            continue;
        }
        let spring = (glide as u64 * 15).div_ceil(8);
        let last_up = up.last().unwrap().0;
        assert!(last_up.abs_diff(glide as u64) <= 2 * TICK_MS, "{last_up}");
        let last_down = down.last().unwrap().0;
        assert!(last_down.abs_diff(spring) <= 2 * TICK_MS, "{last_down}");
        assert!(
            up.len() as u64 >= glide as u64 / (2 * TICK_MS),
            "one copy a tick, not a few jumps: {}",
            up.len()
        );
    }
}

#[test]
fn bend_glide_is_saved_with_the_patch_loads_at_80_from_an_older_store_and_stays_in_range() {
    let mut runner = strip_runner();
    set_glide(&mut runner, 400);
    let mut payload = runner.config_payload();
    assert_eq!(payload["runtimeConfig"]["bendGlideMs"], 400);
    assert_eq!(
        runner.patch_payload().unwrap()["runtimeConfig"]["bendGlideMs"],
        400
    );

    payload["runtimeConfig"]
        .as_object_mut()
        .unwrap()
        .remove("bendGlideMs");
    let old = crate::native_runner::added_config_keys::with_added_keys(&payload);
    assert_eq!(old["runtimeConfig"]["bendGlideMs"], 80);
    runner.apply_config_payload(old).unwrap();
    assert_eq!(runner.played_bends.glide_ms, 80);

    for bad in [json!(1001), json!(-1), json!("80")] {
        let mut payload = runner.config_payload();
        payload["runtimeConfig"]["bendGlideMs"] = bad;
        assert!(runner.apply_config_payload(payload).is_err());
    }
}

#[test]
fn the_transpose_row_opens_its_group_and_bend_glide_edits_from_the_device() {
    let mut runner = strip_runner();
    runner.active_play_mode = ActivePlayMode::None;
    super::in_place_menu_actions::press_key(&mut runner, "play.page.transpose");
    assert_eq!(
        runner.menu.current_key(),
        Some("play.transpose.bendGlideMs")
    );
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::Transpose)
    );
    super::audio_restart_persistence::enter_edit(&mut runner, "play.transpose.bendGlideMs");
    super::audio_restart_persistence::turn(&mut runner, 5);
    assert_eq!(runner.played_bends.glide_ms, 125);
    super::audio_restart_persistence::press(&mut runner);
    super::audio_restart_persistence::back(&mut runner);
    assert_eq!(runner.menu.state.stack, vec![3]);
    assert_eq!(runner.menu.current_key(), Some("play.page.transpose"));
}

#[test]
fn bend_glide_is_offered_by_the_xy_and_cc_in_target_pickers() {
    let mut runner = strip_runner();
    runner.test_set_midi_enabled(true);
    super::in_place_menu_actions::press_key(&mut runner, "xy:x.play.transpose.bendGlideMs");
    assert_eq!(
        runner
            .xy
            .x_binding
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("play.transpose.bendGlideMs")
    );
    let mut runner = strip_runner();
    runner.test_set_midi_enabled(true);
    super::in_place_menu_actions::press_key(
        &mut runner,
        "midiCc.0.target.play.transpose.bendGlideMs",
    );
    assert_eq!(
        runner.midi_cc_mappings[0]
            .target
            .as_ref()
            .map(|binding| binding.key.as_str()),
        Some("play.transpose.bendGlideMs")
    );
}
