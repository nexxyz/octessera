//! Every path that ends a layer's keys empties its Arp pools once, and nothing of them plays
//! after: Stop, Pause, Panic, a drain, an instrument's type (mapped or by a factory preset of
//! another type) or a row's instrument changing, the Arp turned off and a patch load; Live Inst changing lets the live keys go.

use super::super::midi_note_in::send_note;
use super::*;

/// What empties the pools in each case.
#[derive(Clone, Copy, Debug)]
enum Ender {
    Stop,
    Pause,
    Panic,
    GateClosed,
    TypeChange,
    PresetOfAnotherType,
    RowInstrument,
    ArpOff,
    PatchLoad,
}

impl Ender {
    const ALL: [Self; 9] = [
        Self::Stop,
        Self::Pause,
        Self::Panic,
        Self::GateClosed,
        Self::TypeChange,
        Self::PresetOfAnotherType,
        Self::RowInstrument,
        Self::ArpOff,
        Self::PatchLoad,
    ];

    fn end(self, runner: &mut NativeRunner) {
        // A second write of the same value changes nothing, so its result is not asserted.
        let bind = |runner: &mut NativeRunner, key: &str, value: Value| {
            runner.apply_param_binding_value(key, value, &mut Default::default());
        };
        match self {
            Self::Stop => {
                runner.send(HostMessage::TransportStop).unwrap();
            }
            Self::Pause => {
                device_input(runner, json!({ "type": "button_s", "pressed": true }));
                assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
            }
            Self::Panic => {
                runner
                    .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
                    .unwrap();
            }
            Self::GateClosed => bind(
                runner,
                "layers.0.link.triggerProbabilityMode",
                json!("zero"),
            ),
            Self::TypeChange => bind(runner, "instruments.0.type", json!("fm")),
            Self::PresetOfAnotherType => {
                runner
                    .execute_confirmed_action(crate::native_menu::NativeMenuAction::PlatformEffect(
                        crate::native_menu::PlatformAction::FactoryInstrumentLoad {
                            kind: crate::native_menu::FactoryLoadKind::FmPreset,
                            slot: 0,
                            id: "bell".into(),
                        },
                    ))
                    .unwrap();
            }
            Self::RowInstrument => {
                runner
                    .edit_menu_key("layers.0.link.mapping.activate.slot", 1)
                    .unwrap();
            }
            Self::ArpOff => bind(runner, "layers.0.link.arp.mode", json!("none")),
            Self::PatchLoad => runner
                .apply_config_payload(runner.config_payload())
                .unwrap(),
        }
    }
}

/// Two tiles down in a pool in `mode`, its first turns played.
fn held_pool_in(mode: ArpMode) -> NativeRunner {
    let mut runner = arp_keys(mode, "1/16");
    runner.rebuild_menu();
    press(&mut runner, 1);
    press(&mut runner, 2);
    assert_eq!(turns(&mut runner, 13).len(), 1);
    assert_eq!(arp_pool_keys(&runner, 0).len(), 2);
    runner
}

fn held_pool() -> NativeRunner {
    held_pool_in(ArpMode::Up)
}

#[test]
fn every_path_that_ends_the_layers_keys_empties_its_pool_once() {
    for (mode, ender) in [ArpMode::Up, ArpMode::Custom]
        .into_iter()
        .flat_map(|mode| Ender::ALL.map(|ender| (mode, ender)))
    {
        let mut runner = held_pool_in(mode);
        ender.end(&mut runner);
        assert!(arp_pool_keys(&runner, 0).is_empty(), "{mode:?} {ender:?}");
        if matches!(ender, Ender::Pause) {
            // Keys still down would play again from the first step after it.
            release(&mut runner, 1);
            release(&mut runner, 2);
        }
        runner.transport.transport = RuntimeTransportState::Playing;
        assert!(
            turns(&mut runner, 24).is_empty(),
            "{mode:?} {ender:?}: nothing of the pool plays after"
        );
        ender.end(&mut runner);
        assert!(
            arp_pool_keys(&runner, 0).is_empty(),
            "{mode:?} {ender:?} again"
        );
    }
}

/// Every pitched Custom turn, before and after the Mode leaves Custom while keys are down, plays
/// its Gate and ends by itself, so a step's shifted note never waits for an Off that names it.
#[test]
fn custom_turns_end_by_themselves_when_the_mode_leaves_custom() {
    let mut runner = held_pool_in(ArpMode::Custom);
    let mut lengths = Vec::new();
    for mode in ["up", "custom", "none"] {
        lengths.extend(
            routed_events(&internal_pulses(&mut runner, 12), false)
                .into_iter()
                .filter_map(|event| match event {
                    MusicalEvent::NoteOn { duration_ms, .. } => Some(duration_ms),
                    _ => None,
                }),
        );
        runner.apply_param_binding_value(
            "layers.0.link.arp.mode",
            json!(mode),
            &mut Default::default(),
        );
    }
    assert!(lengths.len() >= 4, "{lengths:?}");
    assert!(lengths.iter().all(Option::is_some), "{lengths:?}");
    assert!(
        arp_pool_keys(&runner, 0).is_empty(),
        "Mode none drains the layer"
    );
}

/// A Live Inst change lets the layer's live keys go from its pool, Notes In keys included, and
/// their later key-ups end nothing.
#[test]
fn a_live_inst_change_lets_the_live_keys_go_from_the_pool() {
    let mut runner = super::super::midi_note_in::keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.rebuild_menu();
    send_note(&mut runner, [0x90, 60, 90]);
    send_note(&mut runner, [0x90, 64, 90]);
    assert_eq!(arp_pool_keys(&runner, 0).len(), 2);
    runner.edit_menu_key("layers.0.link.liveInst", 1).unwrap();
    assert!(arp_pool_keys(&runner, 0).is_empty());
    assert!(turns(&mut runner, 24).is_empty());
    assert!(musical_note_ons(&send_note(&mut runner, [0x80, 60, 0])).is_empty());
}

/// A key's Off always takes it out, a finger's key-up and a keyboard's key-up included.
#[test]
fn every_key_up_takes_its_key_out_of_the_pool() {
    let mut runner = held_pool();
    release(&mut runner, 1);
    release(&mut runner, 2);
    turns(&mut runner, 12);
    assert!(arp_pool_keys(&runner, 0).is_empty(), "the tiles' Offs");

    let mut runner = arp_keys(ArpMode::Up, "1/16");
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": "immediate" }),
            None,
        )
        .unwrap();
    press(&mut runner, 1);
    assert_eq!(arp_pool_keys(&runner, 0).len(), 1, "a finger down");
    release(&mut runner, 1);
    assert!(arp_pool_keys(&runner, 0).is_empty(), "its finger-up");
}

/// Cloning an instrument leaves every pool alone; resetting one takes only its own keys out.
#[test]
fn clone_keeps_the_pools_and_reset_drops_only_its_slots_keys() {
    let mut runner = held_pool();
    put_arp_key(&mut runner, 0, 1, 70);
    runner.instruments[5] = NativeInstrumentSlot::reset(5);
    runner.instruments[5].kind = InstrumentType::None;
    let _ = runner
        .execute_menu_action(crate::native_menu::NativeMenuAction::CloneInstrument { index: 3 });
    confirm_current_dialog(&mut runner);
    assert_eq!(arp_pool_keys(&runner, 0).len(), 3, "a clone ends nothing");
    assert!(!turns(&mut runner, 12).is_empty());

    let _ = runner
        .execute_menu_action(crate::native_menu::NativeMenuAction::ResetInstrument { index: 1 });
    confirm_current_dialog(&mut runner);
    let left = arp_pool_keys(&runner, 0);
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(left.iter().all(|(slot, _)| *slot == 0), "{left:?}");
}

/// A Bounce key taken out of the pool without a release, as a pad restamp (`drop_arp_notes`) or
/// Pause keeping only the live keys (`keep_arp_keys`) does, keeps the pattern's place as its
/// release would, so no note plays twice in a row.
#[test]
fn bounce_keeps_its_place_when_a_key_leaves_without_a_release() {
    for (pulses, leaves) in [(35, 3), (35, 4), (47, 4), (47, 1)] {
        let heard = |how: usize| {
            let mut runner = arp_keys(ArpMode::Bounce, "1/16");
            for x in [1, 2, 3, 4] {
                press(&mut runner, x);
            }
            let mut played = turns(&mut runner, pulses);
            let before = played.len();
            let note = row_notes()[leaves - 1];
            match how {
                0 => release(&mut runner, leaves),
                1 => runner.drop_arp_notes(|press| press.key.note == note),
                _ => runner.keep_arp_keys(|_, press| press.key.note != note),
            }
            played.extend(turns(&mut runner, 24));
            (notes(&played), before)
        };
        let (released, _) = heard(0);
        assert_eq!(heard(1).0, released, "dropped {leaves} after {pulses}");
        let (kept, before) = heard(2);
        assert!(
            kept.len() > before,
            "kept all but {leaves} after {pulses}: {kept:?}"
        );
        assert_eq!(
            kept[..released.len().min(kept.len())],
            released[..released.len().min(kept.len())],
            "kept all but {leaves} after {pulses}"
        );
    }
}
