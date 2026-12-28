//! Settings changed while a layer is paused: they count from the layer's own start, so it goes on as
//! one that got them at the moment it stopped.

use super::*;

/// L5 with four pages, each with its own grid row lit, turning every `advance` steps.
fn turn_pages(runner: &mut NativeRunner, advance: usize) {
    let page = |row: usize| (0..64).map(|tile| tile / 8 == row).collect::<Vec<_>>();
    let stored = (0..4).map(|row| json!({ "x": row + 1, "y": 1, "tiles": page(row) }));
    let state = json!({
        "width": 8, "height": 8, "tiles": page(0), "pages": stored.collect::<Vec<_>>(),
    });
    let config = json!({ "pagesX": 4, "advanceSteps": advance });
    let behavior = platform_core::get_native_behavior("sequencer").unwrap();
    runner
        .replace_layer_engine_with_config(PAGES, behavior, config.clone(), Some(state))
        .unwrap();
    runner.layers[PAGES].behavior_config = config;
}

/// `changes` made one after another on `make`'s layer while it is paused, and all at once on a twin that
/// goes on right where the first stopped: from there both play the same.
fn assert_edits_count_from_where_it_stopped(
    make: &dyn Fn() -> NativeRunner,
    layer: usize,
    from: u64,
    changes: &[(&str, &str)],
    case: &str,
) {
    let [mut runner, mut twin] = [make(), make()];
    set_launch_at(&mut runner, Beat);
    run_to(&mut runner, from);
    tap(&mut runner, PauseLayer, layer);
    while waits(&runner, layer) {
        internal_pulses(&mut runner, 1);
    }
    let stood_at = runner.transport.current_ppqn_pulse;
    run_to(&mut twin, stood_at - 1);
    set_launch_at(&mut twin, Beat);
    tap(&mut twin, PauseLayer, layer);
    internal_pulses(&mut twin, 1);
    let shown = place(&runner, layer).0;
    let set = |runner: &mut NativeRunner, (key, value): (&str, &str)| {
        runner.catch_up_menu();
        set_menu_enum(runner, &format!("layers.{layer}.{key}"), value);
    };
    for change in changes {
        internal_pulses(&mut runner, 37);
        set(&mut runner, *change);
        set(&mut twin, *change);
    }
    assert_eq!(place(&runner, layer).0, shown, "{case}: stands still");
    tap(&mut runner, PauseLayer, layer);
    while waits(&runner, layer) {
        internal_pulses(&mut runner, 1);
    }
    for clock in LayerClock::ALL {
        twin.set_clock_paused(layer, clock, false);
    }
    internal_pulses(&mut twin, 1);
    assert_eq!(
        runner.transport.layer_clocks[layer].behavior.ticks,
        twin.transport.layer_clocks[layer].behavior.ticks,
        "{case}"
    );
    assert_same_from_here(&mut runner, &mut twin, layer, case);
}

const SPEEDS: [&[(&str, &str)]; 3] = [
    &[("algorithmStep", "1/4T")],
    &[("algorithmStep", "1/4T"), ("algorithmStep", "1/16")],
    &[("algorithmStep", "1/16"), ("algorithmStep", "1/4")],
];

const SCANS: [&[(&str, &str)]; 2] = [
    &[("link.scanUnit", "1/16")],
    &[("link.scanUnit", "1/16"), ("link.scanDirection", "reverse")],
];

#[test]
fn a_paused_layer_goes_on_as_if_it_had_the_new_settings_when_it_stopped() {
    for layer in [PAGES, LOOPER, PATTERN] {
        for scans in [false, true] {
            let make = || {
                let mut runner = band();
                turn_pages(&mut runner, 3);
                if scans {
                    runner.layers[layer].link.scan_mode = ScanMode::Scanning;
                    scan_every_lit_step(&mut runner.layers[layer].link);
                }
                runner.refresh_all_layer_links();
                runner.rebuild_menu();
                press_play(&mut runner);
                runner
            };
            let changes = SPEEDS
                .into_iter()
                .chain(SCANS.into_iter().filter(|_| scans));
            for changes in changes {
                for from in [13, 40, 85] {
                    let case = format!("L{}, scans {scans}, {changes:?}, {from}", layer + 1);
                    assert_edits_count_from_where_it_stopped(&make, layer, from, changes, &case);
                }
            }
        }
    }
}
