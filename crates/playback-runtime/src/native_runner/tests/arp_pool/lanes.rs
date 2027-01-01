//! Each turn presses its key again at the layer's X/Y lanes as they are then: its tile's filter
//! goes out right before its notes, once for Octaves copies struck together.

use super::*;

/// The X filter cutoffs and note-ons the next `pulses` pulses send, in order.
fn cutoffs_and_notes(runner: &mut NativeRunner, pulses: u32) -> Vec<String> {
    routed_events(&pulse_by_pulse(runner, pulses), false)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                controller: 74,
                value,
                ..
            } => Some(format!("cc{value}")),
            MusicalEvent::NoteOn { note, .. } => Some(format!("+{note}")),
            _ => None,
        })
        .collect()
}

/// A Keys layer whose X lane sets the filter cutoff from `from` at column 0 to `to` at 7.
fn filtered(mode: ArpMode, speed: &str, (from, to): (u8, u8)) -> NativeRunner {
    let mut runner = arp_keys(mode, speed);
    let lane = runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff);
    lane.enabled = true;
    (lane.from, lane.to) = (from, to);
    runner
}

/// Every turn sends its own tile's filter right before its note.
#[test]
fn every_turn_sends_its_own_tiles_x_filter_right_before_its_note() {
    let [a, .., d] = row_notes();
    let mut runner = filtered(ArpMode::Up, "1/16", (0, 70));
    press(&mut runner, 1);
    press(&mut runner, 4);
    let cutoff = |x: u8| format!("cc{}", u32::from(x) * 10);
    assert_eq!(
        cutoffs_and_notes(&mut runner, 18),
        [cutoff(1), format!("+{a}"), cutoff(6), format!("+{d}")]
    );
}

/// Each of a key's Octaves copies struck together sends its tile's filter right before it.
#[test]
fn each_octaves_copy_struck_together_sends_its_tiles_filter() {
    let [a, ..] = row_notes();
    let mut runner = filtered(ArpMode::ChordStrike, "1/8", (30, 30));
    runner.layers[0].link.arp.octave_spread = 1;
    press(&mut runner, 1);
    let turn = [
        "cc30".to_string(),
        format!("+{a}"),
        "cc30".to_string(),
        format!("+{}", a + 12),
    ];
    assert_eq!(
        cutoffs_and_notes(&mut runner, 24),
        [turn.clone(), turn].concat()
    );
}

/// A lane edited while a key is down sounds from its next turn.
#[test]
fn a_held_keys_turns_play_the_lanes_as_they_are_then() {
    let [a, ..] = row_notes();
    let mut runner = filtered(ArpMode::Up, "1/8", (10, 10));
    press(&mut runner, 1);
    let mut played = cutoffs_and_notes(&mut runner, 12);
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .from = 90;
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .to = 90;
    played.extend(cutoffs_and_notes(&mut runner, 12));
    let note = format!("+{a}");
    assert_eq!(played, ["cc10", &note, "cc90", &note]);
}

/// The note and velocity of each note-on the next `pulses` pulses send.
fn struck(runner: &mut NativeRunner, pulses: u32) -> Vec<(u8, u8)> {
    routed_events(&pulse_by_pulse(runner, pulses), false)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { note, velocity, .. } => Some((note, velocity)),
            _ => None,
        })
        .collect()
}

/// A held key's turns play Vel Scale and Play Transpose as they are then, as they do its lanes.
#[test]
fn a_held_keys_turns_follow_vel_scale_and_transpose() {
    let [a, ..] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/8");
    runner.instruments[0].kind = InstrumentType::Synth;
    press(&mut runner, 1);
    let mut played = struck(&mut runner, 12);
    let key = "instruments.0.velocityScalePct";
    runner.menu.set_number_value_for_key(key, 50);
    runner.apply_or_schedule_menu_key(key).unwrap();
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Transpose);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 5, "y": 3 }));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 5, "y": 3 }),
    );
    runner.active_play_mode = ActivePlayMode::None;
    played.extend(struck(&mut runner, 12));
    assert_eq!(played, [(a, 96), (a + 7, 48)]);
}

fn transpose_to(runner: &mut NativeRunner, x: usize) {
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Transpose);
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": 3 }));
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": 3 }));
    runner.active_play_mode = ActivePlayMode::None;
}

/// Keys pressed before and after Play Transpose moves go round by the note they were pressed as.
#[test]
fn keys_pressed_across_a_transpose_go_round_in_order() {
    let [a, b, _, c] = row_notes();
    let mut runner = arp_keys(ArpMode::Bounce, "1/8");
    runner.instruments[0].kind = InstrumentType::Synth;
    press(&mut runner, 2);
    press(&mut runner, 4);
    transpose_to(&mut runner, 4);
    press(&mut runner, 1);
    struck(&mut runner, 48);
    let heard = struck(&mut runner, 12 * 8);
    let heard = heard.iter().map(|(note, _)| *note).collect::<Vec<_>>();
    let start = heard.iter().position(|note| *note == a + 5).unwrap();
    assert_eq!(
        heard[start..start + 5],
        [a + 5, b + 5, c + 5, b + 5, a + 5],
        "{heard:?}"
    );
}

/// A turn takes the Transpose in force at the turn in place of the one at the press, never both:
/// pressed at +2 it plays the mapped note +2, moved to +5 the note +5 (not +7), and its key-up
/// lets the turn that sounded end at that pitch.
#[test]
fn a_held_keys_turns_replace_the_press_transpose_with_the_current_one() {
    let [a, ..] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/8");
    runner.instruments[0].kind = InstrumentType::Synth;
    transpose_to(&mut runner, 2);
    press(&mut runner, 1);
    let at_press: Vec<u8> = struck(&mut runner, 12)
        .iter()
        .map(|(note, _)| *note)
        .collect();
    transpose_to(&mut runner, 4);
    let moved: Vec<u8> = struck(&mut runner, 12)
        .iter()
        .map(|(note, _)| *note)
        .collect();
    assert_eq!((at_press, moved), (vec![a + 2], vec![a + 5]));
    release(&mut runner, 1);
    let after = routed_events(&pulse_by_pulse(&mut runner, 24), false);
    assert!(
        !after
            .iter()
            .any(|event| matches!(event, MusicalEvent::NoteOn { .. })),
        "{after:?}"
    );
    assert_eq!(
        runner.held_keys.held_count(),
        0,
        "the key-up let the turn go"
    );
}

/// A Notes In key held on an Arp layer strikes each turn under the Play Transpose (with In
/// Transp.) and Vel Scale as they are then, never both transposes: +2 at the press, +5 after the
/// move, and half its velocity once Vel Scale drops to 50%.
#[test]
fn a_held_notes_in_keys_turns_follow_transpose_and_vel_scale() {
    let mut runner = super::super::midi_note_in::keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.midi.notes_in_transpose = true;
    let arp = &mut runner.layers[0].link.arp;
    arp.mode = ArpMode::Up;
    arp.speed = ArpSpeed::from_wire_name("1/8").unwrap();
    transpose_to(&mut runner, 2);
    super::super::midi_note_in::send_note(&mut runner, [0x90, 60, 80]);
    let at_press = struck(&mut runner, 24);
    transpose_to(&mut runner, 4);
    let moved = struck(&mut runner, 24);
    let key = "instruments.0.velocityScalePct";
    runner.menu.set_number_value_for_key(key, 50);
    runner.apply_or_schedule_menu_key(key).unwrap();
    let quieter = struck(&mut runner, 24);
    assert_eq!(
        (at_press.last(), moved.last(), quieter.last()),
        (Some(&(62, 80)), Some(&(65, 80)), Some(&(65, 40)))
    );
}

/// Play Transpose moves the copies Octaves adds under keys already held: one that would rise above
/// note 127 goes, and is back once it fits again.
#[test]
fn held_keys_octave_copies_follow_transpose_at_the_top() {
    let mut runner = arp_keys(ArpMode::Up, "1/8");
    runner.instruments[0].kind = InstrumentType::Synth;
    let link = &mut runner.layers[0].link;
    (link.lowest_note, link.starting_note, link.highest_note) = (80, 84, 91);
    link.arp.octave_spread = 3;
    runner.refresh_all_layer_links();
    press(&mut runner, 1);
    let pass = |runner: &mut NativeRunner| {
        let heard = struck(runner, 12 * 8);
        let mut notes = heard.iter().map(|(note, _)| *note).collect::<Vec<_>>();
        notes.sort_unstable();
        notes.dedup();
        notes
    };
    let plain = pass(&mut runner);
    let lowest = plain[0];
    assert!((81..=91).contains(&lowest), "{plain:?}");
    let copies = |shift: u8, count: u8| {
        (0..count)
            .map(|o| lowest + shift + 12 * o)
            .collect::<Vec<_>>()
    };
    assert_eq!(plain, copies(0, 4));
    transpose_to(&mut runner, 7);
    assert_eq!(pass(&mut runner), copies(11, 3));
    transpose_to(&mut runner, 1);
    assert_eq!(pass(&mut runner), copies(0, 4));
}
