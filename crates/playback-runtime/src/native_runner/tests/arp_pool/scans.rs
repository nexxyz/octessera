//! The Arp as a note goes from one tile to another: the new tile's key takes over the old one's
//! place in the pattern, on a scan line moving along a lit grid row as on any layer, and the pool
//! holds only what the line reads now.

use super::super::scan_events::{scan_runner, set_actions};
use super::*;

const ROW: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

/// Every Mode that plays one key a turn in an order of its own, with whether it starts at the top.
const MODES: [(ArpMode, bool); 5] = [
    (ArpMode::Up, false),
    (ArpMode::Down, true),
    (ArpMode::Bounce, false),
    (ArpMode::OctaveSpread, false),
    (ArpMode::Strum, false),
];

/// A column scan at 1/8 over `rows`, a grid row and its lit columns, each row one note a Y Step of
/// `y_steps` apart, its Arp in `mode` at `speed` with Octaves 1.
fn scanned(
    rows: &[(usize, &[usize])],
    y_steps: i32,
    (stays, lanes): (TriggerAction, ScanLanes),
    (mode, speed): (ArpMode, &str),
) -> NativeRunner {
    let mut runner = scan_runner("hold", &[]);
    for (y, columns) in rows {
        for x in *columns {
            grid_tap(&mut runner, *x, *y);
        }
    }
    let link = &mut runner.layers[0].link;
    link.scan_unit = "1/8".into();
    link.scan_lanes = lanes;
    (link.x.pitch_steps, link.y.pitch_steps) = (0, y_steps);
    link.arp.mode = mode;
    link.arp.speed = ArpSpeed::from_wire_name(speed).unwrap();
    link.arp.octave_spread = 1;
    runner.refresh_all_layer_links();
    let actions = [TriggerAction::NoteOn, stays, TriggerAction::NoteOff];
    set_actions(&mut runner, 0, actions);
    runner
}

const PLAYED: [(TriggerAction, ScanLanes); 4] = [
    (TriggerAction::None, ScanLanes::Poly),
    (TriggerAction::None, ScanLanes::Mono),
    (TriggerAction::NoteOn, ScanLanes::Poly),
    (TriggerAction::NoteOn, ScanLanes::Mono),
];

/// The line walks a lit grid row of one note for two laps: the note and its octave take turns the
/// whole way, whatever Stays On and Lanes say, and the row stays one key in the pool.
#[test]
fn a_line_along_a_lit_row_keeps_the_patterns_place() {
    for played in PLAYED {
        for (mode, from_top) in MODES {
            for (speed, pulses) in [("1/8", 12), ("1/16", 6)] {
                let at = format!("{played:?} {mode:?} {speed}");
                let mut runner = scanned(&[(2, &ROW)], 1, played, (mode, speed));
                let heard = notes(&turns(&mut runner, 12 * 17));
                let low = *heard.iter().min().unwrap();
                let pair = if from_top {
                    [low + 12, low]
                } else {
                    [low, low + 12]
                };
                let expected = pair.into_iter().cycle().take(heard.len());
                assert_eq!(heard, expected.collect::<Vec<_>>(), "{at}");
                assert!(heard.len() as u32 >= 12 * 16 / pulses, "{at}");
                assert_eq!(arp_pool_keys(&runner, 0).len(), 1, "{at}");
            }
        }
    }
}

/// Two lit grid rows of one note are two turns, as two tiles are under the line at once, lap after
/// lap, and the Off where one row ends lets go of that row's key only.
#[test]
fn two_rows_of_one_note_are_two_turns_until_each_ends() {
    for played in PLAYED {
        let rows: [(usize, &[usize]); 2] = [(2, &ROW), (4, &ROW)];
        let mut runner = scanned(&rows, 0, played, (ArpMode::Up, "1/16"));
        let heard = notes(&turns(&mut runner, 12 * 17));
        let low = heard[0];
        let pass = [low, low, low + 12, low + 12];
        let expected = pass.into_iter().cycle().take(heard.len());
        assert_eq!(heard, expected.collect::<Vec<_>>(), "{played:?}");
        assert_eq!(arp_pool_keys(&runner, 0).len(), 2, "{played:?}");

        let rows: [(usize, &[usize]); 2] = [(2, &ROW), (4, &[0, 1, 2])];
        let mut runner = scanned(&rows, 0, played, (ArpMode::Up, "1/16"));
        let mut pooled = Vec::new();
        for _ in 0..16 {
            turns(&mut runner, 12);
            pooled.push(arp_pool_keys(&runner, 0).len());
        }
        let lap = [2, 2, 2, 1, 1, 1, 1, 1];
        assert_eq!(pooled, [lap, lap].concat(), "{played:?}");
    }
}

/// An Off in a lane that holds no turn, its tile having played none, ends no other lane's turn on
/// its note.
#[test]
fn an_off_from_a_lane_without_a_turn_ends_nothing() {
    for lanes in [ScanLanes::Poly, ScanLanes::Mono] {
        let rows: [(usize, &[usize]); 2] = [(2, &ROW), (4, &[3])];
        let played = (TriggerAction::None, lanes);
        let mut runner = scanned(&rows, 0, played, (ArpMode::Up, "1/16"));
        turns(&mut runner, 12 * 2);
        let actions = [
            TriggerAction::None,
            TriggerAction::None,
            TriggerAction::NoteOff,
        ];
        set_actions(&mut runner, 0, actions);
        let mut pooled = Vec::new();
        for _ in 0..4 {
            turns(&mut runner, 12);
            pooled.push(arp_pool_keys(&runner, 0).len());
        }
        assert_eq!(pooled, [1; 4], "{lanes:?}");
    }
}

/// A lit tile in one lane beside a whole lit lane on its note, Tile On, Stays On and Tile Off as the
/// factory layers have them: each lane holds one turn, on the pad its tile under the line plays,
/// and going dark it ends its own.
#[test]
fn a_lane_holds_one_turn_on_the_pad_under_the_line() {
    for lanes in [ScanLanes::Poly, ScanLanes::Mono] {
        let rows: [(usize, &[usize]); 2] = [(2, &ROW), (4, &[0])];
        let played = (TriggerAction::NoteOn, lanes);
        let mut runner = scanned(&rows, 0, played, (ArpMode::Up, "1/16"));
        for step in 0..16 {
            turns(&mut runner, 12);
            let pads = runner.link_arp.pools[0][0]
                .keys
                .iter()
                .map(|key| key.press.key.pad.unwrap().tile())
                .collect::<Vec<_>>();
            let x = step % 8;
            let expected = if x == 0 {
                vec![(x, 2), (x, 4)]
            } else {
                vec![(x, 2)]
            };
            let mut sorted = pads;
            sorted.sort_unstable();
            assert_eq!(sorted, expected, "{lanes:?} step {step}");
        }
    }
}

/// A lane going dark leaves the turn of another lane on its note playing, on a Sampler as on a
/// Synth.
#[test]
fn a_lane_going_dark_leaves_the_other_lanes_turns_playing() {
    for kind in [InstrumentType::Synth, InstrumentType::Sampler] {
        let rows: [(usize, &[usize]); 2] = [(5, &[0, 1, 2, 3]), (2, &[0])];
        let played = (TriggerAction::None, ScanLanes::Poly);
        let mut runner = scanned(&rows, 0, played, (ArpMode::Up, "1/32"));
        runner.instruments[0].kind = kind;
        runner.instruments[0].sample_assignments = vec![NativePadAssignment {
            pad: Pad::of_tile(0, 5),
            voice: 1,
            level: None,
            tune_semis: 0,
            tune_cents: 0,
        }];
        // The line reads its first column on the first step.
        internal_pulses(&mut runner, 12);
        for step in 1..4 {
            let messages = internal_pulses(&mut runner, 12);
            let heard = match kind {
                InstrumentType::Sampler => pad_hits(&messages).len(),
                _ => ons(&messages),
            };
            assert!(heard >= 2, "{kind:?} step {step}: {heard}");
        }
    }
}

fn ons(messages: &[RunnerMessage]) -> usize {
    let events = messages.iter().flat_map(|message| match message {
        RunnerMessage::MusicalEvents { events } => events.as_slice(),
        _ => &[],
    });
    events
        .filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
        .count()
}

/// Off a scan a tile goes dark as another of its note lights, one after the other on every step:
/// the note goes on in the pattern.
#[test]
fn a_note_handed_from_tile_to_tile_keeps_the_patterns_place() {
    for (mode, from_top) in MODES {
        let mut runner = arp_keys(mode, "1/8");
        let link = &mut runner.layers[0].link;
        link.x.pitch_steps = 0;
        link.arp.octave_spread = 1;
        runner.refresh_all_layer_links();
        let tile = |kind: &str, x: usize| json!({ "type": format!("grid_{kind}"), "x": x, "y": 2 });
        device_input(&mut runner, tile("press", 0));
        let mut heard = notes(&turns(&mut runner, 13));
        for x in 1..8 {
            // Both ways round the pattern, to a pad above and a pad below.
            let (from, to) = if x % 2 == 1 { (0, 5) } else { (5, 0) };
            device_input(&mut runner, tile("release", from));
            device_input(&mut runner, tile("press", to));
            heard.extend(notes(&turns(&mut runner, 12)));
        }
        let low = *heard.iter().min().unwrap();
        let pair = if from_top {
            [low + 12, low]
        } else {
            [low, low + 12]
        };
        let expected = pair.into_iter().cycle().take(heard.len());
        assert_eq!(heard, expected.collect::<Vec<_>>(), "{mode:?}");
        assert_eq!(heard.len(), if mode == ArpMode::Strum { 16 } else { 8 });
    }
}
