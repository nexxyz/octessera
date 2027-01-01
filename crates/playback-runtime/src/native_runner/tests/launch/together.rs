//! Presses that wait: taken back, replaced, for every layer, and through Stop, Pause, an external clock
//! and a changed Launch At.

use super::*;

#[test]
fn a_second_press_from_any_control_takes_a_waiting_one_back() {
    for action in LaunchAction::ALL {
        let mut runner = playing();
        press_key(
            &mut runner,
            &format!("aux1.click.launch.{}.0", action.wire_name()),
        );
        run_to(&mut runner, 50);
        put_off_time(&mut runner, SCAN);
        let clocks = runner.transport.layer_clocks;
        tap(&mut runner, action, SCAN);
        assert!(runner.launch_waits(action, SCAN));
        device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "aux1" }),
        );
        assert_eq!(toast(&runner), "L1 canceled", "{action:?}");
        assert_eq!(runner.play_live.waiting_presses, NOTHING);
        assert_eq!(runner.transport.layer_clocks, clocks, "{action:?}");
        run_to(&mut runner, 200);
        assert!(!paused(&runner, SCAN));
        assert!(!in_time(&runner, SCAN), "{action:?}");
    }
}

/// A part waits with one press, and the newest takes its place; one for the whole layer is the newest
/// for both parts, and leaves the other part's when it is for one.
#[test]
fn the_newest_press_for_a_part_is_the_one_that_waits() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    let waiting =
        |runner: &NativeRunner| LayerClock::ALL.map(|clock| runner.waiting_action(SCAN, clock));
    let (pause, restart, sync) = (PartAction::Pause, PartAction::Restart, PartAction::Sync);
    for (action, expected) in [
        (PauseLayer, [pause, pause]),
        (RestartLayer, [restart, restart]),
        (SyncScan, [restart, sync]),
        (PauseBehavior, [pause, sync]),
        (SyncBehavior, [sync, sync]),
        (RestartBehavior, [restart, sync]),
    ] {
        tap(&mut runner, action, SCAN);
        assert_eq!(waiting(&runner), expected.map(Some), "{action:?}");
    }
    tap(&mut runner, RestartBehavior, SCAN);
    assert_eq!(waiting(&runner), [None, Some(sync)]);
    tap_column(&mut runner, 6, SCAN);
    let turn = PartAction::Turn(ScanDirection::Reverse);
    assert_eq!(waiting(&runner), [None, Some(turn)]);
    tap_rate(&mut runner, 2, SCAN, true);
    assert_eq!(waiting(&runner), [None, Some(PartAction::Rate(6))]);
}

/// A tap while a part waits for a bar keeps its own moment, and the one that waits keeps its bar, also
/// when Launch At moves.
#[test]
fn a_press_keeps_the_launch_at_it_was_made_with() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    tap(&mut runner, PauseLayer, LOOPER);
    set_launch_at(&mut runner, Beat);
    tap(&mut runner, RestartLayer, SCAN);
    set_launch_at(&mut runner, Step);
    run_to(&mut runner, 71);
    assert!(waits(&runner, SCAN));
    run_to(&mut runner, 72);
    assert!(!waits(&runner, SCAN));
    run_to(&mut runner, 95);
    assert!(!paused(&runner, LOOPER));
    run_to(&mut runner, 96);
    assert!(paused(&runner, LOOPER));
}

/// While All is held a press acts on every layer the action applies to, and the pressed tile decides:
/// pause or go on, set or take back.
#[test]
fn all_goes_the_way_of_the_pressed_tile() {
    let mut runner = playing();
    set_launch_at(&mut runner, Beat);
    run_to(&mut runner, 10);
    tap(&mut runner, PauseLayer, LOOPER);
    run_to(&mut runner, 30);
    let paused = |runner: &NativeRunner| runner.transport.layer_clocks.map(|one| one.paused());
    assert!(paused(&runner)[LOOPER]);

    tap_with_all(&mut runner, PauseLayer, SCAN);
    assert_eq!(toast(&runner), "All wait for beat");
    run_to(&mut runner, 48);
    assert_eq!(toast(&runner), "4 layers paused");
    let all = std::array::from_fn(|layer| LAYERS.contains(&layer));
    assert_eq!(paused(&runner), all);

    tap_with_all(&mut runner, PauseLayer, PATTERN);
    tap_with_all(&mut runner, PauseLayer, WORLD);
    assert_eq!(toast(&runner), "All canceled");
    run_to(&mut runner, 72);
    assert_eq!(paused(&runner), all);

    tap_with_all(&mut runner, PauseLayer, PATTERN);
    run_to(&mut runner, 96);
    assert_eq!(paused(&runner), [false; GRID_HEIGHT]);
    tap_with_all(&mut runner, SyncLayer, WORLD);
    run_to(&mut runner, 120);
    assert!(LAYERS.into_iter().all(|layer| in_time(&runner, layer)));
    tap_with_all(&mut runner, RestartScan, SCAN);
    run_to(&mut runner, 144);
    for layer in LAYERS {
        assert_eq!(in_time(&runner, layer), layer != SCAN, "L{}", layer + 1);
    }
}

/// All acts only while its tile is down, and lets go when the page is left with it held.
#[test]
fn all_ends_with_its_tile_or_the_page() {
    let mut runner = playing();
    held(&mut runner, "button_fn", |runner| grid_tap(runner, 0, 5));
    let page = ActivePlayMode::Page(PlayMode::Launch);
    runner.active_play_mode = page;
    for leaves in [false, true] {
        device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 7 }));
        assert!(runner.play_live.launch_all);
        if leaves {
            back(&mut runner);
            assert_ne!(runner.active_play_mode, page);
        } else {
            device_input(
                &mut runner,
                json!({ "type": "grid_release", "x": 7, "y": 7 }),
            );
        }
        assert!(!runner.play_live.launch_all, "leaves {leaves}");
    }
}

#[test]
fn stopped_every_action_comes_at_once_and_a_pause_stays_over_play() {
    let mut runner = band();
    for action in LaunchAction::ALL {
        tap(&mut runner, action, SCAN);
        assert!(!waits(&runner, SCAN), "{action:?}");
    }
    assert_eq!(toast(&runner), "L1 scan in time");
    assert!(!paused(&runner, SCAN));
    tap(&mut runner, PauseLayer, SCAN);
    press_play(&mut runner);
    let heard = run_to(&mut runner, 100);
    assert!(notes_of(&heard, SCAN).is_empty());
    assert!(!notes_of(&heard, LOOPER).is_empty());

    tap(&mut runner, PauseLayer, SCAN);
    tap(&mut runner, RestartLayer, LOOPER);
    held(&mut runner, "button_shift", play_key);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    assert!(paused(&runner, SCAN));
    assert_eq!(runner.play_live.waiting_presses, NOTHING, "Stop drops them");
}

/// While the transport is paused a press comes at once, and one made before keeps waiting. What starts
/// over there plays its first step on its next step in the song.
#[test]
fn a_paused_transport_lets_a_press_act_at_once() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    tap(&mut runner, PauseLayer, LOOPER);
    play_key(&mut runner);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    tap(&mut runner, PauseLayer, SCAN);
    assert!(paused(&runner, SCAN) && !paused(&runner, LOOPER));
    tap(&mut runner, RestartScan, SCAN);
    assert_eq!(toast(&runner), "L1 scan restarted");
    play_key(&mut runner);
    let column = |runner: &NativeRunner| place(runner, SCAN).1[0] % GRID_WIDTH;
    internal_pulses(&mut runner, 1);
    assert_eq!(column(&runner), 0, "at once");
    assert_eq!(runner.next_step_pulse(SCAN, LayerClock::Line), 60);
    run_to(&mut runner, 60);
    assert_eq!(column(&runner), 0, "its first step");
    run_to(&mut runner, 72);
    assert_eq!(column(&runner), 1);
    run_to(&mut runner, 95);
    assert!(!paused(&runner, LOOPER));
    run_to(&mut runner, 96);
    assert!(paused(&runner, LOOPER));
}

fn external() -> NativeRunner {
    let mut runner = band();
    runner.transport.sync_source = SyncSource::External;
    runner.midi.respond_to_start_stop = true;
    runner.test_set_midi_enabled(true);
    runner
}

fn clocks(runner: &mut NativeRunner, count: u32) -> Vec<RunnerMessage> {
    (0..count)
        .flat_map(|_| {
            let clock = HostMessage::MidiRealtimeClock {
                pulses: 1,
                arrival: None,
            };
            runner.send(clock).unwrap()
        })
        .collect()
}

fn external_from_start() -> NativeRunner {
    let mut runner = external();
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    clocks(&mut runner, 1);
    runner
}

/// Before an external Start's first clock an action comes at once; a resync and a MIDI Start are a
/// bar, so what waits comes there and every layer is back on the song.
#[test]
fn an_external_start_and_a_resync_land_what_waits() {
    let mut runner = external();
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert!(runner.transport.awaiting_external_downbeat);
    tap(&mut runner, PauseLayer, LOOPER);
    assert!(paused(&runner, LOOPER));
    clocks(&mut runner, 21);
    set_launch_at(&mut runner, Beat);
    tap(&mut runner, RestartLayer, PATTERN);
    clocks(&mut runner, 10);
    assert!(!in_time(&runner, PATTERN));
    set_launch_at(&mut runner, Bar);
    tap(&mut runner, PauseBehavior, SCAN);
    tap(&mut runner, RestartLayer, WORLD);
    held(&mut runner, "button_shift", play_key);
    assert!(runner.transport.pending_resync);
    clocks(&mut runner, 96 - 30);
    assert!(!runner.transport.pending_resync);
    assert!(LAYERS.into_iter().all(|layer| in_time(&runner, layer)));
    assert!(part_paused(&runner, SCAN, LayerClock::Behavior) && paused(&runner, LOOPER));
    assert_eq!(runner.play_live.waiting_presses, NOTHING);
    let start = place(&external_from_start(), WORLD).0;
    assert_eq!(place(&runner, WORLD).0, start, "restarted on the resync");

    clocks(&mut runner, 20);
    tap(&mut runner, PauseLayer, LOOPER);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert!(!paused(&runner, LOOPER));
    let heard = clocks(&mut runner, 40);
    assert!(!notes_of(&heard, LOOPER).is_empty());
}

/// On an external clock an action comes on the clock its place falls on.
#[test]
fn an_external_clock_lands_every_action_on_time() {
    for action in LaunchAction::ALL {
        for (at, due) in [(Step, 60), (Beat, 72), (Bar, 96)] {
            let mut runner = external_from_start();
            set_launch_at(&mut runner, at);
            clocks(&mut runner, 48);
            put_off_time(&mut runner, SCAN);
            tap(&mut runner, action, SCAN);
            while waits(&runner, SCAN) {
                clocks(&mut runner, 1);
            }
            let landed = runner.transport.current_ppqn_pulse;
            assert_eq!(landed, due, "{action:?} at {at:?}");
        }
    }
}

/// A single step by hand while the transport is paused changes nothing about when the next clock's
/// steps come.
#[test]
fn a_step_by_hand_in_a_pause_leaves_the_next_step_its_time() {
    let mut runner = external_from_start();
    clocks(&mut runner, 26);
    play_key(&mut runner);
    held(&mut runner, "button_fn", |runner| {
        turn_main(runner, 1);
    });
    let by_hand = place(&runner, SCAN).1;
    play_key(&mut runner);
    clocks(&mut runner, 9);
    assert_eq!(place(&runner, SCAN).1, by_hand);
    clocks(&mut runner, 1);
    assert_ne!(place(&runner, SCAN).1, by_hand);
}

/// Sync picked internal while Play waits for a first clock: the song runs on the internal clock, a
/// press waits for its bar again, and nothing is left waiting for an external clock.
#[test]
fn sync_going_internal_ends_the_wait_for_the_first_clock() {
    let mut runner = external();
    press_play(&mut runner);
    held(&mut runner, "button_shift", play_key);
    assert!(runner.transport.awaiting_external_downbeat && runner.transport.pending_resync);
    runner.catch_up_menu();
    set_menu_enum(&mut runner, "midiSyncMode", "internal");
    assert_eq!(runner.transport.sync_source, SyncSource::Internal);
    let pulse = runner.launch_pulse(PATTERN, LayerClock::Behavior);
    assert_eq!(pulse, 0, "the downbeat is still to come");

    let mut played = playing();
    for pulse in 1..=40 {
        for runner in [&mut runner, &mut played] {
            let step = HostMessage::TransportPulseStep {
                pulses: 1,
                source: SyncSource::Internal,
                at_ppqn_pulse: None,
                request_snapshot: Some(false),
            };
            runner.send(step).unwrap();
        }
        for layer in LAYERS {
            assert_eq!(place(&runner, layer), place(&played, layer), "{pulse}");
        }
    }
    tap(&mut runner, RestartLayer, PATTERN);
    assert!(waits(&runner, PATTERN), "a press waits for the bar");
    assert!(!runner.transport.pending_resync);
}
