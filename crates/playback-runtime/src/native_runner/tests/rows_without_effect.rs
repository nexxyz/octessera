//! A menu row that does nothing with what the rows beside it hold is hidden, keeps its value and
//! comes back with it; the row being turned never moves.

use super::*;

fn shown_keys(runner: &NativeRunner) -> Vec<String> {
    let siblings = runner.menu.current_siblings();
    let keys = |index: usize| siblings[index].key.clone().unwrap_or_default();
    match runner.menu.shown_rows() {
        Some(shown) => shown.map(keys).collect(),
        None => (0..siblings.len()).map(keys).collect(),
    }
}

fn saved(runner: &NativeRunner) -> Value {
    runner.config_payload()["runtimeConfig"].take()
}

fn press(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
}

fn value(runner: &NativeRunner, key: &str) -> Option<String> {
    let number = || {
        runner
            .menu
            .number_for_key(key)
            .map(|value| value.to_string())
    };
    runner.menu.value_for_key(key).or_else(number)
}

/// Turns `decider`'s row with the knob until the menu holds `wanted`, staying on it, and returns
/// the rows its page then shows.
fn turned_to(runner: &mut NativeRunner, decider: &str, wanted: &str) -> Vec<String> {
    assert!(runner.menu.focus_item_key(decider), "{decider}");
    press(runner);
    assert!(runner.menu.state.editing, "{decider}");
    for delta in [-1, 1] {
        for _ in 0..300 {
            if value(runner, decider).as_deref() == Some(wanted) {
                break;
            }
            device_input(
                runner,
                json!({ "type": "encoder_turn", "id": "main", "delta": delta }),
            );
            assert_eq!(runner.menu.current_key(), Some(decider));
            assert!(runner.menu.state.editing, "{decider}");
        }
    }
    assert_eq!(value(runner, decider).as_deref(), Some(wanted));
    press(runner);
    shown_keys(runner)
}

/// Each `rows` shows only while `decider` holds something else than `off`; `on` brings it back
/// with the value it had, which stays saved in between.
fn assert_hides(runner: &mut NativeRunner, decider: &str, [off, on]: [&str; 2], rows: &[&str]) {
    let shown = turned_to(runner, decider, on);
    let place = |shown: &[String]| shown.iter().position(|key| key == decider);
    let at = place(&shown).unwrap();
    for row in rows {
        assert!(
            shown.iter().any(|key| key == row),
            "{row} at {on}: {shown:?}"
        );
    }
    let values = rows.iter().map(|row| value(runner, row));
    let values = values.collect::<Vec<_>>();
    let saved_before = saved(runner);
    let shown = turned_to(runner, decider, off);
    assert_eq!(place(&shown), Some(at));
    for row in rows {
        assert!(
            !shown.iter().any(|key| key == row),
            "{row} at {off}: {shown:?}"
        );
    }
    let shown = turned_to(runner, decider, on);
    for (row, before) in rows.iter().zip(values) {
        assert!(shown.iter().any(|key| key == row), "{row} back at {on}");
        assert_eq!(value(runner, row), before, "{row}");
    }
    assert_eq!(saved(runner), saved_before, "{decider}");
}

fn awake_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner
}

#[test]
fn an_event_without_an_instrument_hides_what_it_plays_there() {
    let mut runner = awake_runner();
    for event in ["activate", "deactivate"] {
        let row = |field: &str| format!("layers.0.link.mapping.{event}.{field}");
        let picked = value(&runner, &row("slot")).unwrap();
        assert_hides(
            &mut runner,
            &row("slot"),
            ["none", &picked],
            &[&row("action")],
        );
    }
    let shown = turned_to(&mut runner, "layers.0.link.mapping.stable.slot", "none");
    assert!(shown.contains(&"layers.0.link.mapping.stable.action".to_string()));
    assert!(shown.contains(&"layers.0.link.notePreview".to_string()));
}
