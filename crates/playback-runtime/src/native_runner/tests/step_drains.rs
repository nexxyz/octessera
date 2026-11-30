//! A drain lands before the layer's next step: a pitch move or a Link change from the layer's own
//! X/Y binding ends the layer's notes there, before the engine steps, so a scan's lit run sounds
//! again at once and the notes of the step or press that moved the setting end with the rest.

use super::super::held_keys::{KeyEvent, KeyPress, Sound};
use super::key_model::{keys_layers, tile};
use super::scan_events::{scan_layer, scan_runner, set_actions, step};
use super::*;

const ON_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::NoteOff,
];

/// A Hold scan lit at columns 1-4: a Root change after step 2 ends the run's note at step 3 and
/// strikes the new pitch on that same step, so the run keeps sounding to its Off at step 5.
#[test]
fn a_root_change_mid_run_restrikes_the_run_on_the_next_step() {
    let mut runner = scan_runner("hold", &[1, 2, 3, 4]);
    set_actions(&mut runner, 0, ON_OFF);
    let mut played: Vec<Vec<String>> = (0..3).map(|_| step(&mut runner)).collect();
    runner.layers[0].link.root = "G#".into();
    runner.refresh_active_mapping_config();
    played.extend((0..4).map(|_| step(&mut runner)));
    let old = played[1][0].trim_start_matches('+').to_string();
    let new = played[3]
        .iter()
        .find(|word| word.starts_with('+'))
        .map(|word| word.trim_start_matches('+').to_string());
    let new = new.unwrap_or_else(|| panic!("step 3 strikes the new pitch: {played:?}"));
    assert_ne!(old, new);
    assert_eq!(
        played,
        [
            vec![],
            vec![format!("+{old}")],
            vec![],
            vec![format!("-{old}"), format!("+{new}")],
            vec![],
            vec![format!("-{new}")],
            vec![],
        ]
    );
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// A Hold scan lit at columns 1-4 on instrument 1: changing the instrument's type after step 2
/// drains the layer like any change of where it plays, so step 3 strikes the run again on the
/// new instrument and its queued presses of the old sound go.
#[test]
fn an_instrument_type_change_mid_run_restrikes_the_run_and_drops_queued_presses() {
    let mut runner = scan_runner("hold", &[1, 2, 3, 4]);
    set_actions(&mut runner, 0, ON_OFF);
    let played: Vec<Vec<String>> = (0..3).map(|_| step(&mut runner)).collect();
    assert_eq!(played[1].len(), 1, "{played:?}");
    queue_half_step(
        &mut runner,
        0,
        RoutedMusicalEvents {
            keys: vec![KeyEvent::Press(KeyPress {
                slot: 0,
                pitch: 70,
                sound: Sound::Audio {
                    channel: 0,
                    note: 70,
                    velocity: 100,
                },
                length_ms: None,
                holds: true,
                cuts: true,
                lane_source: None,
                origin: Some(2),
                arp_gap: None,
                layer: None,
            })],
            ..RoutedMusicalEvents::default()
        },
    );
    runner.menu.rebuild(runner.menu_config());
    runner.edit_menu_key("instruments.0.type", 3).unwrap();
    assert_eq!(runner.instruments[0].kind, InstrumentType::Fm);
    runner.messages_without_snapshot().unwrap();
    assert!(runner.delayed_link_events[0].is_empty());
    let restruck = step(&mut runner);
    assert!(
        restruck.iter().any(|word| word.starts_with('+')),
        "{played:?} then {restruck:?}"
    );
}

/// Makes I2 a Hold Synth that layer 0's Hold row plays, so the layer plays I1 and I2.
fn hold_row_on_instrument_two(runner: &mut NativeRunner) {
    runner.instruments[1].note_behavior = NoteBehavior::Hold;
    runner.layers[0].link.stable_slot = 1;
    runner.sync_engine_runtime_config();
    runner.refresh_active_mapping_config();
}

fn change_instrument_two_type(runner: &mut NativeRunner) {
    runner.menu.rebuild(runner.menu_config());
    runner.edit_menu_key("instruments.1.type", 3).unwrap();
    runner.messages_without_snapshot().unwrap();
}

/// A mono row scan down column 3 that plays I1 and I2: changing I2's type mid-run drains the
/// whole layer, so I1's lane note ends with its forgotten lane instead of hanging.
#[test]
fn an_instrument_change_on_a_mono_layer_ends_its_other_instruments_lane_notes() {
    let mut runner = super::key_model_scan::melody(&[0, 1, 2, 3], ScanLanes::Mono);
    hold_row_on_instrument_two(&mut runner);
    for _ in 0..2 {
        step(&mut runner);
    }
    change_instrument_two_type(&mut runner);
    for _ in 0..3 {
        step(&mut runner);
    }
    assert_eq!(runner.held_keys.held(0), Vec::<u8>::new());
}

/// Binds layer 0's X to its Link `field`, choosing among `options` across the grid's width.
fn link_on_x(runner: &mut NativeRunner, field: &str, options: &[&str]) {
    layer_link_on_x(runner, 0, 0, field, options);
}

/// Binds layer `from`'s X to layer `to`'s Link `field`, choosing among `options`.
fn layer_link_on_x(
    runner: &mut NativeRunner,
    from: usize,
    to: usize,
    field: &str,
    options: &[&str],
) {
    runner.layers[from].param_mods.x[0] = Some(NativeParamBinding {
        key: format!("layers.{to}.link.{field}"),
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

/// A Hold scan lit only at column 6, whose X turns Lanes mono, the Arp on, Scan Axis to rows or
/// Scan Mode off: the step that lights it starts its note under the old Link and the Link change
/// ends it at the next step.
#[test]
fn a_link_change_from_the_layers_own_x_binding_ends_that_steps_notes() {
    for (field, options) in [
        ("scanLanes", &["poly", "mono"][..]),
        ("arp.mode", &["none", "up"][..]),
        ("scanAxis", &["columns", "rows"][..]),
        ("scanMode", &["scanning", "none"][..]),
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

/// A Hold scan lit at columns 5-7 whose X moves the Root: two steps in one pulse step, as a late
/// catch-up or a batched external clock read brings them, play what they play one at a time,
/// the first step's Root move landing before the second step.
#[test]
fn two_steps_in_one_pulse_step_play_as_one_step_at_a_time() {
    let played = |batched: bool| {
        let mut runner = scan_runner("hold", &[5, 6, 7]);
        set_actions(&mut runner, 0, ON_OFF);
        let roots = ["C", "D", "E", "F", "G", "A", "B", "C#"];
        link_on_x(&mut runner, "pitch.root", &roots);
        let mut played: Vec<String> = (0..6).flat_map(|_| step(&mut runner)).collect();
        if batched {
            let pulses = 2 * runner.step_pulses_for_layer(0);
            let messages = internal_pulses(&mut runner, pulses);
            played.extend(routed_events(&messages, false).into_iter().filter_map(
                |event| match event {
                    MusicalEvent::NoteOn { note, .. } => Some(format!("+{note}")),
                    MusicalEvent::NoteOff { note, .. } => Some(format!("-{note}")),
                    MusicalEvent::Cc { .. } => None,
                },
            ));
        } else {
            played.extend((0..2).flat_map(|_| step(&mut runner)));
        }
        played.extend((0..3).flat_map(|_| step(&mut runner)));
        played
    };
    assert_eq!(played(true), played(false));
}

/// Two scans on their own instruments, each moving the other layer's Root from its X: steps of
/// both layers in one pulse step play on each instrument what they play one pulse at a time, each
/// step's Root move landing before the other layer's next step and not before its step at the
/// same pulse, whichever layer moves which.
#[test]
fn steps_of_two_layers_in_one_pulse_step_play_as_one_pulse_at_a_time() {
    let played = |batched: bool| {
        let mut runner = scan_runner("hold", &[3, 5, 6, 7]);
        set_actions(&mut runner, 0, ON_OFF);
        runner.select_active_layer(1).unwrap();
        runner
            .replace_layer_engine_with_config(1, NativeBehavior::Sequencer, Value::Null, None)
            .unwrap();
        scan_layer(&mut runner, 1);
        let link = &mut runner.layers[1].link;
        (link.activate_slot, link.stable_slot, link.deactivate_slot) = (1, 1, 1);
        set_actions(&mut runner, 1, ON_OFF);
        for x in [2, 4, 5, 6] {
            grid_tap(&mut runner, x, 2);
        }
        runner.select_active_layer(0).unwrap();
        let roots = ["C", "D", "E", "F", "G", "A", "B", "C#"];
        layer_link_on_x(&mut runner, 0, 1, "pitch.root", &roots);
        layer_link_on_x(&mut runner, 1, 0, "pitch.root", &roots);
        let step_pulses = runner.step_pulses_for_layer(0);
        let mut played = Vec::new();
        for _ in 0..4 {
            if batched {
                played.extend(routed_events(
                    &internal_pulses(&mut runner, 2 * step_pulses),
                    false,
                ));
            } else {
                for _ in 0..2 {
                    played.extend(routed_events(
                        &internal_pulses(&mut runner, step_pulses),
                        false,
                    ));
                }
            }
        }
        for _ in 0..3 {
            played.extend(routed_events(
                &internal_pulses(&mut runner, step_pulses),
                false,
            ));
        }
        let on_channel = |wanted: u8| {
            let on = |event: &&MusicalEvent| match event {
                MusicalEvent::NoteOn { channel, .. } | MusicalEvent::NoteOff { channel, .. } => {
                    *channel == wanted
                }
                MusicalEvent::Cc { .. } => false,
            };
            format!("{:?}", played.iter().filter(on).collect::<Vec<_>>())
        };
        [on_channel(0), on_channel(1)]
    };
    assert_eq!(played(true), played(false));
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
