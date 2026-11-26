//! A drain lands before the layer's next step: a pitch move or a Link change from the layer's own
//! X/Y binding ends the layer's notes there, before the engine steps, so a scan's lit run sounds
//! again at once and the notes of the step or press that moved the setting end with the rest.

use super::key_model::{keys_layers, tile};
use super::scan_events::{scan_runner, set_actions, step};
use super::*;

const ON_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::NoteOff,
];

/// Binds layer 0's X to Link `field`, choosing among `options` across the grid's width.
fn link_on_x(runner: &mut NativeRunner, field: &str, options: &[&str]) {
    runner.layers[0].param_mods.x[0] = Some(NativeParamBinding {
        key: format!("layers.0.link.{field}"),
        label: Some(field.into()),
        kind: "enum".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: options.iter().map(|option| (*option).to_string()).collect(),
        invert: false,
    });
}

/// A Hold scan lit only at column 6, whose X turns Lanes mono or the Arp on: the step that
/// lights it starts its note under the old Link and the Link change ends it at the next step.
#[test]
fn a_link_change_from_the_layers_own_x_binding_ends_that_steps_notes() {
    for (field, options) in [
        ("scanLanes", &["poly", "mono"][..]),
        ("arp.mode", &["none", "up"][..]),
    ] {
        let mut runner = scan_runner("hold", &[6]);
        set_actions(&mut runner, 0, ON_OFF);
        link_on_x(&mut runner, field, options);
        let played: Vec<Vec<String>> = (0..8).map(|_| step(&mut runner)).collect();
        let on = played[6].first().cloned().unwrap_or_default();
        assert!(on.starts_with('+'), "{field}: {played:?}");
        assert_eq!(played[7], [on.replace('+', "-")], "{field}: {played:?}");
        assert_eq!(runner.held_keys.held_count(), 0, "{field}");
    }
}

/// Keys on a Hold synth whose X turns the Arp on: the press at column 6 sounds under the old
/// Link, and its release, which the Arp now takes, still ends it.
#[test]
fn a_link_change_from_a_presss_own_x_binding_ends_that_presss_note() {
    let mut runner = keys_layers(true);
    link_on_x(&mut runner, "arp.mode", &["none", "up"]);
    let on = tile(&mut runner, 0, "grid_press", 6, 2);
    assert_eq!(on.len(), 1, "{on:?}");
    let off = tile(&mut runner, 0, "grid_release", 6, 2);
    assert!(
        off.contains(&on[0].replace('+', "-")),
        "{on:?} then {off:?}"
    );
    assert_eq!(runner.held_keys.held_count(), 0);
}
