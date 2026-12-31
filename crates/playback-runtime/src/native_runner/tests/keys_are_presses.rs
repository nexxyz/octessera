//! A Notes In key is a press of its tile: a script of keys at a finger's intensity plays and saves
//! what the same fingers on the tiles those keys choose do, in every behavior and on every kind of
//! instrument, Arp, stamps, scan and X and Y Slots included. Who holds a tile then makes no
//! difference to when it is let go: fingers, keys and the pedal.

use super::midi_note_in::{keyboard_runner, press_play, recorded_events, send_note};
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumPad;
use crate::MidiControlChange;
use platform_core::DEFAULT_TILE_INTENSITY;

const KINDS: [InstrumentType; 7] = [
    InstrumentType::Synth,
    InstrumentType::Sampler,
    InstrumentType::Drum,
    InstrumentType::Midi,
    InstrumentType::Fm,
    InstrumentType::MidiDrum,
    InstrumentType::Pluck,
];

/// What a script plays on layer 1: a behavior on an instrument, and the `options` bits that turn on
/// its Arp, its stamps, its scan, Note Preview and the transport. A scanned Sequencer turns its
/// pages under the one the hands prepare.
#[derive(Clone, Copy, Debug)]
struct Setup {
    behavior: NativeBehavior,
    kind: InstrumentType,
    options: u32,
    /// Whether velocities count: many worlds give a tile an intensity of its own, which a finger's
    /// Note Preview plays and a key's velocity takes the place of.
    velocities: bool,
}

impl Setup {
    fn has(self, option: u32) -> bool {
        self.options >> option & 1 == 1
    }

    fn runner(self) -> NativeRunner {
        let mut runner = keyboard_runner(self.behavior.id());
        let instrument = &mut runner.instruments[0];
        instrument.kind = self.kind;
        instrument.midi_enabled = true;
        instrument.midi_drum.settings.enabled = true;
        let pads = [(3, 0), (1, 2), (6, 5), (3, 6)];
        instrument.midi_drum.assignments = (36..)
            .zip(pads)
            .map(|(note, (x, y))| NativeMidiDrumPad {
                pad: Pad::of_tile(x, y),
                note,
                velocity: 90,
            })
            .collect();
        for (voice, (x, y)) in pads.into_iter().enumerate() {
            runner.handle_sample_assignment_grid_press(0, voice, x, y);
        }
        let assigned = (0..).zip(pads);
        let assigned = assigned.map(|(voice, (x, y))| json!({ "x": x, "y": y, "voice": voice }));
        assign_drum_pads(&mut runner.instruments[0], Value::Array(assigned.collect()));
        let link = &mut runner.layers[0].link;
        link.note_preview = self.has(3);
        if self.has(0) {
            link.arp.mode = ArpMode::Up;
        }
        if self.has(1) {
            link.stamp_every_tile("1/2", 2);
        }
        link.scan_mode = if self.has(2) {
            ScanMode::Scanning
        } else {
            ScanMode::None
        };
        runner.refresh_all_layer_links();
        for (axis, slot) in [(ModulationAxis::X, 1), (ModulationAxis::Y, 2)] {
            let mods = &mut runner.layers[0].param_mods;
            let binding = NativeParamBinding {
                key: format!("instruments.{slot}.mixer.volume"),
                ..volume_binding()
            };
            mods.slots_mut(axis)[0] = Some(binding);
        }
        if self.behavior == NativeBehavior::Sequencer && self.has(2) {
            // Low, Med and High are intensities of the tile's own, which Note Preview plays.
            let levels = if self.has(3) {
                "on_off"
            } else {
                "low_med_high"
            };
            let engine = &mut runner.layers[0].engine;
            for (key, value) in [
                ("levelMode", json!(levels)),
                ("pagesX", json!(2)),
                ("advanceSteps", json!(1)),
                ("prepare", json!(true)),
            ] {
                assert!(engine.set_behavior_setting(key, &value), "{key}");
            }
        }
        if self.has(4) {
            press_play(&mut runner);
        }
        runner.messages_without_snapshot().unwrap();
        runner
    }

    /// What `messages` send, for comparing.
    fn sent(self, messages: &[RunnerMessage]) -> Vec<String> {
        let mut sent = sent(messages);
        if !self.velocities {
            for event in &mut sent {
                if let Some((before, after)) = event.split_once("velocity: ") {
                    let after = after.trim_start_matches(|digit: char| digit.is_ascii_digit());
                    *event = format!("{before}{after}");
                }
            }
        }
        sent
    }

    /// Notes whose keys find tiles and pads, and some that find none.
    fn note(self, draw: u32) -> u8 {
        if self.kind.plays_pads() {
            34 + (draw % 12) as u8
        } else {
            30 + (draw % 76) as u8
        }
    }
}

/// Everything `messages` sends to an instrument, internal or MIDI, in order.
fn sent(messages: &[RunnerMessage]) -> Vec<String> {
    let mut sent = Vec::new();
    for message in messages {
        match message {
            RunnerMessage::MusicalEvents { events } => {
                sent.extend(events.iter().map(|event| format!("audio {event:?}")));
            }
            RunnerMessage::MidiEvents { events } => {
                sent.extend(events.iter().map(|event| format!("midi {event:?}")));
            }
            RunnerMessage::PadEvents { events } => {
                sent.extend(events.iter().map(|event| format!("pad {event:?}")));
            }
            RunnerMessage::SequencedOffset { .. } | RunnerMessage::AudioCommands { .. } => {
                sent.push(format!("{message:?}"));
            }
            _ => {}
        }
    }
    sent
}

fn finger(runner: &mut NativeRunner, tile: usize, down: bool) -> Vec<RunnerMessage> {
    let kind = if down { "grid_press" } else { "grid_release" };
    let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
    device_input(runner, json!({ "type": kind, "x": x, "y": y }))
}

fn pedal(runner: &mut NativeRunner, value: u8) -> Vec<RunnerMessage> {
    cc(runner, 64, value)
}

fn cc(runner: &mut NativeRunner, controller: u8, value: u8) -> Vec<RunnerMessage> {
    let change = MidiControlChange::parse(&[0xB0, controller, value]).unwrap();
    runner.send(change.into()).unwrap()
}

/// The tile the key `note` holds on layer 1.
fn tile_of(runner: &NativeRunner, note: u8) -> Option<usize> {
    let mut down = runner.tile_holders.keys_down(0);
    down.find_map(|(key, tile)| (key == note).then_some(tile))
}

/// Plays `setup` with keys on one runner and with fingers on the tiles they choose on another, both
/// on one clock, as an Arp turns by it while the transport is stopped, and returns how many presses found a tile.
fn plays_alike(setup: Setup, seed: u32) -> usize {
    let mut keys = setup.runner();
    let mut fingers = setup.runner();
    let mut state = seed.wrapping_mul(0x9E37_79B9) | 1;
    let mut draw = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state >> 3
    };
    let mut down: Vec<u8> = Vec::new();
    let mut presses = 0;
    let start = Instant::now();
    for move_index in 0..32 {
        let now = start + Duration::from_millis(40) * move_index;
        for runner in [&mut keys, &mut fingers] {
            runner.display.transients.set_test_now(now);
        }
        let what = format!("{setup:?}, seed {seed}, move {move_index}");
        let lift = !down.is_empty() && (down.len() > 5 || draw() % 2 == 0);
        let (by_key, by_finger) = if lift {
            let note = down.swap_remove(draw() as usize % down.len());
            let tile = tile_of(&keys, note);
            let by_key = send_note(&mut keys, [0x80, note, 0]);
            let left = tile.filter(|tile| !keys.tile_holders.holds(0, *tile));
            let by_finger = left.map(|tile| finger(&mut fingers, tile, false));
            (by_key, by_finger)
        } else {
            let note = setup.note(draw());
            if down.contains(&note) {
                continue;
            }
            down.push(note);
            let by_key = send_note(&mut keys, [0x90, note, DEFAULT_TILE_INTENSITY]);
            let tile = tile_of(&keys, note);
            presses += usize::from(tile.is_some());
            (by_key, tile.map(|tile| finger(&mut fingers, tile, true)))
        };
        assert_eq!(
            setup.sent(&by_key),
            setup.sent(&by_finger.unwrap_or_default()),
            "{what}"
        );
        if setup.has(4) {
            let pulses = draw() % 9;
            let by_key = pulse_by_pulse(&mut keys, pulses);
            let by_finger = pulse_by_pulse(&mut fingers, pulses);
            assert_eq!(
                setup.sent(&by_key),
                setup.sent(&by_finger),
                "{what}: the clock"
            );
        }
    }
    let saved = |runner: &NativeRunner| runner.patch_payload().unwrap();
    assert_eq!(saved(&keys), saved(&fingers), "{setup:?}, seed {seed}");
    presses
}

#[test]
fn keys_play_and_save_what_fingers_on_their_tiles_do_in_every_behavior() {
    for (index, behavior) in NativeBehavior::ALL.into_iter().enumerate() {
        let presses = (0..4).map(|round| {
            let setup = Setup {
                behavior,
                kind: KINDS[(index + round) % KINDS.len()],
                options: [0b11000, 0b10101, 0b01010, 0b11111][round],
                velocities: round == 1,
            };
            plays_alike(setup, (index * 4 + round) as u32 + 1)
        });
        assert!(presses.sum::<usize>() > 20, "{behavior:?}");
    }
}

#[test]
fn keys_play_and_save_what_fingers_on_their_tiles_do_on_every_instrument() {
    for (index, kind) in KINDS.into_iter().enumerate() {
        for options in 0..32 {
            for behavior in [
                NativeBehavior::Keys,
                NativeBehavior::Looper,
                NativeBehavior::Sequencer,
            ] {
                let setup = Setup {
                    behavior,
                    kind,
                    options,
                    velocities: true,
                };
                plays_alike(setup, (index * 32) as u32 + options + 500);
            }
        }
    }
}

/// The note layer 1 plays on `tile` with a key of its own.
fn note_of(tile: usize) -> u8 {
    super::midi_note_in::LOWEST_KEY + tile as u8
}

fn note_offs(messages: &[RunnerMessage]) -> usize {
    let events = routed_events(messages, false);
    let off = |event: &&MusicalEvent| matches!(event, MusicalEvent::NoteOff { .. });
    events.iter().filter(off).count()
}

/// A finger and a key on one tile: whoever lets go first ends nothing, the other does, and with
/// the pedal down neither does until it comes up.
#[test]
fn a_tile_a_finger_and_a_key_hold_goes_with_the_last_of_them() {
    const TILE: usize = 18;
    for finger_first in [true, false] {
        for sustained in [false, true] {
            let case = format!("finger first {finger_first}, pedal {sustained}");
            let mut runner = keyboard_runner("keys");
            if sustained {
                pedal(&mut runner, 127);
            }
            finger(&mut runner, TILE, true);
            send_note(&mut runner, [0x90, note_of(TILE), 90]);
            let mut let_go = |by_finger: bool| match by_finger {
                true => finger(&mut runner, TILE, false),
                false => send_note(&mut runner, [0x80, note_of(TILE), 0]),
            };
            assert_eq!(note_offs(&let_go(finger_first)), 0, "{case}");
            let last = note_offs(&let_go(!finger_first));
            assert_eq!(last, usize::from(!sustained), "{case}");
            assert_eq!(
                note_offs(&pedal(&mut runner, 0)),
                usize::from(sustained),
                "{case}"
            );
            assert!(runner.held_keys.held(0).is_empty(), "{case}");
        }
    }
}

/// The pedal keeps a tile a finger let go down on a Drum and a Sampler too, whose Hold pads sound
/// on until it comes up.
#[test]
fn the_pedal_keeps_a_fingers_tile_down_on_every_instrument() {
    for kind in KINDS {
        let setup = Setup {
            behavior: NativeBehavior::Keys,
            kind,
            options: 0,
            velocities: true,
        };
        let mut runner = setup.runner();
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        pedal(&mut runner, 127);
        assert!(!sent(&finger(&mut runner, 3, true)).is_empty(), "{kind:?}");
        let up = finger(&mut runner, 3, false);
        assert!(sent(&up).is_empty(), "{kind:?}: {up:?}");
        assert!(runner.tile_holders.holds(0, 3), "{kind:?}");
        let up = pedal(&mut runner, 0);
        // A Drum, a MIDI Drum and a Plucked ring out by themselves.
        if runner.instruments[0].kind.strikes() || kind == InstrumentType::MidiDrum {
            continue;
        }
        assert!(!sent(&up).is_empty(), "{kind:?}: the pedal lets it go");
    }
}

/// Stop silences what sounds and leaves hands and foot where they are: the pedal still holds after
/// it, and its tile goes when it comes up.
#[test]
fn stop_leaves_the_pedal_and_the_tiles_it_holds_down() {
    let mut runner = keyboard_runner("keys");
    press_play(&mut runner);
    pedal(&mut runner, 127);
    send_note(&mut runner, [0x90, 60, 90]);
    send_note(&mut runner, [0x80, 60, 0]);
    let tile = 60 - note_of(0) as usize;
    runner.send(HostMessage::TransportStop).unwrap();
    assert!(runner.held_keys.held(0).is_empty());
    assert!(runner.tile_holders.holds(0, tile));
    send_note(&mut runner, [0x90, 62, 90]);
    let up = send_note(&mut runner, [0x80, 62, 0]);
    assert_eq!(note_offs(&up), 0, "the pedal is still down");
    assert_eq!(note_offs(&pedal(&mut runner, 0)), 1);
    assert!(!runner.tile_holders.holds(0, tile));
}

/// All Notes Off and Reset All Controllers let go of what the keyboard and its pedal hold, but for
/// the tiles a finger is on.
#[test]
fn a_keyboards_all_notes_off_leaves_a_fingers_tile_down() {
    for controller in [123, 120, 121] {
        let mut runner = keyboard_runner("keys");
        pedal(&mut runner, 127);
        finger(&mut runner, 5, true);
        send_note(&mut runner, [0x90, note_of(5), 90]);
        send_note(&mut runner, [0x90, note_of(9), 90]);
        send_note(&mut runner, [0x80, note_of(9), 0]);
        cc(&mut runner, controller, 0);
        assert!(runner.tile_holders.holds(0, 5), "{controller}");
        assert!(!runner.tile_holders.holds(0, 9), "{controller}");
        assert_eq!(runner.held_keys.held(0), [note_of(5)], "{controller}");
        send_note(&mut runner, [0x80, note_of(5), 0]);
        assert_eq!(note_offs(&finger(&mut runner, 5, false)), 1, "{controller}");
    }
}

/// Panic lets go of every tile, so a key whose key-up never came holds nothing afterwards.
#[test]
fn panic_lets_every_tile_go() {
    let mut runner = keyboard_runner("keys");
    pedal(&mut runner, 127);
    finger(&mut runner, 5, true);
    send_note(&mut runner, [0x92, 60, 90]);
    super::in_place_menu_actions::confirm_key(&mut runner, "midi.panic");
    assert_eq!(runner.tile_holders, Default::default());
    assert!(sent(&finger(&mut runner, 5, false)).is_empty());
    finger(&mut runner, 5, true);
    assert_eq!(note_offs(&finger(&mut runner, 5, false)), 1);
}

/// Two keys on one tile are two presses and one release, on the Looper as anywhere.
#[test]
fn a_looper_records_two_keys_on_one_tile_as_two_presses_and_one_release() {
    let mut runner = keyboard_runner("looper");
    let link = &mut runner.layers[0].link;
    (link.scale, link.root) = ("major".into(), "C".into());
    runner.refresh_all_layer_links();
    press_play(&mut runner);
    for message in [[0x90, 60, 90], [0x90, 61, 80], [0x80, 60, 0], [0x80, 61, 0]] {
        send_note(&mut runner, message);
    }
    let events = recorded_events(&runner, 0);
    let kinds = events.iter().map(|event| event["kind"].as_str().unwrap());
    assert_eq!(kinds.collect::<Vec<_>>(), ["press", "press", "release"]);
    assert!(events
        .iter()
        .all(|event| event["tile"] == events[0]["tile"]));
}

/// Clear Loop while a pressed key's Off still waits in its stamp: the loop is empty, the key plays
/// on under its key and ends with it.
#[test]
fn clear_loop_under_a_held_key_leaves_it_to_its_key_up() {
    let mut runner = keyboard_runner("looper");
    runner.layers[0].link.stamp_every_tile("1/2", 1);
    runner.refresh_all_layer_links();
    press_play(&mut runner);
    send_note(&mut runner, [0x90, 60, 90]);
    pulse_by_pulse(&mut runner, 24);
    send_note(&mut runner, [0x80, 60, 0]);
    send_note(&mut runner, [0x90, 60, 90]);
    super::in_place_menu_actions::press_key(&mut runner, "layers.0.build.looper.clearLoop");
    assert!(runner.tile_holders.holds(0, 24));
    assert_eq!(runner.held_keys.held(0), [60]);
    send_note(&mut runner, [0x80, 60, 0]);
    pulse_by_pulse(&mut runner, 96);
    assert!(runner.held_keys.held(0).is_empty());
    assert!(!runner.tile_holders.holds(0, 24));
}

/// Each key press steps a Sequencer's tile on as a finger does, in both its press modes, and lets
/// nothing change on its release.
#[test]
fn a_key_steps_a_sequencers_tile_through_its_levels() {
    for (levels, steps) in [("low_med_high", 4), ("on_off", 2)] {
        let mut runner = keyboard_runner("sequencer");
        let engine = &mut runner.layers[0].engine;
        assert!(engine.set_behavior_setting("levelMode", &json!(levels)));
        let lit = |runner: &NativeRunner| runner.layers[0].engine.model().unwrap().tiles[24];
        for step in 1..=steps {
            send_note(&mut runner, [0x90, 60, 90]);
            send_note(&mut runner, [0x80, 60, 0]);
            assert_eq!(lit(&runner), step < steps, "{levels}, press {step}");
        }
    }
}

/// A Tile On Inst turned while a key is down and the transport stopped leaves nothing sounding
/// after the key-up.
#[test]
fn a_tile_on_inst_moved_while_stopped_leaves_no_note_hanging() {
    let mut runner = keyboard_runner("keys");
    send_note(&mut runner, [0x90, 60, 90]);
    runner
        .edit_menu_key("layers.0.link.mapping.activate.slot", 1)
        .unwrap();
    assert_ne!(runner.layers[0].link.activate.slot, 0);
    send_note(&mut runner, [0x80, 60, 0]);
    pulse_by_pulse(&mut runner, 2);
    assert!((0..8).all(|slot| runner.held_keys.held(slot).is_empty()));
    assert!(runner.live_key_tiles().next().is_none());
}
