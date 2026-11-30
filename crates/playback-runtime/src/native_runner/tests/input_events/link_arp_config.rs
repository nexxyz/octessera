use super::link_arp::{note_on, route};
use super::*;
use crate::native_runner::{ArpSpeed, ArpTiming};

#[test]
pub(crate) fn link_arp_payload_round_trips_and_rejects_out_of_range() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(config_with(
            &runner,
            json!({
                "runtimeConfig": { "layers": [{ "link": { "arp": {
                    "mode": "strum", "speed": "1/32T", "timing": "free",
                    "gatePct": 1, "octaveSpread": 3
                } } }] }
            }),
        ))
        .unwrap();

    let arp = &runner.layers[0].link.arp;
    assert_eq!(arp.mode, ArpMode::Strum);
    assert_eq!(arp.speed, ArpSpeed::from_wire_name("1/32T").unwrap());
    assert_eq!(arp.timing, ArpTiming::Free);
    assert_eq!(arp.gate_pct, 1);
    assert_eq!(arp.octave_spread, 3);
    let saved = &runner.config_payload()["runtimeConfig"]["layers"][0]["link"]["arp"];
    assert_eq!(
        (&saved["mode"], &saved["speed"], &saved["timing"]),
        (&json!("strum"), &json!("1/32T"), &json!("free"))
    );

    for arp in [
        json!({ "speed": "1/3" }),
        json!({ "speed": 4 }),
        json!({ "timing": "loose" }),
        json!({ "gatePct": 0 }),
        json!({ "octaveSpread": 9 }),
    ] {
        let payload = config_with(
            &runner,
            json!({ "runtimeConfig": { "layers": [{ "link": { "arp": arp } }] } }),
        );
        assert_rejected_without_byte_changes(&mut runner, payload);
    }
}

/// A patch saved with the Arp's whole-step Step and its Length in ms loads at the default Speed
/// and Synced, the two retired keys dropped.
#[test]
fn a_patch_saved_with_the_arp_step_and_length_loads_at_the_default_speed() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    let arp = &mut payload["runtimeConfig"]["layers"][0]["link"]["arp"];
    arp["stepIntervalSteps"] = json!(3);
    arp["noteLengthMs"] = json!(400);
    arp.as_object_mut().unwrap().remove("speed");
    arp.as_object_mut().unwrap().remove("timing");
    runner
        .apply_config_payload(payload)
        .expect("a patch with the old Arp keys loads");
    let arp = runner.layers[0].link.arp;
    assert_eq!(
        (arp.speed, arp.timing),
        (ArpSpeed::default(), ArpTiming::Synced)
    );
    let saved = &runner.config_payload()["runtimeConfig"]["layers"][0]["link"]["arp"];
    assert!(saved.get("stepIntervalSteps").is_none() && saved.get("noteLengthMs").is_none());
}

/// A mode change from the menu lands on both apply paths and leaves the pool's keys down.
#[test]
pub(crate) fn link_arp_menu_apply_paths_round_trip_the_mode() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.turn_key("layers.0.link.arp.mode", 2);
    assert!(runner.apply_menu_key_fast("layers.0.link.arp.mode"));
    assert_eq!(runner.layers[0].link.arp.mode, ArpMode::Up);

    route(&mut runner, vec![note_on(60), note_on(64)]);
    assert_eq!(arp_pool_keys(&runner, 0), [(0, 60), (0, 64)]);
    runner.menu.turn_key("layers.0.link.arp.mode", 1);
    assert!(runner.apply_menu_key_fast("layers.0.link.arp.mode"));
    assert_eq!(runner.layers[0].link.arp.mode, ArpMode::Down);
    assert_eq!(arp_pool_keys(&runner, 0), [(0, 60), (0, 64)]);
    runner.menu.turn_key("layers.0.link.arp.mode", -1);

    runner.layers[0].link.arp = NativeLinkArp::default();
    runner
        .apply_menu_key_edit("layers.0.link.arp.mode")
        .unwrap();
    assert_eq!(runner.layers[0].link.arp.mode, ArpMode::Up);
}

/// Speed and Timing edits from the menu land on both apply paths.
#[test]
fn link_arp_menu_apply_paths_take_speed_and_timing() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.turn_key("layers.0.link.arp.speed", 1);
    assert!(runner.apply_menu_key_fast("layers.0.link.arp.speed"));
    assert_eq!(runner.layers[0].link.arp.speed.wire_name(), "1/8T");
    runner.menu.turn_key("layers.0.link.arp.timing", 1);
    runner
        .apply_menu_key_edit("layers.0.link.arp.timing")
        .unwrap();
    assert_eq!(runner.layers[0].link.arp.timing, ArpTiming::Free);
    assert_eq!(
        runner
            .menu
            .value_for_key("layers.0.link.arp.speed")
            .as_deref(),
        Some("1/8T")
    );
}
