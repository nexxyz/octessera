use super::bound_behavior_actions::select_layer;
use super::device_config_apply::{board_runner, reload_system_payload, save_setting_payload};
use super::*;
use crate::native_help::resolve_native_help;
use crate::tests::support::FakeHost;
use crate::{HostMessage, PlaybackRuntime, RuntimeConfig};

const SEND_TO_MIDI: &str = "midi.sendInstruments";
const MIDI_CHANNEL: u8 = 5;

struct Rig {
    runtime: PlaybackRuntime,
    runner: NativeRunner,
    host: FakeHost,
}

impl Rig {
    fn new(kind: &str) -> Self {
        let mut runner = NativeRunner::new(NativeRunnerConfig {
            behavior_id: "keys".into(),
            ..NativeRunnerConfig::default()
        })
        .unwrap();
        runner.instruments[0].kind = InstrumentType::from_wire_name(kind).unwrap();
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        runner.instruments[0].midi_enabled = kind == "midi";
        runner.instruments[0].midi_channel = MIDI_CHANNEL + 1;
        runner.layers[0]
            .link
            .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
            .enabled = true;
        runner.test_set_midi_enabled(true);
        runner.midi.clock_out_enabled = true;
        runner.midi.output_id = Some("out-1".into());
        runner.transport.transport = RuntimeTransportState::Playing;
        runner.rebuild_menu();
        runner.refresh_all_layer_links();
        let mut rig = Self {
            runtime: PlaybackRuntime::new(RuntimeConfig::default()),
            runner,
            host: FakeHost::default(),
        };
        rig.input(json!({ "type": "other" }));
        rig.take_midi();
        rig
    }

    fn input(&mut self, input: Value) {
        self.runtime
            .dispatch_host_message(
                HostMessage::DeviceInput {
                    input,
                    request_snapshot: None,
                },
                &mut self.runner,
                &mut self.host,
            )
            .unwrap();
    }

    fn press_tile(&mut self) {
        self.input(json!({ "type": "grid_press", "x": 2, "y": 3 }));
    }

    fn release_tile(&mut self) {
        self.input(json!({ "type": "grid_release", "x": 2, "y": 3 }));
    }

    fn toggle_mute(&mut self) {
        self.input(json!({ "type": "button_fn", "pressed": true }));
        self.input(json!({ "type": "grid_press", "x": GRID_WIDTH - 1, "y": 0 }));
        self.input(json!({ "type": "grid_release", "x": GRID_WIDTH - 1, "y": 0 }));
        self.input(json!({ "type": "button_fn", "pressed": false }));
        assert_eq!(
            self.runner.active_play_mode,
            ActivePlayMode::Page(PlayMode::Mix)
        );
        self.input(json!({ "type": "grid_press", "x": 0, "y": 0 }));
        self.input(json!({ "type": "grid_release", "x": 0, "y": 0 }));
        self.input(json!({ "type": "button_fn", "pressed": true }));
        self.input(json!({ "type": "grid_press", "x": 0, "y": 0 }));
        self.input(json!({ "type": "grid_release", "x": 0, "y": 0 }));
        self.input(json!({ "type": "button_fn", "pressed": false }));
        assert_eq!(self.runner.active_play_mode, ActivePlayMode::None);
    }

    fn turn_send_to_midi(&mut self, delta: i8) {
        assert!(self.runner.menu.focus_item_key(SEND_TO_MIDI));
        self.runner.menu.state.editing = true;
        self.input(json!({ "type": "encoder_turn", "delta": delta, "id": "main" }));
    }

    fn take_midi(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.host.midi_messages)
    }

    fn internal_note(&self) -> u8 {
        self.host
            .musical_events
            .iter()
            .find_map(|event| match event {
                MusicalEvent::NoteOn { note, .. } => Some(*note),
                _ => None,
            })
            .expect("the tile should play an internal note")
    }
}

fn notes(messages: &[Vec<u8>]) -> Vec<Vec<u8>> {
    messages
        .iter()
        .filter(|message| matches!(message.first(), Some(status) if status & 0xE0 == 0x80))
        .cloned()
        .collect()
}

/// The CC 74s channel 1 got.
fn cutoffs(messages: Vec<Vec<u8>>) -> Vec<u8> {
    let cutoffs = messages.iter().filter(|message| message[..2] == [0xB0, 74]);
    cutoffs.map(|message| message[2]).collect()
}

/// Send MIDI off again gives the gear that heard an internal slot's copy its filter back, and on again
/// the one the lane still holds.
#[test]
fn send_midi_off_gives_the_copys_gear_its_filter_back() {
    let mut rig = Rig::new("synth");
    rig.turn_send_to_midi(1);
    rig.press_tile();
    let held = cutoffs(rig.take_midi());
    assert_eq!(held.len(), 1);
    rig.turn_send_to_midi(-1);
    assert_eq!(cutoffs(rig.take_midi()), [64]);
    rig.turn_send_to_midi(1);
    assert_eq!(cutoffs(rig.take_midi()), held);
}

/// Muting an internal instrument gives the gear that hears its copy the filter back, and unmuting the
/// one the lane still holds; with Send MIDI at MIDI neither sends any.
#[test]
fn a_mute_gives_the_copys_gear_its_filter_back() {
    let mut rig = Rig::new("synth");
    rig.press_tile();
    rig.toggle_mute();
    rig.toggle_mute();
    assert_eq!(cutoffs(rig.take_midi()), [0; 0]);

    let mut rig = Rig::new("synth");
    rig.turn_send_to_midi(1);
    rig.runner.menu.state.editing = false;
    rig.press_tile();
    let held = cutoffs(rig.take_midi());
    assert_eq!(held.len(), 1);
    rig.toggle_mute();
    assert!(rig.runner.instrument_muted(0));
    assert_eq!(cutoffs(rig.take_midi()), [64]);
    rig.toggle_mute();
    assert_eq!(cutoffs(rig.take_midi()), held);
}

#[test]
fn midi_inst_keeps_internal_notes_and_controls_off_midi_out_but_sends_clock() {
    let mut rig = Rig::new("synth");
    assert_eq!(rig.runtime.config().midi_out_internal_channels, 0);

    rig.press_tile();
    rig.release_tile();
    let sent = rig.take_midi();
    assert!(!rig.host.musical_events.is_empty());
    assert_eq!(notes(&sent), Vec::<Vec<u8>>::new());
    assert!(
        !sent.iter().any(|message| message[0] & 0xF0 == 0xB0),
        "an internal slot sends no filter CC to MIDI out: {sent:?}"
    );

    rig.runtime
        .advance(500, &mut rig.runner, &mut rig.host)
        .unwrap();
    assert!(rig.take_midi().contains(&vec![0xF8]));
}

#[test]
fn midi_inst_still_sends_midi_instrument_notes() {
    let mut rig = Rig::new("midi");
    rig.press_tile();
    rig.release_tile();
    let sent = notes(&rig.take_midi());
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0][0], 0x90 | MIDI_CHANNEL);
    assert_eq!(sent[1], vec![0x80 | MIDI_CHANNEL, sent[0][1], 64]);
}

#[test]
fn all_inst_mirrors_internal_notes_on_their_slot_channel() {
    let mut rig = Rig::new("synth");
    rig.turn_send_to_midi(1);
    assert_eq!(rig.runner.midi.send_instruments, MidiSendInstruments::All);
    assert_eq!(
        rig.runtime.config().midi_out_internal_channels,
        (1 << INSTRUMENT_COUNT) - 1
    );

    rig.press_tile();
    rig.release_tile();
    let note = rig.internal_note();
    let sent = notes(&rig.take_midi());
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0][..2], [0x90, note]);
    assert_eq!(sent[1], vec![0x80, note, 64]);
}

#[test]
fn switching_to_midi_inst_ends_each_held_mirrored_note_once() {
    let mut rig = Rig::new("synth");
    rig.turn_send_to_midi(1);
    rig.press_tile();
    let note = rig.internal_note();
    assert_eq!(notes(&rig.take_midi()).len(), 1);

    rig.turn_send_to_midi(-1);
    assert_eq!(rig.runner.midi.send_instruments, MidiSendInstruments::Midi);
    assert_eq!(notes(&rig.take_midi()), vec![vec![0x80, note, 64]]);

    rig.release_tile();
    assert_eq!(notes(&rig.take_midi()), Vec::<Vec<u8>>::new());
}

#[test]
fn muting_an_internal_slot_ends_its_held_copy_once_and_sends_no_new_ones() {
    let mut rig = Rig::new("synth");
    rig.turn_send_to_midi(1);
    rig.press_tile();
    let note = rig.internal_note();
    assert_eq!(notes(&rig.take_midi()).len(), 1);

    rig.toggle_mute();
    assert!(rig.runner.instrument_muted(0));
    assert_eq!(notes(&rig.take_midi()), vec![vec![0x80, note, 64]]);
    rig.release_tile();
    rig.press_tile();
    rig.release_tile();
    assert!(rig.host.musical_events.len() > 2);
    assert_eq!(notes(&rig.take_midi()), Vec::<Vec<u8>>::new());

    rig.toggle_mute();
    assert!(!rig.runner.instrument_muted(0));
    assert_eq!(notes(&rig.take_midi()), Vec::<Vec<u8>>::new());
    rig.press_tile();
    rig.release_tile();
    let sent = notes(&rig.take_midi());
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0][..2], [0x90, note]);
    assert_eq!(sent[1], vec![0x80, note, 64]);
}

#[test]
fn toggling_send_to_midi_leaves_held_midi_instrument_notes_alone() {
    let mut rig = Rig::new("midi");
    rig.press_tile();
    assert_eq!(notes(&rig.take_midi()).len(), 1);

    rig.turn_send_to_midi(1);
    rig.turn_send_to_midi(-1);
    assert_eq!(notes(&rig.take_midi()), Vec::<Vec<u8>>::new());

    rig.release_tile();
    let sent = notes(&rig.take_midi());
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0][0], 0x80 | MIDI_CHANNEL);
}

#[test]
fn send_to_midi_row_shows_its_help_and_survives_a_system_save() {
    let mut runner = board_runner(false);
    assert!(runner.menu.focus_item_key(SEND_TO_MIDI));
    assert_eq!(runner.menu.current_label(), Some("Send MIDI"));
    let help = resolve_native_help(&runner.menu.current_help_target().unwrap()).unwrap();
    assert_eq!(help.title, "Send MIDI");

    let saved = save_setting_payload(&mut runner, SEND_TO_MIDI, 1, "send-to-midi-save");
    assert_eq!(saved["runtimeConfig"]["midi"]["sendInstruments"], "all");

    let reloaded = reload_system_payload(saved);
    assert_eq!(reloaded.midi.send_instruments, MidiSendInstruments::All);
    assert_eq!(
        reloaded.menu.value_for_key(SEND_TO_MIDI).as_deref(),
        Some("all")
    );
}

/// Under Send MIDI `all`, Cutoff and Res lanes switched off on an internal slot send its copy
/// on MIDI out CC 74 and CC 71 back at 64, as a MIDI Inst. gets them.
#[test]
fn filter_lanes_switched_off_send_an_internal_slots_midi_copy_its_middle() {
    let mut rig = Rig::new("synth");
    rig.runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterResonance)
        .enabled = true;
    rig.runner.rebuild_menu();
    rig.turn_send_to_midi(1);
    rig.press_tile();
    rig.take_midi();
    for key in [
        "layers.0.link.x.filterCutoff.enabled",
        "layers.0.link.x.filterResonance.enabled",
    ] {
        assert!(rig.runner.menu.set_bool_value_for_key(key, false), "{key}");
        rig.runner.apply_or_schedule_menu_key(key).unwrap();
    }
    rig.input(json!({ "type": "other" }));
    let filter_ccs: Vec<Vec<u8>> = rig
        .take_midi()
        .into_iter()
        .filter(|message| message[0] == 0xB0 && matches!(message[1], 71 | 74))
        .collect();
    assert_eq!(filter_ccs, vec![vec![0xB0, 74, 64], vec![0xB0, 71, 64]]);
}

/// Under Send MIDI `all`, a Cutoff lane switched off leaves the internal slot's MIDI copy to the
/// value another layer's Cutoff lane plays there.
#[test]
fn a_filter_lane_switched_off_leaves_the_midi_copy_to_the_value_another_layer_plays() {
    let mut rig = Rig::new("synth");
    let other = &mut rig.runner.layers[1].link;
    other.activate.slot = 0;
    other.stable.slot = 0;
    other.deactivate.slot = 0;
    other
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
    rig.runner.refresh_all_layer_links();
    rig.runner.rebuild_menu();
    rig.turn_send_to_midi(1);
    rig.runner.menu.state.editing = false;
    select_layer(&mut rig.runner, 1);
    rig.input(json!({ "type": "grid_press", "x": 6, "y": 3 }));
    let stays = cutoffs(rig.take_midi());
    assert_eq!(stays.len(), 1);
    select_layer(&mut rig.runner, 0);
    rig.press_tile();
    assert_ne!(cutoffs(rig.take_midi()), stays);
    rig.runner.catch_up_menu();
    let key = "layers.0.link.x.filterCutoff.enabled";
    assert!(rig.runner.menu.set_bool_value_for_key(key, false));
    rig.runner.apply_or_schedule_menu_key(key).unwrap();
    rig.input(json!({ "type": "other" }));
    assert_eq!(cutoffs(rig.take_midi()), stays);
}

/// Under Send MIDI `all`, with no other lane on the copy's channel, a Cutoff lane switched off
/// has the engine forget the CC, and MIDI out gets the copy's 64 once.
#[test]
fn a_filter_lane_switched_off_sends_the_engine_a_forget_and_one_midi_copy_64() {
    let mut rig = Rig::new("synth");
    rig.turn_send_to_midi(1);
    rig.press_tile();
    rig.take_midi();
    rig.host.musical_events.clear();
    let key = "layers.0.link.x.filterCutoff.enabled";
    assert!(rig.runner.menu.set_bool_value_for_key(key, false));
    rig.runner.apply_or_schedule_menu_key(key).unwrap();
    rig.input(json!({ "type": "other" }));
    let slot_ccs: Vec<(u8, u8)> = rig
        .host
        .musical_events
        .iter()
        .filter_map(|event| match *event {
            MusicalEvent::Cc {
                channel: 0,
                controller: controller @ (71 | 74 | 135),
                value,
            } => Some((controller, value)),
            _ => None,
        })
        .collect();
    assert_eq!(slot_ccs, vec![(135, 74)]);
    let copies: Vec<Vec<u8>> = rig
        .take_midi()
        .into_iter()
        .filter(|message| message[0] & 0xF0 == 0xB0 && matches!(message[1], 71 | 74))
        .collect();
    assert_eq!(copies, vec![vec![0xB0, 74, 64]]);
}
