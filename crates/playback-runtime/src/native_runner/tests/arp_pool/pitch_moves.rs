//! A Scale change while the Arp plays, from the menu or a mapped CC, keeps it arpeggiating: the
//! turn sounding ends at the layer's next step, the tiles and MIDI Notes In keys held stay in the
//! pool, and from that step each turn plays as the keys would have played had they gone down in
//! the new scale; letting them go leaves nothing playing.

use super::super::key_model_scan::melody;
use super::super::midi_note_in::{keyboard_runner, send_note};
use super::super::tempo_modulation::{map_cc, send_cc, set_menu_enum};
use super::*;
use crate::native_runner::link_arp_pattern::{PatternStep, PATTERN_STEPS};
use crate::native_runner::StepVariant;

const SCALE: &str = "layers.0.link.pitch.scale";

const ROOT: &str = "layers.0.link.pitch.root";

/// How a test moves the layer's pitches: Scale from the menu or a mapped CC, Scale twice from
/// the menu before the step, or Root from the menu.
#[derive(Clone, Copy, Debug)]
enum Change {
    Menu,
    Cc,
    Twice,
    Root,
}

/// Sets the layer up in `scale` on `root` on a Hold Synth, so a turn's release sounds, with its
/// Arp in `mode` at 1/8, one turn a step, Custom playing the third degree up from the lowest key
/// on every step.
fn in_scale(mut runner: NativeRunner, mode: ArpMode, (scale, root): (&str, &str)) -> NativeRunner {
    runner.set_layer_step_rate_pulses(0, 12);
    runner.transport.transport = RuntimeTransportState::Playing;
    let link = &mut runner.layers[0].link;
    (link.scale, link.root) = (scale.into(), root.into());
    link.arp.mode = mode;
    link.arp.speed = ArpSpeed::from_wire_name("1/8").unwrap();
    link.arp.pattern.steps = [Some(PatternStep {
        degree: 3,
        variant: StepVariant::Note,
    }); PATTERN_STEPS];
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.test_set_midi_enabled(true);
    runner.rebuild_menu();
    runner.refresh_all_layer_links();
    runner
}

/// Moves the layer off C major as `change` does, returning the scale and root it moved to.
fn change_scale(runner: &mut NativeRunner, change: Change) -> (String, String) {
    match change {
        Change::Menu => set_menu_enum(runner, SCALE, "minor_pentatonic"),
        Change::Cc => {
            map_cc(runner, 0, SCALE);
            send_cc(runner, 1, 64);
        }
        Change::Twice => {
            set_menu_enum(runner, SCALE, "natural_minor");
            set_menu_enum(runner, SCALE, "minor_pentatonic");
        }
        Change::Root => set_menu_enum(runner, ROOT, "D"),
    }
    let link = &runner.layers[0].link;
    assert_ne!(
        (link.scale.as_str(), link.root.as_str()),
        ("major", "C"),
        "{change:?} moves the pitches"
    );
    (link.scale.clone(), link.root.clone())
}

/// The pitched note-ons of the next `pulses` pulses, as `+note`, and note-offs, as `-note`.
fn played(runner: &mut NativeRunner, pulses: u32) -> Vec<String> {
    routed_events(&pulse_by_pulse(runner, pulses), false)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => Some(format!("+{note}")),
            MusicalEvent::NoteOff { note, .. } => Some(format!("-{note}")),
            _ => None,
        })
        .collect()
}

fn note_ons(played: &[String]) -> Vec<String> {
    played
        .iter()
        .filter(|word| word.starts_with('+'))
        .cloned()
        .collect()
}

/// Holds keys down from pulse 0 with `hold`, moves the pitches at pulse 24 and lets them go with
/// `let_go` at pulse 48, against the same keys held from pulse 0 in the new scale and root: from
/// the step at pulse 36 both play alike, a Scale change playing notes the old ones did not as
/// `moves` says, the turn sounding at the change ends there, and nothing plays once the keys are
/// up.
fn keeps_arpeggiating(
    runner: impl Fn() -> NativeRunner,
    (mode, moves): (ArpMode, bool),
    hold: impl Fn(&mut NativeRunner),
    let_go: impl Fn(&mut NativeRunner),
) {
    for change in [Change::Menu, Change::Cc, Change::Twice, Change::Root] {
        let mut changed = in_scale(runner(), mode, ("major", "C"));
        hold(&mut changed);
        let before = note_ons(&played(&mut changed, 24));
        let (scale, root) = change_scale(&mut changed, change);
        let after = played(&mut changed, 24);
        let pool = arp_pool_keys(&changed, 0).len();

        let mut fresh = in_scale(runner(), mode, (&scale, &root));
        hold(&mut fresh);
        played(&mut fresh, 24);
        let expected = note_ons(&played(&mut fresh, 24));
        assert_eq!(note_ons(&after), expected, "{mode:?} {change:?}");
        if matches!(change, Change::Menu | Change::Cc) {
            assert_eq!(
                expected.iter().any(|note| !before.contains(note)),
                moves,
                "{mode:?} {change:?}: {before:?} then {expected:?}"
            );
        }
        assert!(pool > 0, "{mode:?} {change:?}: the keys stay in the pool");
        let sounding = before.last().unwrap().replace('+', "-");
        let first_turn = after.iter().position(|word| word.starts_with('+'));
        assert!(
            after[..first_turn.unwrap()].contains(&sounding),
            "{mode:?} {change:?}: {after:?}"
        );

        let_go(&mut changed);
        let rest = note_ons(&played(&mut changed, 48));
        assert!(rest.is_empty(), "{mode:?} {change:?}: {rest:?}");
        assert!(arp_pool_keys(&changed, 0).is_empty(), "{mode:?} {change:?}");
    }
}

/// Keys playing each press at once, as a finger's live key.
fn live_keys() -> NativeRunner {
    let mut runner = quantized_keys();
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": "immediate" }),
            None,
        )
        .unwrap();
    runner
}

/// Live Keys whose On, Hold and Off rows play nothing, set from the menu: only the Live Inst
/// plays its tiles.
fn live_inst_only() -> NativeRunner {
    let mut runner = live_keys();
    runner.rebuild_menu();
    for row in ["activate", "stable", "deactivate"] {
        set_menu_enum(
            &mut runner,
            &format!("layers.0.link.mapping.{row}.action"),
            "none",
        );
    }
    let link = &runner.layers[0].link;
    assert_eq!(
        [
            link.activate.action,
            link.stable.action,
            link.deactivate.action
        ],
        [TriggerAction::None; 3]
    );
    runner
}

/// Tiles a step plays and fingers held on live tiles alike move to their tiles' new pitches,
/// also on a layer whose only instrument is its Live Inst.
#[test]
fn a_scale_change_keeps_the_arp_playing_the_held_tiles_in_the_new_scale() {
    for (mode, runner) in [
        (ArpMode::Up, quantized_keys as fn() -> NativeRunner),
        (ArpMode::Custom, quantized_keys),
        (ArpMode::Up, live_keys),
        (ArpMode::Custom, live_keys),
        (ArpMode::Up, live_inst_only),
        (ArpMode::Custom, live_inst_only),
    ] {
        keeps_arpeggiating(
            runner,
            (mode, true),
            |runner| {
                press(runner, 1);
                press(runner, 3);
            },
            |runner| {
                release(runner, 1);
                release(runner, 3);
            },
        );
    }
}

/// A Notes In key keeps its own note: Up plays it on, Custom counts its degrees in the new scale.
#[test]
fn a_scale_change_keeps_the_arp_playing_the_held_notes_in_keys() {
    for mode in [ArpMode::Up, ArpMode::Custom] {
        keeps_arpeggiating(
            || keyboard_runner("keys"),
            (mode, mode == ArpMode::Custom),
            |runner| {
                send_note(runner, [0x90, 60, 90]);
                send_note(runner, [0x90, 67, 90]);
            },
            |runner| {
                send_note(runner, [0x80, 60, 0]);
                send_note(runner, [0x80, 67, 0]);
                assert!(runner.keyboard_keys().is_empty());
            },
        );
    }
}

/// A mono scan lane's last note moves with its key in the pool: the next note down the lane
/// lets it go, so from the step after a Scale change the scan plays and holds what one started
/// in the new scale does.
#[test]
fn a_scale_change_moves_a_mono_scans_lanes_with_its_pool() {
    let scan = |scale: &str| {
        let mut runner = melody(&[0, 1, 2, 3, 4], ScanLanes::Mono);
        let link = &mut runner.layers[0].link;
        (link.scale, link.root) = (scale.into(), "C".into());
        link.arp.mode = ArpMode::Up;
        runner.rebuild_menu();
        runner.refresh_all_layer_links();
        runner
    };
    let mut changed = scan("major");
    let step = changed.step_pulses_for_layer(0);
    played(&mut changed, 2 * step);
    change_scale(&mut changed, Change::Menu);
    played(&mut changed, step);
    let mut fresh = scan("minor_pentatonic");
    played(&mut fresh, 3 * step);
    for _ in 0..12 {
        assert_eq!(played(&mut changed, step), played(&mut fresh, step));
        assert_eq!(arp_pool_keys(&changed, 0), arp_pool_keys(&fresh, 0));
    }
}

/// A One-Shot Sampler whose Note Off cuts, its pad struck just before Root moves, stops with the move
/// and leaves nothing held, the Arp on or off.
#[test]
fn a_cut_sample_struck_before_a_root_move_ends() {
    for mode in [ArpMode::None, ArpMode::Up] {
        let mut runner = in_scale(keyboard_runner("keys"), mode, ("major", "C"));
        let instrument = &mut runner.instruments[0];
        instrument.kind = InstrumentType::Sampler;
        instrument.note_behavior = NoteBehavior::Oneshot;
        instrument.note_off_cuts = true;
        instrument.sample_assignments = vec![NativePadAssignment {
            pad: Pad::of_tile(2, 2),
            voice: 1,
            level: None,
            tune_semis: 0,
            tune_cents: 0,
        }];
        let tile = |kind: &str| json!({ "type": kind, "x": 2, "y": 2 });
        let mut heard = device_input(&mut runner, tile("grid_press"));
        while pad_hits(&heard).is_empty() {
            heard = internal_pulses(&mut runner, 1);
        }
        set_menu_enum(&mut runner, ROOT, "D");
        let mut after = device_input(&mut runner, tile("grid_release"));
        after.extend(internal_pulses(&mut runner, 24));
        assert!(!pad_releases(&after).is_empty(), "{mode:?}");
        assert_eq!(runner.held_keys.held_count(), 0, "{mode:?}");
    }
}
