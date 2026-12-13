//! A MIDI Inst. sharing its channel with a MIDI Drum has its Arp turns struck; the key's release
//! still ends the struck turn after the drum moves to another channel while the key is held.

use super::super::midi_note_in::{keyboard_runner, midi};
use super::*;
use crate::native_runner::ArpSpeed;

const INST: usize = 0;
const DRUM: usize = 1;

fn shared_channel_runner() -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    let inst = &mut runner.instruments[INST];
    inst.kind = InstrumentType::Midi;
    inst.midi_enabled = true;
    inst.midi_channel = 10;
    inst.note_behavior = NoteBehavior::Hold;
    let drum = &mut runner.instruments[DRUM];
    drum.kind = InstrumentType::MidiDrum;
    drum.midi_drum.settings.enabled = true;
    drum.midi_drum.settings.channel = 10;
    let link = &mut runner.layers[0].link;
    link.live_slot = INST;
    link.arp.mode = ArpMode::Up;
    link.arp.speed = ArpSpeed::from_wire_name("1/16").unwrap();
    runner.rebuild_menu();
    runner.refresh_active_mapping_config();
    runner
}

#[test]
fn a_struck_turns_key_up_ends_it_after_the_shared_drum_channel_moves() {
    let mut runner = shared_channel_runner();
    let mut played = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    played.extend(internal_pulses(&mut runner, 6));
    let struck = midi(&played);
    let Some(MusicalEvent::NoteOn { channel, note, .. }) = struck.first().cloned() else {
        panic!("the turn strikes the MIDI Inst.: {struck:?}");
    };
    let key = format!("instruments.{DRUM}.midiDrum.channel");
    assert!(runner.menu.set_number_value_for_key(&key, 11));
    runner.apply_or_schedule_menu_key(&key).unwrap();
    assert_eq!(runner.instruments[DRUM].midi_drum.settings.channel, 11);

    let released = midi(&device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    ));
    assert!(
        released.contains(&MusicalEvent::NoteOff { channel, note }),
        "the key-up ends the struck turn: {released:?}"
    );
}
