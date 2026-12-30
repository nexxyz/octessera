//! Note Off `cut` on a One-Shot Sampler or Drum under the Arp: whoever lets go ends every sound its
//! own turns struck that still rings, on every pad they came to, and no sound another struck.

use super::super::midi_note_in::{keyboard_runner, send_note};
use super::super::scan_events::{scan_runner, set_actions};
use super::*;

/// The lit grid rows, one note under X and Y Steps 0.
const SHORT: usize = 2;
const LONG: usize = 5;

/// What the pads do over `pulses` pulses, each pad's strike as its number, its end as the negative.
fn pads_heard(runner: &mut NativeRunner, pulses: u32) -> Vec<i32> {
    (0..pulses)
        .flat_map(|_| pads_of(&internal_pulses(runner, 1)))
        .collect()
}

fn pads_of(messages: &[RunnerMessage]) -> Vec<i32> {
    let events = pad_events(messages).into_iter();
    events
        .map(|event| match event {
            PadEvent::Hit(hit) => i32::from(hit.pad),
            PadEvent::Release { pad, .. } => -i32::from(pad),
        })
        .collect()
}

/// Slot 0 a One-Shot `kind` cut by note-offs, one sample or drum on each of `pads`.
fn one_sound_on(runner: &mut NativeRunner, kind: InstrumentType, pads: &[usize]) {
    let instrument = &mut runner.instruments[0];
    instrument.kind = kind;
    instrument.note_behavior = NoteBehavior::Oneshot;
    instrument.note_off_cuts = true;
    let assignments = pads
        .iter()
        .map(|pad| NativePadAssignment {
            pad: Pad::of_tile(pad % GRID_WIDTH, pad / GRID_WIDTH),
            voice: 0,
            level: None,
            tune_semis: 0,
            tune_cents: 0,
        })
        .collect::<Vec<_>>();
    std::sync::Arc::make_mut(&mut instrument.drum_pads).assignments = assignments.clone();
    instrument.sample_assignments = assignments;
}

/// A column scan over the first three tiles of one grid row, with `long` over the first six of
/// another too, On and Stays on note on, Off on note off, its Arp on Up at `speed`.
fn scanned_run(kind: InstrumentType, speed: &str, long: bool) -> NativeRunner {
    let mut runner = scan_runner("oneshot", &[]);
    for x in 0..3 {
        grid_tap(&mut runner, x, SHORT);
    }
    for x in (0..6).filter(|_| long) {
        grid_tap(&mut runner, x, LONG);
    }
    one_sound_on(&mut runner, kind, &(0..64).collect::<Vec<_>>());
    let link = &mut runner.layers[0].link;
    (link.x.pitch_steps, link.y.pitch_steps) = (0, 0);
    link.arp.mode = ArpMode::Up;
    link.arp.speed = ArpSpeed::from_wire_name(speed).unwrap();
    let actions = [
        TriggerAction::NoteOn,
        TriggerAction::NoteOn,
        TriggerAction::NoteOff,
    ];
    set_actions(&mut runner, 0, actions);
    runner
}

/// A Notes In key's or a finger's turns every 1/16 on Live Inst I1, a One-Shot Sampler with one
/// sample on pad 19.
fn live_sampler() -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    one_sound_on(&mut runner, InstrumentType::Sampler, &[19]);
    let link = &mut runner.layers[0].link;
    link.live_slot = 0;
    link.arp.mode = ArpMode::Up;
    runner.refresh_all_layer_links();
    runner
}

#[test]
fn a_lane_going_dark_ends_every_pad_its_turn_came_to() {
    for kind in [InstrumentType::Sampler, InstrumentType::Drum] {
        for (speed, expected) in [
            ("1/16", &[16, 17, 18, -16, -17, -18][..]),
            ("1/8", &[17, -17]),
        ] {
            let mut runner = scanned_run(kind, speed, false);
            assert_eq!(pads_heard(&mut runner, 40), expected, "{kind:?} {speed}");
        }
    }
}

#[test]
fn a_lane_going_dark_leaves_another_lanes_sounds_of_its_note() {
    for kind in [InstrumentType::Sampler, InstrumentType::Drum] {
        let mut runner = scanned_run(kind, "1/32", true);
        let heard = pads_heard(&mut runner, 40);
        let ended = heard.iter().copied().filter(|pad| *pad < 0);
        assert_eq!(ended.collect::<Vec<_>>(), [-16, -17, -18], "{kind:?}");
        assert!(
            [40, 41, 42].iter().all(|pad| heard.contains(pad)),
            "{kind:?}: {heard:?}"
        );
    }
}

/// The key's sample goes on a lower pad while it is down, so its turns move there.
#[test]
fn a_key_let_go_ends_the_pads_its_turns_came_to() {
    let mut runner = live_sampler();
    send_note(&mut runner, [0x90, 36, 100]);
    assert_eq!(pads_heard(&mut runner, 12), [19, 19]);
    runner.handle_sample_assignment_grid_press(0, 0, 1, 2);
    assert_eq!(pads_heard(&mut runner, 12), [17, 17]);
    assert_eq!(pads_of(&send_note(&mut runner, [0x80, 36, 0])), [-19, -17]);
}

/// A finger's turns and a Notes In key's take the pad in turn, the key's last.
#[test]
fn a_finger_let_go_leaves_the_pad_to_the_key_that_struck_it_since() {
    let mut runner = live_sampler();
    let finger = |kind: &str| json!({ "type": format!("grid_{kind}"), "x": 3, "y": 2 });
    device_input(&mut runner, finger("press"));
    assert_eq!(pads_heard(&mut runner, 12), [19, 19]);
    send_note(&mut runner, [0x90, 36, 100]);
    assert_eq!(pads_heard(&mut runner, 18), [19, 19, 19]);
    assert!(pads_of(&device_input(&mut runner, finger("release"))).is_empty());
    assert_eq!(pads_of(&send_note(&mut runner, [0x80, 36, 0])), [-19]);
}
