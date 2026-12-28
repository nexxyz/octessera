//! The queued ring on the OLED: up from the edit until what waits has landed.

use super::*;

/// Whether the picture a host asks for now has the ring.
fn shown(runner: &mut NativeRunner) -> bool {
    let messages = runner
        .send(HostMessage::TransportPulseStep {
            pulses: 0,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(true),
        })
        .unwrap();
    snapshot_from(&messages)["changeQueued"].as_bool().unwrap()
}

fn edit(runner: &mut NativeRunner, what: &str) {
    runner.catch_up_menu();
    match what {
        "unit" => set_menu_enum(runner, "layers.0.link.scanUnit", "1/16"),
        "rate" => {
            runner.select_active_layer(WORLD).unwrap();
            set_menu_enum(runner, "algorithmStep", "1/4");
        }
        "swing" => set_menu_number(runner, "transport.swingA", 5),
        "pause" => tap(runner, Pause, WORLD),
        _ => tap_column(runner, 6, SCAN),
    }
}

#[test]
fn the_ring_shows_until_the_change_lands() {
    for (what, lands) in [
        ("unit", 96),
        ("rate", 96),
        ("pause", 96),
        ("dir", 96),
        ("swing", 72),
    ] {
        let mut runner = playing();
        run_to(&mut runner, 50);
        assert!(!shown(&mut runner), "{what}");
        edit(&mut runner, what);
        assert!(shown(&mut runner), "{what}");
        run_to(&mut runner, lands - 1);
        assert!(shown(&mut runner), "{what}");
        run_to(&mut runner, lands);
        assert!(!shown(&mut runner), "{what}");
    }
}

#[test]
fn taking_a_press_back_or_stopping_takes_the_ring_away() {
    let mut runner = playing();
    run_to(&mut runner, 50);
    edit(&mut runner, "pause");
    runner.catch_up_menu();
    edit(&mut runner, "pause");
    assert!(!runner.change_is_queued());
    edit(&mut runner, "unit");
    held(&mut runner, "button_shift", play_key);
    assert!(!runner.change_is_queued());
    edit(&mut runner, "swing");
    assert!(!runner.change_is_queued(), "stopped");
}
