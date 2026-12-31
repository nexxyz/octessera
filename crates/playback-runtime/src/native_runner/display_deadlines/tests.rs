use super::super::{
    NativeParamBinding, NativeRunnerConfig, NativeToast, PendingNativeToast, TransportFlash,
};
use super::*;
use crate::native_runner::ModulationAxis;

const SNAPSHOT_TICK: Duration = Duration::from_millis(33);
const TOAST_SCROLL_WIDTH: usize = crate::oled_frame::TOAST_RECT.columns();
const FIRST_TOAST_STEP: Duration = Duration::from_millis(1_000);

fn runner_at(now: Instant) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner.test_set_display_time(now);
    runner.display.last_interaction_at = now;
    runner
}

#[test]
fn one_shot_deadlines_cover_native_display_transitions() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    runner.display.ui.dim_timer_seconds = 1;
    runner.display.ui.screen_sleep_seconds = 2;
    assert_eq!(
        runner.next_timed_display_snapshot_deadline(),
        Some(start + Duration::from_secs(1))
    );

    runner.display.ui.dim_timer_seconds = 0;
    assert_eq!(
        runner.next_timed_display_snapshot_deadline(),
        Some(start + Duration::from_secs(2))
    );

    runner.display.ui.screen_sleep_seconds = 0;
    runner.display.oled_mode = NativeOledMode::Splash;
    runner.display.oled_splash_until = Some(start + Duration::from_secs(3));
    assert_eq!(
        runner.next_timed_display_snapshot_deadline(),
        Some(start + Duration::from_secs(3))
    );

    runner.display.oled_mode = NativeOledMode::Normal;
    runner.display.oled_splash_until = None;
    runner.display.toast_expires_at = Some(start + Duration::from_secs(4));
    assert_eq!(
        runner.next_timed_display_snapshot_deadline(),
        Some(start + Duration::from_secs(4))
    );

    runner.display.toast_expires_at = None;
    runner.display.auto_save_flash_until = Some(start + Duration::from_secs(5));
    assert_eq!(
        runner.next_timed_display_snapshot_deadline(),
        Some(start + Duration::from_secs(5))
    );

    runner.display.auto_save_flash_until = None;
    runner.display.transients.trigger_event_dot(start);
    runner.display.transients.acknowledge_snapshot_pending();
    assert_eq!(
        runner.next_timed_display_snapshot_deadline(),
        Some(start + Duration::from_millis(200))
    );

    runner.display.transients.reset(start);
    runner
        .display
        .transients
        .trigger_transport_flash(TransportFlash::Beat, start);
    runner.display.transients.acknowledge_snapshot_pending();
    assert_eq!(
        runner.next_timed_display_snapshot_deadline(),
        Some(start + Duration::from_millis(90))
    );
}

#[test]
fn delayed_hint_and_queued_aux_toast_have_one_shot_deadlines() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    runner.display.ui.fn_held = true;
    runner.display.modifier_hint_started_at = Some(start);
    assert_eq!(
        runner.next_timed_display_snapshot_deadline(),
        Some(start + MODIFIER_HINT_DELAY)
    );

    let mut runner = runner_at(start);
    runner.pending.pending_aux_turn_toast = Some(PendingNativeToast {
        head: "I1 Cutoff: ".into(),
        value: "56".into(),
    });
    runner.display.aux_turn_toast_cooldown_until = Some(start + Duration::from_millis(500));
    assert_eq!(
        runner.next_timed_display_snapshot_deadline(),
        Some(start + Duration::from_millis(500))
    );
}

#[test]
fn overdue_modifier_hint_reappears_immediately_after_toast_expiry() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    runner.display.ui.fn_held = true;
    runner.display.modifier_hint_started_at = Some(start);
    runner.display.toast = Some(NativeToast {
        message: "blocking".into(),
        shown_at: start,
    });
    let unblocked = start + Duration::from_secs(2);
    runner.display.toast_expires_at = Some(unblocked);
    runner.test_set_display_time(unblocked);

    assert_eq!(
        runner.next_timed_display_snapshot_deadline_after(Some(unblocked)),
        Some(unblocked)
    );
}

fn long_toast(runner: &mut NativeRunner, message: &str, shown_at: Instant) {
    runner.display.toast = Some(NativeToast {
        message: message.into(),
        shown_at,
    });
    runner.display.toast_expires_at = None;
    runner.display.ui.dim_timer_seconds = 0;
    runner.display.ui.screen_sleep_seconds = 0;
}

#[test]
fn toast_scroll_steps_are_state_deadlines_after_the_last_snapshot() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    long_toast(&mut runner, &"a".repeat(TOAST_SCROLL_WIDTH + 3), start);

    assert_eq!(
        runner.next_display_state_deadline_after(Some(start)),
        Some(start + FIRST_TOAST_STEP)
    );
    assert_eq!(
        runner.next_display_state_deadline_after(Some(start + Duration::from_millis(999))),
        Some(start + FIRST_TOAST_STEP)
    );
    assert_eq!(
        runner.next_display_state_deadline_after(Some(start + FIRST_TOAST_STEP)),
        Some(start + Duration::from_millis(1_200))
    );
    assert_eq!(
        runner.next_continuous_display_snapshot_deadline(start, SNAPSHOT_TICK),
        None
    );
}

#[test]
fn a_toast_step_that_came_due_stays_due_until_a_snapshot_shows_it() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    long_toast(&mut runner, &"a".repeat(TOAST_SCROLL_WIDTH + 3), start);
    let later = start + Duration::from_millis(1_050);
    runner.test_set_display_time(later);

    let deadline = runner
        .next_display_state_deadline_after(Some(start + Duration::from_millis(900)))
        .unwrap();

    assert!(deadline <= later, "{:?}", deadline.duration_since(start));
}

#[test]
fn toast_scroll_deadline_stops_once_its_end_shows() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    let end = Duration::from_millis(800 + 200 * 3);
    long_toast(&mut runner, &"a".repeat(TOAST_SCROLL_WIDTH + 3), start);

    assert_eq!(
        runner.next_display_state_deadline_after(Some(start + end - Duration::from_millis(1))),
        Some(start + end)
    );
    assert_eq!(
        runner.next_display_state_deadline_after(Some(start + end)),
        None
    );
}

#[test]
fn aux_turn_toast_schedules_no_scroll_steps() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    runner.display.held_turn_toast =
        Some(("I1 Filter Cutoff: ".into(), "I1 Filter Cutoff: ".into()));
    long_toast(&mut runner, "I1 Filter Cutoff: 56", start);

    assert_eq!(runner.next_display_state_deadline_after(Some(start)), None);
}

#[test]
fn toast_scroll_boundary_is_seventeen_columns() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    long_toast(&mut runner, &"a".repeat(TOAST_SCROLL_WIDTH), start);
    assert_eq!(runner.next_display_state_deadline_after(Some(start)), None);

    long_toast(&mut runner, &"a".repeat(TOAST_SCROLL_WIDTH + 1), start);
    assert_eq!(
        runner.next_display_state_deadline_after(Some(start)),
        Some(start + FIRST_TOAST_STEP)
    );
}

#[test]
fn continuous_deadline_uses_attempt_time_for_a_long_row() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(NativeParamBinding {
        key: "layers.1.link.x.filterCutoff.enabled".into(),
        label: None,
        kind: "number".into(),
        min: Some(0),
        max: Some(100),
        step: Some(1),
        user_min: None,
        user_max: None,
        options: vec![],
        invert: false,
    });
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("param:0:x:0"));
    assert_eq!(
        runner.next_continuous_display_snapshot_deadline(start, SNAPSHOT_TICK),
        Some(start + SNAPSHOT_TICK)
    );
}

#[test]
fn a_row_beside_aux_caps_scrolls_from_a_shorter_label_than_without_them() {
    let mut runner = runner_at(Instant::now());
    let instrument_children = &runner.menu.root.children[2].children[0].children;
    let synth_group = instrument_children
        .iter()
        .position(|item| item.label == "Synth")
        .expect("synth group should exist");
    let filter = instrument_children[synth_group]
        .children
        .iter()
        .position(|item| item.label == "Filter")
        .expect("filter group should exist");
    runner.menu.state.stack = vec![2, 0, 2, filter];
    let shortest_scrolling_label = |runner: &NativeRunner| {
        let mut menu = runner.menu.snapshot();
        let selected = menu.selected_row.expect("selected row");
        (1..64).find(|length| {
            menu.rows[selected].as_mut().expect("row parts").label = "a".repeat(*length);
            selected_menu_label_overflows(runner, &menu)
        })
    };
    let beside_caps = shortest_scrolling_label(&runner).expect("a long label scrolls");
    runner.aux_auto_map_enabled = false;
    let without_caps = shortest_scrolling_label(&runner).expect("a long label scrolls");
    assert!(beside_caps < without_caps);
}

#[test]
fn continuous_deadline_is_absent_for_inactive_or_short_content() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    assert_eq!(
        runner.next_continuous_display_snapshot_deadline(start, SNAPSHOT_TICK),
        None
    );
    runner.display.toast = Some(NativeToast {
        message: "short".into(),
        shown_at: start,
    });
    runner.display.toast_expires_at = Some(start + Duration::from_secs(2));
    assert_eq!(
        runner.next_continuous_display_snapshot_deadline(start, SNAPSHOT_TICK),
        None
    );

    runner.display.toast = Some(NativeToast {
        message: "a".repeat(TOAST_SCROLL_WIDTH + 1),
        shown_at: start,
    });
    runner.display.toast_expires_at = Some(start - Duration::from_millis(1));
    assert_eq!(
        runner.next_continuous_display_snapshot_deadline(start, SNAPSHOT_TICK),
        None
    );
}

#[test]
fn failed_one_shot_snapshot_remains_due_until_retry() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    runner.display.ui.dim_timer_seconds = 0;
    runner.display.ui.screen_sleep_seconds = 0;
    runner.display.transients.trigger_event_dot(start);
    runner.display.transients.acknowledge_snapshot_pending();
    let expiry = start + Duration::from_millis(200);
    runner.test_set_display_time(expiry);
    runner.test_fail_next_snapshot();

    assert!(runner.messages_with_snapshot().is_err());
    assert!(runner.display.transients.snapshot_pending());
    assert_eq!(
        runner.next_timed_display_snapshot_deadline_after(Some(start)),
        Some(start)
    );

    runner.messages_with_snapshot().unwrap();
    assert!(!runner.display.transients.snapshot_pending());
    assert_eq!(
        runner.next_timed_display_snapshot_deadline_after(Some(start)),
        Some(start + Duration::from_millis(300))
    );
}
