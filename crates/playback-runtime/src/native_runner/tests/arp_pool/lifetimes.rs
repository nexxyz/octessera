//! Every path that ends a layer's keys empties its Arp pools once, and nothing of them plays
//! after: Stop, Pause, Panic, a drain, an instrument's type or a row's instrument changing, the
//! Arp turned off and a patch load; Live Inst changing lets the live keys go.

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
    RowInstrument,
    ArpOff,
    PatchLoad,
}

impl Ender {
    const ALL: [Self; 8] = [
        Self::Stop,
        Self::Pause,
        Self::Panic,
        Self::GateClosed,
        Self::TypeChange,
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

/// Two tiles down in an Up pool, its first turns played.
fn held_pool() -> NativeRunner {
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    runner.menu.rebuild(runner.menu_config());
    press(&mut runner, 1);
    press(&mut runner, 2);
    assert_eq!(turns(&mut runner, 13).len(), 1);
    assert_eq!(arp_pool_keys(&runner, 0).len(), 2);
    runner
}

#[test]
fn every_path_that_ends_the_layers_keys_empties_its_pool_once() {
    for ender in Ender::ALL {
        let mut runner = held_pool();
        ender.end(&mut runner);
        assert!(arp_pool_keys(&runner, 0).is_empty(), "{ender:?}");
        runner.transport.transport = RuntimeTransportState::Playing;
        assert!(
            turns(&mut runner, 24).is_empty(),
            "{ender:?}: nothing of the pool plays after"
        );
        ender.end(&mut runner);
        assert!(arp_pool_keys(&runner, 0).is_empty(), "{ender:?} again");
    }
}

/// A Live Inst change lets the layer's live keys go from its pool, Notes In keys included, and
/// their later key-ups end nothing.
#[test]
fn a_live_inst_change_lets_the_live_keys_go_from_the_pool() {
    let mut runner = super::super::midi_note_in::keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.menu.rebuild(runner.menu_config());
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
