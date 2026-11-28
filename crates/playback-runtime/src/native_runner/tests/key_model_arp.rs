//! A layer's Arp sits between its keys and the instrument, like a hardware arpeggiator: it plays
//! the notes its own layer delivers, and a drain or its turning on or off leaves nothing held.

use super::key_model::{keys_layers, tile};
use super::*;

/// Layer 0 of `keys_layers` with an Arp in `mode`.
fn arp_layer(mode: ArpMode) -> NativeRunner {
    let mut runner = keys_layers(true);
    runner.layers[0].link.arp.mode = mode;
    runner
}

/// The notes `words` start, in order.
fn ons(words: Vec<String>) -> Vec<String> {
    words
        .into_iter()
        .filter(|word| word.starts_with('+'))
        .collect()
}

#[test]
fn an_arp_ignores_another_layers_notes_on_its_instrument() {
    let mut runner = arp_layer(ArpMode::ChordStrike);
    let other = tile(&mut runner, 1, "grid_press", 0, 1);
    let own = ons(tile(&mut runner, 0, "grid_press", 0, 3));
    assert_eq!(own.len(), 1, "{own:?}");
    assert_ne!(own, other);
}

#[test]
fn a_drain_stops_the_arps_turns_still_to_come() {
    let mut runner = arp_layer(ArpMode::Up);
    runner.layers[0].link.arp.octave_spread = 2;
    tile(&mut runner, 0, "grid_press", 0, 1);
    assert!(!runner.link_arp.turns[0].is_empty(), "the run waits");
    runner.toggle_layer_trigger_gate(0);
    assert!(runner.link_arp.turns[0].is_empty());
    assert_eq!(runner.held_keys.held(0).len(), 0);
}

/// Turning the Arp on or off moves where the layer's note-offs go, so it drains the layer: no
/// held key is left that no note-off could reach.
#[test]
fn turning_the_arp_on_or_off_releases_the_layers_notes() {
    for (from, to) in [("none", "up"), ("up", "none")] {
        let mut runner = keys_layers(true);
        runner.menu.rebuild(runner.menu_config());
        runner
            .menu
            .set_enum_value_for_key("layers.0.link.arp.mode", from);
        runner
            .apply_or_schedule_menu_key("layers.0.link.arp.mode")
            .unwrap();
        let on = ons(tile(&mut runner, 0, "grid_press", 0, 1));
        assert_eq!(on.len(), 1, "{from}: {on:?}");
        runner
            .menu
            .set_enum_value_for_key("layers.0.link.arp.mode", to);
        runner
            .apply_or_schedule_menu_key("layers.0.link.arp.mode")
            .unwrap();
        let drained = words(&runner.messages_without_snapshot().unwrap(), false);
        if from == "none" {
            assert_eq!(drained, [on[0].replace('+', "-")], "{from} to {to}");
        }
        assert_eq!(runner.held_keys.held_count(), 0, "{from} to {to}");
        assert!(runner.link_arp.turns[0].is_empty(), "{from} to {to}");
        tile(&mut runner, 0, "grid_release", 0, 1);
        assert_eq!(runner.held_keys.held_count(), 0, "{from} to {to}");
    }
}
