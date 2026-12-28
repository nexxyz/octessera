//! Build's Step Rate waits for the layer's beat or bar as its scan does, also while it scans: the
//! behavior steps on at the old rate and at the new one from there, in time, while its world goes on.

use super::super::bound_behavior_actions::select_layer;
use super::picks::{default_rates, play_to, pulses, x_binding, Clock, CLOCKS};
use super::*;

const RATE: &str = "layers.0.algorithmStep";

/// The pulses L1's behavior steps on from the one after `from` to `to`, one step each, counted where a
/// change lands as if it had stepped so since Play.
fn step_pulses(runner: &mut NativeRunner, clock: Clock, from: u32, to: u32) -> Vec<u32> {
    let mut stepped = Vec::new();
    for pulse in from + 1..=to {
        let place = |runner: &NativeRunner| {
            let count = runner.transport.layer_clocks[0].behavior;
            let swung = runner.transport.swung_ppqn_pulse;
            let last_step = swung.saturating_sub(u64::from(count.pulses));
            (count.ticks, swung, last_step)
        };
        let ((before, played, _), rate) = (place(runner), runner.layer_step_rate_pulses(0));
        pulses(runner, clock, 1);
        let ((steps, now, last_step), new_rate) = (place(runner), runner.layer_step_rate_pulses(0));
        if last_step > played {
            let expected = match new_rate == rate {
                true => before + 1,
                false => now / u64::from(new_rate) + 1,
            };
            assert_eq!(steps, expected, "pulse {pulse}");
            stepped.push(pulse);
        }
    }
    stepped
}

/// From 1/8 to 1/4 at pulse 27, whatever plays and whichever clock runs.
#[test]
fn a_new_step_rate_starts_on_the_layers_beat_or_bar() {
    for (clock, behavior) in [Clock::Internal, Clock::External]
        .into_iter()
        .flat_map(|clock| ["life", "sequencer", "looper"].map(|behavior| (clock, behavior)))
    {
        for (change_at, expected) in [
            (Step, vec![48, 72, 96, 120]),
            (Beat, vec![36, 48, 72, 96, 120]),
            (Bar, vec![36, 48, 60, 72, 84, 96, 120]),
        ] {
            for scan in [ScanMode::None, ScanMode::Scanning] {
                let mut runner = default_rates(clock, behavior, scan);
                set_change_at(&mut runner, change_at);
                play_to(&mut runner, clock, Some(27));
                set_menu_enum(&mut runner, "algorithmStep", "1/4");
                let stepped = step_pulses(&mut runner, clock, 27, 125);
                assert_eq!(
                    stepped, expected,
                    "{clock:?}, {behavior}, {change_at:?}, {scan:?}"
                );
            }
        }
    }
}

/// Rates that do not fill a beat or a bar too: from its landing the layer steps where one that had
/// the new rate since Play does, its first step after the beat it landed on if need be.
#[test]
fn a_new_step_rate_of_any_length_lands_in_time() {
    for clock in CLOCKS {
        for (change_at, lands) in [(Beat, 48), (Bar, 96)] {
            for rate in ["1/4T", "1/2", "1/1", "1/32T"] {
                let mut runner = default_rates(clock, "life", ScanMode::None);
                let mut since_play = default_rates(clock, "life", ScanMode::None);
                set_menu_enum(&mut since_play, "algorithmStep", rate);
                set_change_at(&mut runner, change_at);
                play_to(&mut runner, clock, Some(27));
                set_menu_enum(&mut runner, "algorithmStep", rate);
                pulses(&mut runner, clock, lands - 27);
                play_to(&mut since_play, clock, Some(lands));
                for pulse in lands..lands + 300 {
                    let [ours, theirs] = [&runner, &since_play].map(|one| {
                        let count = one.transport.layer_clocks[0].behavior;
                        (count.ticks, count.pulses)
                    });
                    assert_eq!(ours, theirs, "{clock:?}, {change_at:?}, {rate}, {pulse}");
                    pulses(&mut runner, clock, 1);
                    pulses(&mut since_play, clock, 1);
                }
            }
        }
    }
}

/// With swing the layer still steps as an untouched one up to its bar, and from there as one that
/// had the new rate since Play.
#[test]
fn a_new_step_rate_keeps_to_the_swing() {
    for clock in CLOCKS {
        let started = |rate: &str| {
            let mut runner = default_rates(clock, "life", ScanMode::None);
            set_menu_enum(&mut runner, "algorithmStep", rate);
            play_to(&mut runner, clock, Some(31));
            runner
        };
        let [mut runner, mut untouched, mut fresh] =
            [started("1/8"), started("1/8"), started("1/16")];
        set_menu_enum(&mut runner, "algorithmStep", "1/16");
        let mut times = |from, to| {
            [&mut runner, &mut untouched, &mut fresh]
                .map(|runner| step_pulses(runner, clock, from, to))
        };
        let [before, old, _] = times(31, 95);
        assert_eq!(before, old, "{clock:?}");
        let [after, _, new] = times(95, 300);
        assert_eq!(after, new, "{clock:?}");
    }
}

/// The menu, Play's Rate page, an Aux, a MIDI CC and another layer's X slot leave the layer at its
/// old rate up to the bar, while the menu row, the Rate page and a save show the new one.
#[test]
fn every_way_to_set_the_step_rate_waits_for_the_bar() {
    type Edit = fn(&mut NativeRunner);
    let ways: [(&str, Edit, Edit); 5] = [
        ("menu", |_| {}, |r| turn_row(r, "algorithmStep", -1)),
        (
            "Rate page",
            |r| r.active_play_mode = ActivePlayMode::Page(PlayMode::Rate),
            |r| grid_tap(r, 6, 0),
        ),
        (
            "Aux",
            |r| {
                r.aux_bindings[0] = Some(NativeAuxBinding {
                    turn_key: Some(RATE.into()),
                    press_action: None,
                });
            },
            |r| {
                let turn = json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 });
                device_input(r, turn);
            },
        ),
        (
            "CC",
            |r| {
                r.test_set_midi_enabled(true);
                map_cc(r, 0, RATE);
            },
            |r| {
                send_cc(r, 1, 0);
            },
        ),
        (
            "X slot",
            |r| {
                r.select_layer_behavior(1, "sequencer").unwrap();
                r.layers[1].link.scan_unit = "1/16".into();
                select_layer(r, 1);
                grid_tap(r, 6, 2);
                select_layer(r, 0);
                r.layers[1].param_mods.x[0] = Some(x_binding(r, RATE));
            },
            |r| {
                internal_pulses(r, STEP);
            },
        ),
    ];
    for (way, bind, edit) in ways {
        let mut runner = default_rates(Clock::Internal, "life", ScanMode::None);
        bind(&mut runner);
        press_play(&mut runner);
        internal_pulses(&mut runner, 27);
        edit(&mut runner);
        runner.layers[1].param_mods.x[0] = None;
        runner.catch_up_menu();
        let set = runner.step_rate_as_set(0);
        assert_ne!(set, 12, "{way}");
        assert_eq!(runner.step_pulses_for_layer(0), 12, "{way}");
        let unit = crate::timing_units::note_unit_from_pulses(set);
        let row = runner.menu.value_for_key("algorithmStep");
        assert_eq!(row.as_deref(), Some(unit), "{way}");
        let saved = &runner.patch_payload().unwrap()["runtimeConfig"]["layers"][0]["build"];
        assert_eq!(saved["stepRate"], unit, "{way}");
        let pulse = runner.transport.current_ppqn_pulse as u32;
        let stepped = step_pulses(&mut runner, Clock::Internal, pulse, 95);
        let old = (pulse + 1..96).filter(|pulse| pulse % 12 == 0);
        assert_eq!(stepped, old.collect::<Vec<_>>(), "{way}");
        assert_eq!(
            step_pulses(&mut runner, Clock::Internal, 95, 96),
            [96],
            "{way}"
        );
        assert_eq!(runner.step_pulses_for_layer(0), set, "{way}");
    }
}

/// Of two rates before one bar the last counts, one turned back does nothing, `step` lets a waiting
/// one act at once, and Stop, a behavior pick and a patch load leave none waiting.
#[test]
fn a_waiting_step_rate_follows_the_rules_of_a_waiting_scan() {
    let started = || {
        let mut runner = default_rates(Clock::Internal, "life", ScanMode::None);
        press_play(&mut runner);
        internal_pulses(&mut runner, 27);
        set_menu_enum(&mut runner, "algorithmStep", "1/4");
        assert_eq!(runner.layers[0].waiting_step_rate, Some(24));
        runner
    };
    let mut runner = started();
    set_menu_enum(&mut runner, "algorithmStep", "1/16");
    assert_eq!(runner.layers[0].waiting_step_rate, Some(6));
    set_menu_enum(&mut runner, "algorithmStep", "1/8");
    assert_eq!(runner.layers[0].waiting_step_rate, None);

    let settles: [(&str, Restart); 3] = [
        ("step", |runner| set_change_at(runner, Step)),
        ("Stop", |runner| {
            held(runner, "button_shift", |runner| {
                device_input(runner, json!({ "type": "button_s", "pressed": true }));
            })
        }),
        ("pick", |runner| select_behavior(runner, "boids")),
    ];
    for (what, settle) in settles {
        let mut runner = started();
        settle(&mut runner);
        assert_eq!(runner.layers[0].waiting_step_rate, None, "{what}");
        assert_eq!(runner.layer_step_rate_pulses(0), 24, "{what}");
    }

    let mut runner = started();
    let saved = runner.patch_payload().unwrap();
    set_menu_enum(&mut runner, "algorithmStep", "1/16");
    runner.apply_patch_payload_preserving_device(saved).unwrap();
    assert_eq!(runner.layers[0].waiting_step_rate, None);
    assert_eq!(runner.layer_step_rate_pulses(0), 24);
}

/// On a scanning layer a new Step Rate waits and shows its Q as on any other, and the line reads on as
/// one never touched.
#[test]
fn a_new_step_rate_waits_on_a_scanning_layer_and_leaves_its_line() {
    let [mut runner, mut untouched] = [(); 2].map(|_| {
        let mut runner = two_scans();
        press_play(&mut runner);
        internal_pulses(&mut runner, 27);
        runner
    });
    set_menu_enum(&mut runner, "algorithmStep", "1/4");
    assert_eq!(runner.layers[0].waiting_step_rate, Some(24));
    assert!(runner.change_is_queued());
    for pulse in 28..300 {
        internal_pulses(&mut runner, 1);
        internal_pulses(&mut untouched, 1);
        let [ours, theirs] = [&runner, &untouched].map(|one| one.transport.layer_clocks[0].line);
        assert_eq!(ours, theirs, "{pulse}");
        assert_eq!(runner.change_is_queued(), pulse < 96, "{pulse}");
    }
    assert_eq!(runner.layer_step_rate_pulses(0), 24);
}

/// Change At shows for a layer that scans and one that does not, but not for one without a
/// behavior.
#[test]
fn change_at_shows_for_every_layer_with_a_behavior() {
    let mut runner = two_scans();
    let shows = |runner: &mut NativeRunner| {
        runner.catch_up_menu();
        runner.menu.item_for_key("layers.0.link.changeAt").is_some()
    };
    assert!(shows(&mut runner));
    select_behavior(&mut runner, "life");
    assert!(shows(&mut runner));
    select_behavior(&mut runner, "none");
    assert!(!shows(&mut runner));
    select_behavior(&mut runner, "boids");
    assert!(shows(&mut runner));
}
