//! What a changed scan setting does at `beat` and `bar`: the line plays on as it was up to the
//! layer's next beat or bar, from where it plays as if it had the setting since Play.

use super::picks::{default_rates, play_to, pulses, set_scan_mode, Clock, CLOCKS};
use super::*;

/// The scan settings that wait together, each with a turn of its menu row.
const CHANGES: [(&str, i32); 6] = [
    ("scanMode", -1),
    ("scanAxis", -1),
    ("scanUnit", 1),
    ("scanDirection", 2),
    ("scanSections", 1),
    ("scanMapping", 1),
];

/// L1 scanning `behavior` at 1/8 in two sections, a diagonal lit.
fn lit_scan(clock: Clock, behavior: &str) -> NativeRunner {
    let mut runner = default_rates(clock, behavior, ScanMode::Scanning);
    runner.layers[0].link.scan_unit = "1/8".into();
    runner.layers[0].link.scan_sections = 2;
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.refresh_all_layer_links();
    for x in 0..GRID_WIDTH {
        grid_tap(&mut runner, x, x * 3 % GRID_HEIGHT);
    }
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    runner
}

fn change(runner: &mut NativeRunner, (field, delta): (&str, i32)) {
    turn_row(runner, &format!("layers.0.link.{field}"), delta);
}

/// Plays one pulse on both and checks that they show the same line and play the same notes.
fn assert_same_pulse(runners: [&mut NativeRunner; 2], clock: Clock, case: &str) {
    let [one, other] = runners.map(|runner| {
        let messages = pulses(runner, clock, 1);
        (line(runner, 0), musical_note_ons(&messages))
    });
    assert_eq!(one, other, "{case}");
}

/// Up to its beat or bar the layer plays as one nobody touched, from there on as one that had the
/// new setting since Play: each setting, on each clock, changed on a step and between two.
#[test]
fn every_scan_setting_waits_and_lands_in_time_on_its_beat_or_bar() {
    for (clock, setting) in CLOCKS
        .into_iter()
        .flat_map(|clock| CHANGES.map(|setting| (clock, setting)))
    {
        for (change_at, at, lands) in [(Bar, 24, 96), (Bar, 89, 96), (Beat, 24, 48), (Beat, 65, 72)]
        {
            let mut runner = lit_scan(clock, "sequencer");
            let mut untouched = lit_scan(clock, "sequencer");
            let mut since_play = lit_scan(clock, "sequencer");
            change(&mut since_play, setting);
            for runner in [&mut runner, &mut untouched] {
                set_change_at(runner, change_at);
            }
            for runner in [&mut runner, &mut untouched] {
                play_to(runner, clock, Some(at));
            }
            change(&mut runner, setting);
            for pulse in at + 1..lands {
                let case = format!("{clock:?}, {setting:?}, {change_at:?} at {at}, pulse {pulse}");
                assert_same_pulse([&mut runner, &mut untouched], clock, &case);
            }
            play_to(&mut since_play, clock, Some(lands));
            pulses(&mut runner, clock, 1);
            let case = format!("{clock:?}, {setting:?}, {change_at:?} at {at}");
            assert_eq!(line(&runner, 0), line(&since_play, 0), "{case}");
            for pulse in lands + 1..=lands + 288 {
                let case = format!("{clock:?}, {setting:?}, {change_at:?} at {at}, pulse {pulse}");
                assert_same_pulse([&mut runner, &mut since_play], clock, &case);
            }
        }
    }
}

/// Scan Mode switched on waits too: the layer plays its presses directly up to the bar.
#[test]
fn a_scan_switched_on_comes_in_on_the_bar() {
    for (clock, behavior) in CLOCKS
        .into_iter()
        .flat_map(|clock| ["sequencer", "life", "looper"].map(|behavior| (clock, behavior)))
    {
        let mut runner = default_rates(clock, behavior, ScanMode::None);
        play_to(&mut runner, clock, Some(41));
        set_scan_mode(&mut runner, ScanMode::Scanning);
        pulses(&mut runner, clock, 54);
        assert_eq!(runner.layers[0].link.scan_mode, ScanMode::None);
        assert!(line(&runner, 0).is_empty(), "{clock:?}, {behavior}");
        let mut played = Vec::new();
        for _ in 96..96 + 3 * PASS * 6 {
            pulses(&mut runner, clock, 1);
            let ticks = runner.layers[0].engine.interpretation_tick();
            if ticks != 2 * PASS + played.len() {
                assert_eq!(ticks, 2 * PASS + played.len() + 1, "{clock:?}, {behavior}");
                played.push(column(&runner, 0));
            }
        }
        let passes = (0..3 * PASS).map(|step| step % PASS).collect::<Vec<_>>();
        assert_eq!(played, passes, "{clock:?}, {behavior}");
    }
}

/// A Life that scans keeps its own steps when a scan setting lands: its world runs on with an
/// untouched twin's, step for step.
#[test]
fn a_waited_change_neither_drops_nor_adds_a_step_of_the_world() {
    for clock in CLOCKS {
        for setting in CHANGES
            .into_iter()
            .filter(|(field, _)| *field != "scanUnit")
        {
            let mut runner = lit_scan(clock, "life");
            let mut untouched = lit_scan(clock, "life");
            set_change_at(&mut runner, if clock == Clock::Swung { Beat } else { Bar });
            for runner in [&mut runner, &mut untouched] {
                play_to(runner, clock, Some(31));
            }
            change(&mut runner, setting);
            for pulse in 32..=300 {
                for runner in [&mut runner, &mut untouched] {
                    pulses(runner, clock, 1);
                }
                let world = |runner: &NativeRunner| {
                    (
                        runner.serialized_state_for_layer(0).unwrap(),
                        runner.transport.layer_clocks[0].behavior.pulses,
                    )
                };
                let case = format!("{clock:?}, {setting:?}, pulse {pulse}");
                assert_eq!(world(&runner), world(&untouched), "{case}");
            }
        }
    }
}

/// The beat or bar a change waits for is the layer's own, counted from where its steps start, so a
/// layer set off from the song's stays set off, also when it goes back from `step`.
#[test]
fn a_waited_change_lands_on_the_layers_own_beat_or_bar() {
    for (from, to, lands) in [
        (Bar, Bar, 18 + 96),
        (Bar, Beat, 18 + 24),
        (Step, Bar, 18 + 96),
        (Step, Beat, 18 + 24),
    ] {
        let mut runner = two_scans();
        set_change_at(&mut runner, from);
        press_play(&mut runner);
        internal_pulses(&mut runner, 30);
        runner.transport.layer_origins[0] = 18;
        for clock in LayerClock::ALL {
            runner.count_steps(0, clock);
        }
        set_change_at(&mut runner, to);
        assert_eq!(waits(&runner), from == Step, "{from:?} to {to:?}");
        change(&mut runner, ("scanSections", 1));
        internal_pulses(&mut runner, lands - 1 - 30);
        assert!(waits(&runner), "{from:?} to {to:?}");
        assert_eq!(runner.transport.layer_origins[0], 18);
        internal_pulses(&mut runner, 1);
        assert!(!waits(&runner), "{from:?} to {to:?}");
        assert_eq!(runner.transport.layer_origins[0], 18);
        let step = (lands - 18) / STEP;
        assert_eq!(
            column(&runner, 0),
            step as usize % PASS,
            "{from:?} to {to:?}"
        );
        let played = runner.layers[0].engine.interpretation_tick();
        assert_eq!(played, step as usize + 1);
        assert_eq!(
            runner.transport.layer_clocks[0].behavior.ticks,
            u64::from(step) + 1
        );
    }
}

/// A change at a beat in the middle of a bar leaves the layer in time and its bars where they
/// were, so one at `bar` after it comes with the other layers' bar.
#[test]
fn a_change_at_a_beat_in_mid_bar_keeps_the_layer_in_time() {
    let mut runner = two_scans();
    set_change_at(&mut runner, Beat);
    press_play(&mut runner);
    internal_pulses(&mut runner, 30);
    set_direction(&mut runner, Reverse);
    assert_eq!(columns(&mut runner, 0, 1), [3]);
    internal_pulses(&mut runner, 6);
    assert_eq!([column(&runner, 0), column(&runner, 1)], [3, 4]);
    set_change_at(&mut runner, Bar);
    assert!(!waits(&runner), "Change At starts no pass of its own");
    set_direction(&mut runner, Forward);
    assert_eq!(columns(&mut runner, 0, 8), [2, 1, 0, 0, 1, 2, 3, 4]);
    assert_eq!(runner.transport.layer_origins[0], 0);
    assert_eq!(column(&runner, 1), 4);
}

fn waits(runner: &NativeRunner) -> bool {
    runner.layers[0].waiting_scan.is_some()
}

/// A held scan note plays on to the bar and ends there, with the scan that played it.
#[test]
fn a_held_scan_note_ends_on_the_bar() {
    let mut runner = super::super::scan_events::scan_runner("hold", &[7]);
    runner.layers[0].link.scan_unit = "1/8".into();
    runner.rebuild_menu();
    press_play(&mut runner);
    internal_pulses(&mut runner, 7 * STEP);
    assert_eq!(runner.held_keys.held_count(), 1, "column 8 sounds");
    turn_row(&mut runner, "layers.0.link.scanAxis", 1);
    internal_pulses(&mut runner, STEP - 1);
    assert_eq!(runner.held_keys.held_count(), 1, "up to the bar");
    internal_pulses(&mut runner, 1);
    assert_eq!(runner.held_keys.held_count(), 0, "row 1 is dark");
}
