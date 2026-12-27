//! Presses that wait: taken back, for every layer, several at one moment, and through Stop, Pause,
//! an external clock and a changed Launch At.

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
        if action == Sync {
            put_off_time(&mut runner, SCAN);
        }
        tap(&mut runner, action, SCAN);
        assert!(runner.play_live.launch[SCAN].waiting.holds(action));
        device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "aux1" }),
        );
        assert_eq!(toast(&runner), "L1 canceled", "{action:?}");
        let origins = runner.transport.layer_origins;
        run_to(&mut runner, 200);
        assert_eq!(runner.play_live.launch[SCAN], LayerLaunch::default());
        assert_eq!(runner.transport.layer_origins, origins, "{action:?}");
    }
}

#[test]
fn a_layer_in_time_has_nothing_to_sync() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    tap(&mut runner, Sync, SCAN);
    assert_eq!(toast(&runner), "L1 in time");
    assert_eq!(runner.play_live.launch[SCAN], LayerLaunch::default());
}

/// Shift acts on every layer the action applies to; toggles all go to the pressed tile's state.
#[test]
fn shift_acts_on_every_layer_and_toggles_go_one_way() {
    let mut runner = playing();
    set_launch_at(&mut runner, Beat);
    run_to(&mut runner, 10);
    tap(&mut runner, Pause, LOOPER);
    run_to(&mut runner, 30);
    let paused = |runner: &NativeRunner| runner.play_live.launch.map(|state| state.paused);
    assert!(paused(&runner)[LOOPER]);

    shift_tap(&mut runner, Pause, SCAN);
    assert_eq!(toast(&runner), "All wait for beat");
    run_to(&mut runner, 48);
    assert_eq!(toast(&runner), "4 layers paused");
    let all = std::array::from_fn(|layer| LAYERS.contains(&layer));
    assert_eq!(paused(&runner), all);

    shift_tap(&mut runner, Pause, PATTERN);
    shift_tap(&mut runner, Pause, WORLD);
    assert_eq!(toast(&runner), "All canceled");
    run_to(&mut runner, 72);
    assert_eq!(paused(&runner), all);

    shift_tap(&mut runner, Pause, PATTERN);
    run_to(&mut runner, 96);
    assert_eq!(paused(&runner), [false; GRID_HEIGHT]);
    shift_tap(&mut runner, RestartScan, SCAN);
    run_to(&mut runner, 120);
    let mut origins = [0; GRID_HEIGHT];
    origins[SCAN] = 120;
    assert_eq!(runner.transport.layer_origins, origins);
}

/// At one moment Pause and Freeze come first, then the launch, then Sync, so all of them hold and
/// the layer ends on the song.
#[test]
fn actions_that_wait_for_one_moment_all_come() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    put_off_time(&mut runner, SCAN);
    for action in [Sync, Launch, Freeze, Pause] {
        tap(&mut runner, action, SCAN);
    }
    run_to(&mut runner, 96);
    let state = runner.play_live.launch[SCAN];
    assert!(state.paused && state.frozen);
    assert_eq!(state.waiting, Default::default());
    assert_eq!(runner.transport.layer_origins[SCAN], 0);
    assert!(runner.layer_is_in_time(SCAN));
}

/// A launch takes a waiting Link change along; Pause, Freeze and Sync leave it waiting.
#[test]
fn only_a_launch_takes_a_waiting_link_change_along() {
    for action in LaunchAction::ALL {
        let mut runner = playing();
        set_launch_at(&mut runner, Beat);
        run_to(&mut runner, 50);
        if action == Sync {
            put_off_time(&mut runner, SCAN);
        }
        runner.catch_up_menu();
        set_menu_enum(&mut runner, "layers.0.link.scanDirection", "reverse");
        tap(&mut runner, action, SCAN);
        run_to(&mut runner, 72);
        let waits = runner.layers[SCAN].waiting_scan.is_some();
        assert_eq!(
            waits,
            ![Launch, RestartScan].contains(&action),
            "{action:?}"
        );
        if !waits {
            assert_eq!(place(&runner, SCAN).1[0] % GRID_WIDTH, 7);
        }
        run_to(&mut runner, 192);
        assert!(runner.layers[SCAN].waiting_scan.is_none(), "{action:?}");
        assert_eq!(
            runner.layers[SCAN].link.scan_direction,
            ScanDirection::Reverse
        );
    }
}

#[test]
fn stopped_every_action_comes_at_once_and_pause_and_freeze_stay_over_play() {
    let mut runner = band();
    for action in [Pause, Freeze, Launch, RestartScan] {
        tap(&mut runner, action, SCAN);
        assert_eq!(runner.play_live.launch[SCAN].waiting, Default::default());
    }
    assert_eq!(toast(&runner), "L1 scan restart");
    let state = runner.play_live.launch[SCAN];
    assert!(state.paused && state.frozen);
    press_play(&mut runner);
    let heard = run_to(&mut runner, 100);
    assert!(notes_of(&heard, SCAN).is_empty());
    assert!(!notes_of(&heard, LOOPER).is_empty());

    tap(&mut runner, Pause, SCAN);
    tap(&mut runner, Launch, LOOPER);
    held(&mut runner, "button_shift", play_key);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    let state = runner.play_live.launch;
    assert!(state[SCAN].paused && state[SCAN].frozen);
    assert_eq!(state[SCAN].waiting, Default::default(), "Stop drops it");
    assert_eq!(state[LOOPER].waiting, Default::default());
}

#[test]
fn a_paused_transport_keeps_presses_waiting() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    play_key(&mut runner);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    tap(&mut runner, Pause, SCAN);
    assert!(!runner.play_live.launch[SCAN].paused);
    play_key(&mut runner);
    run_to(&mut runner, 95);
    assert!(!runner.play_live.launch[SCAN].paused);
    run_to(&mut runner, 96);
    assert!(runner.play_live.launch[SCAN].paused);
}

/// A waiting press follows Launch At when it changes.
#[test]
fn a_changed_launch_at_moves_what_waits() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    tap(&mut runner, Launch, SCAN);
    set_launch_at(&mut runner, Beat);
    run_to(&mut runner, 72);
    assert_eq!(runner.transport.layer_origins[SCAN], 72);
    tap(&mut runner, Launch, SCAN);
    run_to(&mut runner, 74);
    set_launch_at(&mut runner, Step);
    run_to(&mut runner, 84);
    assert_eq!(runner.transport.layer_origins[SCAN], 84);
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

/// Before an external Start's first clock an action comes at once; a resync and a MIDI Start are a
/// bar, so what waits comes there and every layer is back on the song.
#[test]
fn an_external_start_and_a_resync_land_what_waits() {
    let mut runner = external();
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert!(runner.transport.awaiting_external_downbeat);
    tap(&mut runner, Pause, LOOPER);
    assert!(runner.play_live.launch[LOOPER].paused);
    clocks(&mut runner, 1);
    clocks(&mut runner, 20);
    set_launch_at(&mut runner, Beat);
    tap(&mut runner, Launch, SCAN);
    clocks(&mut runner, 10);
    assert_eq!(runner.transport.layer_origins[SCAN], 24);
    set_launch_at(&mut runner, Bar);
    tap(&mut runner, Freeze, SCAN);
    tap(&mut runner, Launch, WORLD);
    held(&mut runner, "button_shift", play_key);
    assert!(runner.transport.pending_resync);
    clocks(&mut runner, 96 - 30);
    assert!(!runner.transport.pending_resync);
    assert_eq!(runner.transport.layer_origins, [0; GRID_HEIGHT]);
    let launches = runner.play_live.launch;
    assert!(launches[SCAN].frozen && launches[LOOPER].paused);
    assert!(launches
        .iter()
        .all(|state| state.waiting == Default::default()));
    let start = place(&external_from_start(), WORLD).0;
    assert_eq!(place(&runner, WORLD).0, start, "launched on the resync");

    clocks(&mut runner, 20);
    tap(&mut runner, Pause, LOOPER);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert!(!runner.play_live.launch[LOOPER].paused);
    let heard = clocks(&mut runner, 40);
    assert!(!notes_of(&heard, LOOPER).is_empty());
}

fn external_from_start() -> NativeRunner {
    let mut runner = external();
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    clocks(&mut runner, 1);
    runner
}

/// On an external clock an action comes on the clock its place falls on.
#[test]
fn an_external_clock_lands_every_action_on_time() {
    for action in LaunchAction::ALL {
        for (at, due) in [(Step, 60), (Beat, 72), (Bar, 96)] {
            let mut runner = external_from_start();
            set_launch_at(&mut runner, at);
            clocks(&mut runner, 48);
            if action == Sync {
                put_off_time(&mut runner, PATTERN);
                clocks(&mut runner, 2);
            }
            tap(&mut runner, action, PATTERN);
            while runner.play_live.launch[PATTERN].waiting != Default::default() {
                clocks(&mut runner, 1);
            }
            if action == RestartScan {
                continue;
            }
            let landed = runner.transport.current_ppqn_pulse;
            assert_eq!(landed, due, "{action:?} at {at:?}");
        }
    }
}
