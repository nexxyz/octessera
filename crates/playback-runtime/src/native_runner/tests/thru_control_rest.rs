//! Controls Notes Thru passed on go back to 0 on the channel a change leaves, as the keys do.

use super::midi_note_in::{keyboard_runner, MIDI_OUT_CHANNEL, MIDI_SLOT};
use super::*;
use crate::native_menu::{FactoryLoadKind, PlatformAction};
use crate::MidiControlChange;

/// A keyboard runner whose layer 2 passes a mod wheel at 77 and a held pedal on to the MIDI
/// Inst. slot's channel.
fn forwarding() -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.layers[2].link.activate.slot = MIDI_SLOT;
    for (controller, value) in [(1, 77), (64, 127)] {
        let change = MidiControlChange::parse(&[0xB2, controller, value]).unwrap();
        runner.send(change.into()).unwrap();
    }
    runner
}

/// The wheel and pedal `messages` put back at 0 on the forwarded channel.
fn rested(messages: Vec<RunnerMessage>) -> usize {
    messages
        .into_iter()
        .filter_map(|message| match message {
            RunnerMessage::MidiEvents { events } => Some(events),
            _ => None,
        })
        .flatten()
        .filter(|event| {
            matches!(
                event,
                MusicalEvent::Cc {
                    channel: MIDI_OUT_CHANNEL,
                    controller: 1 | 64,
                    value: 0
                }
            )
        })
        .count()
}

#[test]
fn a_tile_on_inst_channel_midi_or_type_change_puts_the_forwarded_wheel_and_pedal_back_at_0() {
    for key in [
        "layers.2.link.mapping.activate.slot".to_string(),
        format!("instruments.{MIDI_SLOT}.midi.channel"),
        format!("instruments.{MIDI_SLOT}.midi.enabled"),
        format!("instruments.{MIDI_SLOT}.type"),
    ] {
        let mut runner = forwarding();
        let place = |runner: &NativeRunner| {
            let slot = &runner.instruments[MIDI_SLOT];
            let live = runner.layers[2].link.activate.slot;
            (live, slot.kind, slot.midi_enabled, slot.midi_channel)
        };
        let before = place(&runner);
        runner.edit_menu_key(&key, 1).unwrap();
        if place(&runner) == before {
            runner.edit_menu_key(&key, -1).unwrap();
        }
        assert_ne!(place(&runner), before, "{key}");
        let messages = runner.messages_without_snapshot().unwrap();
        assert_eq!(rested(messages), 2, "{key}");
    }
}

#[test]
fn resetting_the_slot_puts_the_forwarded_wheel_and_pedal_back_at_0() {
    let mut runner = forwarding();
    runner
        .execute_menu_action(NativeMenuAction::ResetInstrument { index: MIDI_SLOT })
        .unwrap();
    let mut messages = confirm_current_dialog(&mut runner);
    messages.extend(runner.messages_without_snapshot().unwrap());
    assert_eq!(runner.instruments[MIDI_SLOT].kind, InstrumentType::None);
    assert_eq!(rested(messages), 2);
}

#[test]
fn a_factory_preset_on_the_slot_puts_the_forwarded_wheel_and_pedal_back_at_0() {
    let mut runner = forwarding();
    runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(
            PlatformAction::FactoryInstrumentLoad {
                kind: FactoryLoadKind::SynthPreset,
                slot: MIDI_SLOT,
                id: "organ".into(),
            },
        ))
        .unwrap();
    assert_eq!(runner.instruments[MIDI_SLOT].kind, InstrumentType::Synth);
    assert_eq!(rested(runner.messages_without_snapshot().unwrap()), 2);
}

#[test]
fn a_patch_load_puts_the_forwarded_wheel_and_pedal_back_at_0() {
    let mut runner = forwarding();
    let payload = runner.config_payload();
    runner.apply_config_payload(payload).unwrap();
    assert_eq!(rested(runner.messages_without_snapshot().unwrap()), 2);
}
