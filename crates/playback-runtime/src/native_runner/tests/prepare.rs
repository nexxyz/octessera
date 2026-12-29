//! Prepare: the grid shows and edits a page of its own while the layer plays another. What the
//! layer plays is compared with a twin's that never looks around.

use super::audio_restart_persistence::{enter_edit, press as click, turn};
use super::bound_behavior_actions::select_layer;
use super::in_place_menu_actions::press_key;
use super::midi_note_in::press_play;
use super::restart_layer::shift_back;
use super::sequencer_levels::{press, release, set_low_med_high};
use super::tempo_modulation::{map_cc, send_cc, set_menu_enum, set_menu_number};
use super::*;
use crate::native_runner::launch::LaunchAction;

const PREPARE: &str = "layers.0.build.sequencer.prepare";
const PAGE_X: &str = "layers.0.build.sequencer.pageX";
const PAGES_X: &str = "layers.0.build.sequencer.pagesX";
const ADVANCE: &str = "layers.0.build.sequencer.advanceSteps";
/// The grid row each page has its steps on.
const ROWS: [usize; 3] = [1, 4, 6];

/// L1 a Sequencer of three pages scanned by columns at 1/8, each page with a step on every second
/// column of its own grid row, page 1 playing; L2 empty.
fn paged(advance: i32) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_behavior(&mut runner, "sequencer");
    for layer in 1..runner.layers.len() {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    runner.layers[0].link.scan_unit = "1/8".into();
    runner.rebuild_menu();
    set_menu_number(&mut runner, PAGES_X, 3);
    for page in [3, 2, 1] {
        look_at(&mut runner, page);
        for x in [0, 2, 4, 6] {
            grid_tap(&mut runner, x, ROWS[page - 1]);
        }
    }
    if advance != 0 {
        set_menu_number(&mut runner, ADVANCE, advance);
    }
    runner
}

fn look_at(runner: &mut NativeRunner, page: usize) {
    runner.catch_up_menu();
    if runner.menu.number_for_key(PAGE_X) != Some(page as i32) {
        set_menu_number(runner, PAGE_X, page as i32);
    }
}

fn set_prepare(runner: &mut NativeRunner, on: bool) {
    runner.catch_up_menu();
    enter_edit(runner, PREPARE);
    turn(runner, if on { 1 } else { -1 });
    click(runner);
    assert_eq!(prepares(runner), on);
}

fn prepares(runner: &mut NativeRunner) -> bool {
    let on = pages(runner).prepared.is_some();
    runner.catch_up_menu();
    let row = runner.menu.item_for_key(PREPARE).map(|row| row.value);
    let shown = matches!(
        row,
        Some(crate::native_menu::NativeMenuValue::Bool { value: true })
    );
    assert_eq!(shown, on, "the menu row");
    on
}

fn pages(runner: &NativeRunner) -> platform_core::Pages {
    runner.layers[0].engine.state().pages().unwrap()
}

/// The page that plays and the one seen, across.
fn stands(runner: &NativeRunner) -> [usize; 2] {
    [pages(runner).playing.0, pages(runner).seen().0]
}

/// The lit tiles of the grid row `y` as the grid's LEDs show them, the dim scan line aside.
fn shown_tiles(runner: &NativeRunner, y: usize) -> Vec<usize> {
    let tiles = led_tiles(&runner.snapshot().unwrap());
    (0..GRID_WIDTH)
        .filter(|x| tiles[display_index(*x, y)]["r"].as_u64().unwrap() > 100)
        .collect()
}

fn music(messages: &[RunnerMessage]) -> Vec<platform_core::MusicalEvent> {
    messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => events.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// Runs both over `count` pulses, which play the same, and returns how many events they played.
fn assert_play_alike([runner, twin]: [&mut NativeRunner; 2], count: u32, case: &str) -> usize {
    let mut events = 0;
    for _ in 0..count {
        let [ours, theirs] = [&mut *runner, &mut *twin].map(|one| music(&internal_pulses(one, 1)));
        let pulse = runner.transport.current_ppqn_pulse;
        assert_eq!(ours, theirs, "{case}, pulse {pulse}");
        assert_eq!(
            runner.held_keys.held(0),
            twin.held_keys.held(0),
            "{case}, pulse {pulse}"
        );
        events += ours.len();
    }
    events
}

fn launch(runner: &mut NativeRunner, action: LaunchAction) {
    runner.press_launch(action, 0, false).unwrap();
}

type Act = fn(&mut NativeRunner);

/// Looking at every page, drawing on one that is not playing and clearing it again changes nothing
/// the layer plays, whatever else moves the page that plays, with Hold notes sounding meanwhile.
#[test]
fn looking_around_leaves_what_plays_alone() {
    let acts: [(&str, Act); 8] = [
        ("nothing", |_| {}),
        ("Restart", |r| launch(r, LaunchAction::RestartLayer)),
        ("Pause", |r| launch(r, LaunchAction::PauseLayer)),
        ("Pause Behavior", |r| launch(r, LaunchAction::PauseBehavior)),
        ("Restart Scan", |r| launch(r, LaunchAction::RestartScan)),
        ("Sync", |r| launch(r, LaunchAction::SyncLayer)),
        ("Restart Layer", shift_back),
        ("Scan Dir", |r| {
            r.catch_up_menu();
            set_menu_enum(r, "layers.0.link.scanDirection", "reverse");
        }),
    ];
    for (name, act) in acts {
        for (advance, at) in [(0, "bar"), (8, "bar"), (8, "step"), (3, "beat")] {
            let case = format!("{name}, Advance {advance}, {at}");
            let [mut runner, mut twin] = [paged(advance), paged(advance)];
            for one in [&mut runner, &mut twin] {
                one.instruments[0].note_behavior = NoteBehavior::Hold;
                set_menu_enum(one, "play.launch.launchAt", at);
                press_play(one);
            }
            let mut events = assert_play_alike([&mut runner, &mut twin], 30, &case);
            set_prepare(&mut runner, true);
            assert_eq!(stands(&runner), [1, 1], "{case}");
            for (round, page) in [2, 3, 1, 2].into_iter().enumerate() {
                look_at(&mut runner, page);
                assert_eq!(pages(&runner).seen(), (page, 1), "{case}");
                assert_eq!(shown_tiles(&runner, ROWS[page - 1]), [0, 2, 4, 6], "{case}");
                if stands(&runner)[0] != page {
                    let heard = [(7, 0), (2, ROWS[page - 1])].map(|tile| {
                        let down = press(&mut runner, tile);
                        release(&mut runner, tile);
                        down
                    });
                    assert!(heard.concat().is_empty(), "{case}: {heard:?}");
                    assert_eq!(shown_tiles(&runner, 0), [7], "{case}: drawn");
                    grid_tap(&mut runner, 7, 0);
                    grid_tap(&mut runner, 2, ROWS[page - 1]);
                }
                if round == 1 {
                    act(&mut runner);
                    act(&mut twin);
                }
                events += assert_play_alike([&mut runner, &mut twin], 50, &case);
                assert_eq!(
                    pages(&runner).seen(),
                    (page, 1),
                    "{case}: the page seen stays"
                );
                assert_eq!(pages(&runner).playing, pages(&twin).playing, "{case}");
            }
            assert!(events > 5, "{case}: {events} events");
            assert!(prepares(&mut runner), "{case}");
        }
    }
}

/// With Advance off the page seen takes over at Launch At when Prepare goes off, and the line goes
/// on; what plays until then stays.
#[test]
fn prepare_off_plays_the_page_seen_at_launch_at() {
    for (at, lands) in [("step", 36), ("beat", 48), ("bar", 96)] {
        let [mut runner, mut twin] = [paged(0), paged(0)];
        for one in [&mut runner, &mut twin] {
            set_menu_enum(one, "play.launch.launchAt", at);
            press_play(one);
            internal_pulses(one, 30);
        }
        set_prepare(&mut runner, true);
        look_at(&mut runner, 3);
        set_prepare(&mut runner, false);
        assert!(!prepares(&mut runner));
        assert_eq!(runner.menu.number_for_key(PAGE_X), Some(3), "{at}");
        assert_eq!(stands(&runner), [1, 1], "{at}: the grid shows what plays");
        assert_play_alike([&mut runner, &mut twin], lands - 1 - 30, at);
        internal_pulses(&mut runner, 1);
        internal_pulses(&mut twin, 1);
        assert_eq!(stands(&runner), [3, 3], "{at}");
        let lines = [&runner, &twin].map(|one| {
            let line = one.layers[0].engine.shown_scan_line();
            line.collect::<Vec<_>>()
        });
        assert_eq!(lines[0], lines[1], "{at}");
    }
}

/// With Advance on the grid goes back to the page that plays.
#[test]
fn prepare_off_with_advance_goes_back_to_the_page_that_plays() {
    let [mut runner, mut twin] = [paged(8), paged(8)];
    for one in [&mut runner, &mut twin] {
        press_play(one);
        internal_pulses(one, 100);
    }
    set_prepare(&mut runner, true);
    look_at(&mut runner, 3);
    set_prepare(&mut runner, false);
    assert_eq!(stands(&runner), [2, 2]);
    assert!(!prepares(&mut runner));
    assert_eq!(runner.menu.number_for_key(PAGE_X), Some(2));
    assert!(assert_play_alike([&mut runner, &mut twin], 300, "back") > 0);
}

/// A page picked before Prepare went on still comes in on its bar; the one Prepare then holds wins
/// when it goes off before.
#[test]
fn a_pick_that_waits_when_prepare_goes_on_still_comes_in() {
    for off_before in [false, true] {
        let mut runner = paged(0);
        press_play(&mut runner);
        internal_pulses(&mut runner, 30);
        look_at(&mut runner, 2);
        set_prepare(&mut runner, true);
        look_at(&mut runner, 3);
        if off_before {
            set_prepare(&mut runner, false);
        }
        internal_pulses(&mut runner, 65);
        assert_eq!(stands(&runner)[0], 1);
        internal_pulses(&mut runner, 1);
        assert_eq!(stands(&runner), if off_before { [3, 3] } else { [2, 3] });
    }
}

/// Edits on the page that plays sound as without Prepare.
#[test]
fn an_edit_on_the_page_that_plays_sounds_under_prepare() {
    let [mut runner, mut twin] = [paged(0), paged(0)];
    set_prepare(&mut runner, true);
    for one in [&mut runner, &mut twin] {
        press_play(one);
        internal_pulses(one, 30);
        assert_eq!(press(one, (5, 5)).len(), 1);
        release(one, (5, 5));
        grid_tap(one, 6, ROWS[0]);
    }
    assert!(assert_play_alike([&mut runner, &mut twin], 300, "same page") > 0);
}

/// The scan line shows only while the page seen plays.
#[test]
fn the_scan_line_shows_on_the_page_that_plays() {
    let mut runner = paged(8);
    press_play(&mut runner);
    set_prepare(&mut runner, true);
    look_at(&mut runner, 2);
    let mut shown = Vec::new();
    for _ in 0..3 {
        internal_pulses(&mut runner, 48);
        shown.push(runner.layers[0].engine.shown_scan_line().count());
        internal_pulses(&mut runner, 48);
    }
    assert_eq!(shown, [0, GRID_HEIGHT, 0]);
}

/// A finger put down before the page seen or the page that plays changes ends its note at its
/// release, and leaves the tiles of the page it is let go on alone.
#[test]
fn a_finger_held_over_a_page_change_ends_its_note_and_edits_nothing() {
    let changes: [(&str, Act); 4] = [
        ("the page seen", |r| look_at(r, 2)),
        ("the page that plays", |r| {
            internal_pulses(r, 96);
        }),
        ("Prepare off", |r| {
            look_at(r, 2);
            set_prepare(r, false);
            internal_pulses(r, 96);
        }),
        ("a layer switch", |r| select_layer(r, 1)),
    ];
    for (name, change) in changes {
        for tile in [(5, 5), (2, ROWS[0])] {
            let mut runner = paged(if name == "the page that plays" { 8 } else { 0 });
            runner.instruments[0].note_behavior = NoteBehavior::Hold;
            set_prepare(&mut runner, true);
            assert_eq!(press(&mut runner, tile).len(), 1, "{name}");
            assert_eq!(runner.held_keys.held(0).len(), 1, "{name}");
            press_play(&mut runner);
            change(&mut runner);
            let tiles = |runner: &NativeRunner| {
                let state = runner.serialized_state_for_layer(0).unwrap();
                state["pages"].clone()
            };
            let before = tiles(&runner);
            release(&mut runner, tile);
            let kept = name != "the page that plays" || tile == (5, 5);
            assert_eq!(tiles(&runner) == before, kept, "{name}, {tile:?}");
            device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
            assert_eq!(
                runner.held_keys.held(0),
                Vec::<u8>::new(),
                "{name}, {tile:?}"
            );
        }
    }
}

/// A lit tile held on the page seen takes a turn of Main, and Clear Grid empties that page only.
#[test]
fn levels_and_clear_grid_work_on_the_page_seen() {
    let mut runner = paged(0);
    set_low_med_high(&mut runner);
    set_prepare(&mut runner, true);
    look_at(&mut runner, 2);
    let tile = (2, ROWS[1]);
    assert!(press(&mut runner, tile).is_empty());
    turn_main(&mut runner, 1);
    let toast = runner.display.toast.as_ref().unwrap().message.clone();
    assert_eq!(toast, "Tile 3,5: High");
    release(&mut runner, tile);
    assert_eq!(shown_tiles(&runner, ROWS[1]), [0, 2, 4, 6]);
    let state = runner.serialized_state_for_layer(0).unwrap();
    let level = |page: &Value| page["levels"][ROWS[1] * GRID_WIDTH + 2].clone();
    let stored = state["pages"].as_array().unwrap();
    let second = stored.iter().find(|page| page["x"] == 2).unwrap();
    assert_eq!(level(second), 3, "{state}");
    assert_ne!(level(&state), 3);

    press_key(&mut runner, "layers.0.build.sequencer.clearGrid");
    assert!(shown_tiles(&runner, ROWS[1]).is_empty());
    look_at(&mut runner, 1);
    assert_eq!(shown_tiles(&runner, ROWS[0]), [0, 2, 4, 6]);
    look_at(&mut runner, 3);
    assert_eq!(shown_tiles(&runner, ROWS[2]), [0, 2, 4, 6]);
}

/// A save made under Prepare keeps every page and the page that plays; a load, a behavior pick and
/// a canvas of one page switch Prepare off.
#[test]
fn prepare_is_never_saved_and_ends_with_its_pages() {
    let mut runner = paged(0);
    press_play(&mut runner);
    set_prepare(&mut runner, true);
    look_at(&mut runner, 2);
    grid_tap(&mut runner, 7, 0);
    let saved = runner.patch_payload().unwrap();
    let block = &saved["runtimeConfig"]["layers"][0]["build"]["sequencer"];
    assert_eq!(block["pageX"], 1, "{block}");
    assert!(!saved.to_string().contains("\"prepare\""));
    let system = runner.config_payload().to_string();
    assert!(!system.contains("\"prepare\""));
    runner.apply_patch_payload_preserving_device(saved).unwrap();
    assert!(!prepares(&mut runner));
    assert_eq!(stands(&runner), [1, 1]);
    assert_eq!(shown_tiles(&runner, ROWS[0]), [0, 2, 4, 6]);
    set_prepare(&mut runner, true);
    look_at(&mut runner, 2);
    assert_eq!(shown_tiles(&runner, 0), [7], "the page drawn under Prepare");

    set_menu_number(&mut runner, PAGES_X, 1);
    assert!(pages(&runner).prepared.is_none());
    runner.catch_up_menu();
    set_menu_number(&mut runner, PAGES_X, 3);
    assert!(!prepares(&mut runner));

    set_prepare(&mut runner, true);
    look_at(&mut runner, 2);
    select_behavior(&mut runner, "life");
    select_behavior(&mut runner, "sequencer");
    assert!(!prepares(&mut runner));
    assert_eq!(stands(&runner), [1, 1]);
}

/// Prepare switched off on the page that plays picks that page, over an older pick that waits.
#[test]
fn prepare_off_on_the_playing_page_takes_a_waiting_pick_back() {
    let mut runner = paged(0);
    press_play(&mut runner);
    internal_pulses(&mut runner, 3);
    look_at(&mut runner, 3);
    set_prepare(&mut runner, true);
    assert_eq!(stands(&runner), [1, 1]);
    assert!(runner.change_is_queued());
    set_prepare(&mut runner, false);
    assert!(!runner.change_is_queued());
    internal_pulses(&mut runner, 96);
    assert_eq!(stands(&runner), [1, 1]);
}

/// While the transport is paused a page picked in any way, or handed over by Prepare, is the one that
/// plays at once: silent, open to presses, stepped by hand and played on from.
#[test]
fn a_page_picked_while_paused_plays_at_once() {
    let ways: [(&str, Act); 4] = [
        ("menu", |r| look_at(r, 2)),
        ("CC", |r| drop(send_cc(r, 1, 42))),
        ("Aux", |r| {
            let turn = json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 });
            device_input(r, turn);
        }),
        ("Prepare off", |r| {
            set_prepare(r, true);
            look_at(r, 2);
            set_prepare(r, false);
        }),
    ];
    let play = json!({ "type": "button_s", "pressed": true });
    for (way, pick) in ways {
        let mut runner = paged(0);
        runner.test_set_midi_enabled(true);
        map_cc(&mut runner, 0, PAGE_X);
        runner.aux_bindings[0] = Some(NativeAuxBinding {
            turn_key: Some(PAGE_X.into()),
            press_action: None,
        });
        press_play(&mut runner);
        internal_pulses(&mut runner, 27);
        device_input(&mut runner, play.clone());
        pick(&mut runner);
        assert_eq!(stands(&runner), [2, 2], "{way}");
        assert!(!runner.change_is_queued(), "{way}");
        let messages = runner.messages_without_snapshot().unwrap();
        assert!(musical_note_ons(&messages).is_empty(), "{way}");
        assert_eq!(runner.held_keys.held(0), Vec::<u8>::new(), "{way}");

        grid_tap(&mut runner, 3, 0);
        assert_eq!(shown_tiles(&runner, 0), [3], "{way}");
        assert_eq!(runner.held_keys.held(0), Vec::<u8>::new(), "{way}");
        held(&mut runner, "button_fn", |runner| {
            let messages = turn_main(runner, 1);
            assert_eq!(
                musical_note_ons(&messages).len(),
                1,
                "{way}: a step by hand"
            );
        });
        device_input(&mut runner, play.clone());
        let on = musical_note_ons(&internal_pulses(&mut runner, 12));
        assert_eq!(on.len(), 1, "{way}: column 4 of page 2");
        internal_pulses(&mut runner, 96);
        assert_eq!(stands(&runner), [2, 2], "{way}");
    }
}

/// A CC and an Aux turn Prepare, and a CC Page X under it, as the menu does.
#[test]
fn a_restart_keeps_every_page_prepare_and_a_held_tile() {
    for advance in [0, 4] {
        let mut runner = paged(advance);
        runner.layers[0].engine.tick().unwrap();
        set_prepare(&mut runner, true);
        look_at(&mut runner, 3);
        press(&mut runner, (2, ROWS[2]));
        let config = runner.layer_behavior_config(0);
        let world = runner.layers[0].engine.state().clone();
        runner.restart_layer_world(0, &config, |_| {}).unwrap();
        assert_eq!(*runner.layers[0].engine.state(), world, "Advance {advance}");
    }
}

#[test]
fn prepare_is_bindable() {
    let mut runner = paged(0);
    runner.test_set_midi_enabled(true);
    map_cc(&mut runner, 0, PREPARE);
    map_cc(&mut runner, 1, PAGE_X);
    press_play(&mut runner);
    send_cc(&mut runner, 1, 127);
    assert!(prepares(&mut runner));
    send_cc(&mut runner, 2, 127);
    assert_eq!(stands(&runner), [1, 3]);
    send_cc(&mut runner, 1, 0);
    assert!(!prepares(&mut runner));
    assert_eq!(runner.layers[0].waiting_page, Some(((3, 1), 96)));

    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some(PREPARE.into()),
        press_action: None,
    });
    let turn = json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 });
    device_input(&mut runner, turn);
    assert!(prepares(&mut runner));
}
