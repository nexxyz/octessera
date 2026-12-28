//! The queued ring on the OLED: up from the press until what waits has landed.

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

fn change(runner: &mut NativeRunner, what: &str) {
    runner.catch_up_menu();
    match what {
        "unit" => tap_rate(runner, 4, SCAN, true),
        "rate" => tap_rate(runner, 6, WORLD, false),
        "page" => {
            set_menu_number(runner, "layers.4.build.sequencer.pagesX", 3);
            runner.catch_up_menu();
            set_menu_number(runner, "layers.4.build.sequencer.pageX", 3);
        }
        "swing" => set_menu_number(runner, "transport.swingA", 5),
        "pause" => tap(runner, PauseLayer, WORLD),
        _ => tap_column(runner, 6, SCAN),
    }
}

#[test]
fn the_ring_shows_until_the_change_lands() {
    for (what, lands) in [
        ("unit", 96),
        ("rate", 96),
        ("page", 96),
        ("pause", 96),
        ("dir", 96),
        ("swing", 72),
    ] {
        let mut runner = playing();
        runner.layers[SCAN].link.scan_unit = "1/16".into();
        runner.refresh_all_layer_links();
        run_to(&mut runner, 45);
        assert!(!shown(&mut runner), "{what}");
        run_to(&mut runner, 50);
        change(&mut runner, what);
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
    change(&mut runner, "pause");
    change(&mut runner, "pause");
    assert!(!runner.change_is_queued());
    change(&mut runner, "rate");
    held(&mut runner, "button_shift", play_key);
    assert!(!runner.change_is_queued());
    change(&mut runner, "swing");
    assert!(!runner.change_is_queued(), "stopped");
}
