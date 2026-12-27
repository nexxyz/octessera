use super::super::super::{NativeRunner, NativeRunnerConfig};
use super::prefix_line;
use crate::native_menu::{NativeMenuAction, NativeMenuItem, NativeMenuValue, PlatformAction};
use std::time::{Duration, Instant};

const SNAPSHOT_TICK: Duration = Duration::from_millis(33);

fn set_enum_option(item: &mut NativeMenuItem, key: &str, value: &str) -> bool {
    if item.key.as_deref() == Some(key) {
        if let NativeMenuValue::Enum { options, .. } = &mut item.value {
            options.fill(value.into());
            return true;
        }
    }
    item.children
        .iter_mut()
        .any(|child| set_enum_option(child, key, value))
}

fn runner_at(now: Instant) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    runner.test_set_display_time(now);
    runner.display.last_interaction_at = now;
    runner
}

#[test]
fn auto_mapped_action_rows_keep_equal_prefix_alignment() {
    assert_eq!(prefix_line(" !Do It".into(), Some("1!".into())), "1!Do It");
    assert_eq!(prefix_line(" !Do It".into(), Some("1!".into())), "1!Do It");
}

#[test]
fn auto_mapped_value_rows_keep_turn_prefix_alignment() {
    assert_eq!(
        prefix_line("  Cutoff".into(), Some("1-".into())),
        "1-Cutoff"
    );
    assert_eq!(
        prefix_line("  Cutoff".into(), Some("1-".into())),
        "1-Cutoff"
    );
}

#[test]
fn system_save_and_load_confirmations_fit_their_detail_on_one_line() {
    for (platform_action, detail) in [
        (PlatformAction::SystemSave, "Save System"),
        (PlatformAction::SystemLoad, "Load System"),
    ] {
        let mut runner = runner_at(Instant::now());
        let action = NativeMenuAction::PlatformEffect(platform_action);
        runner.display.confirm_dialog = runner.confirmation_for_action(&action);
        let snapshot = runner.snapshot().unwrap();
        let lines = snapshot["display"]["lines"].as_array().unwrap();

        assert_eq!(
            snapshot["display"]["title"],
            if detail == "Save System" {
                "Confirm Save"
            } else {
                "Confirm Load"
            }
        );
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], format!("{detail} settings?"));
        assert_eq!(lines[1], "Cancel");
        assert_eq!(lines[2], "Confirm");
        assert!(lines
            .iter()
            .all(|line| crate::oled_frame::body_text_fits(line.as_str().unwrap())));
    }
}

#[test]
fn a_long_preset_name_still_leaves_cancel_and_confirm_on_screen() {
    let mut runner = runner_at(Instant::now());
    let name = "a".repeat(96);
    let action = NativeMenuAction::PlatformEffect(PlatformAction::PresetLoad(name));
    runner.display.confirm_dialog = runner.confirmation_for_action(&action);
    let snapshot = runner.snapshot().unwrap();
    let lines = snapshot["display"]["lines"].as_array().unwrap();
    let rows = lines.len();

    assert_eq!(lines[rows - 2], "Cancel");
    assert_eq!(lines[rows - 1], "Confirm");
    assert!(lines[rows - 3].as_str().unwrap().ends_with(".."));
    assert_eq!(snapshot["selectedRow"], rows - 2);
}

#[test]
fn link_instrument_edit_detail_scrolls_on_timed_snapshots_only() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    let key = "layers.0.link.mapping.activate.slot";
    assert!(runner.menu.focus_item_key(key));
    assert!(set_enum_option(
        &mut runner.menu.root,
        key,
        "I1: This Long Instrument Name Scrolls Across the OLED Display"
    ));
    runner.menu.state.editing = true;

    let menu = runner.menu.snapshot();
    let detail_row = menu.selected_row.expect("selected row");
    assert_eq!(
        menu.rows[detail_row].as_ref().map(|row| row.value.as_str()),
        Some("I1: This Long Instrument Name Scrolls Across the OLED Display")
    );
    assert_eq!(
        menu.full_lines[detail_row].as_deref(),
        Some("  Tile On Inst I1: This Long Instrument Name Scrolls Across the OLED Display")
    );
    assert_eq!(
        runner.next_continuous_display_snapshot_deadline(start, SNAPSHOT_TICK),
        Some(start + SNAPSHOT_TICK)
    );

    let first = runner.display_snapshot(menu);
    assert_eq!(
        first.full_lines[detail_row].as_deref(),
        Some("  Tile On Inst I1: This Long Instrument Name Scrolls Across the OLED Display")
    );
    assert!(first.lines.len() <= 8);
    runner.display.menu_scroll_offset = 8;
    let next_attempt = start + SNAPSHOT_TICK;
    assert_eq!(
        runner.next_continuous_display_snapshot_deadline(next_attempt, SNAPSHOT_TICK),
        Some(next_attempt + SNAPSHOT_TICK)
    );
    let scrolled = runner.display_snapshot(runner.menu.snapshot());
    assert_ne!(first.lines[detail_row], scrolled.lines[detail_row]);
    assert!(scrolled.lines.len() <= 8);

    assert!(runner.menu.focus_item_key("layers.0.link.pitch.scale"));
    runner.menu.state.editing = true;
    assert_eq!(
        runner.next_continuous_display_snapshot_deadline(next_attempt, SNAPSHOT_TICK),
        None
    );
}

#[test]
fn live_inst_edit_detail_scrolls_like_the_link_instrument_rows() {
    let start = Instant::now();
    let mut runner = runner_at(start);
    let key = "layers.0.link.liveInst";
    assert!(runner.menu.focus_item_key(key));
    assert!(set_enum_option(
        &mut runner.menu.root,
        key,
        "I1: This Long Instrument Name Scrolls Across the OLED Display"
    ));
    runner.menu.state.editing = true;
    assert_eq!(
        runner.next_continuous_display_snapshot_deadline(start, SNAPSHOT_TICK),
        Some(start + SNAPSHOT_TICK)
    );
    let menu = runner.menu.snapshot();
    let detail_row = menu.selected_row.expect("selected row");
    let first = runner.display_snapshot(menu);
    runner.display.menu_scroll_offset = 8;
    let scrolled = runner.display_snapshot(runner.menu.snapshot());
    assert_ne!(first.lines[detail_row], scrolled.lines[detail_row]);
}

#[test]
fn header_rule_uses_the_current_menu_area_colour() {
    use crate::oled_frame::{render_oled_frame, OledPresentationMetrics};
    use platform_core::palette;

    let mut runner = runner_at(Instant::now());
    runner.display.ui.display_brightness = 16;
    for (key, expected, rule) in [
        (None, palette::GRAY_RGB565, 0x8410),
        (Some("behaviorId"), palette::GREEN_RGB565, 0x3C04),
        (Some("play.xy.smoothingMs"), palette::YELLOW_RGB565, 0x9C25),
    ] {
        if let Some(key) = key {
            assert!(runner.menu.focus_item_key(key), "{key}");
        }
        let input = runner
            .capture_presentation_scene(false)
            .unwrap()
            .oled_presentation_input(OledPresentationMetrics::default(), None);
        assert_eq!(input.display.title_color, expected, "{key:?}");
        let frame = render_oled_frame(&input);
        let pixel = |x: usize, y: usize| {
            let offset = (y * 128 + x) * 2;
            u16::from_be_bytes([frame[offset], frame[offset + 1]])
        };
        assert!((0..128).all(|x| pixel(x, 8) == rule), "{key:?}");
        assert!((0..128).all(|x| pixel(x, 9) != rule), "{key:?}");
    }
}

#[test]
fn a_selected_row_asks_for_scroll_ticks_only_when_it_scrolls() {
    let start = Instant::now();
    for length in 8..28 {
        let mut runner = runner_at(start);
        runner.layers[0].param_mods.x[0] = Some(super::super::super::NativeParamBinding {
            key: "instruments.0.sample.filter.resonance".into(),
            label: Some("a".repeat(length)),
            kind: "number".into(),
            min: Some(0.0),
            max: Some(100.0),
            step: Some(1.0),
            user_min: None,
            user_max: None,
            options: vec![],
            invert: false,
        });
        runner.rebuild_menu();
        assert!(runner.menu.focus_item_key("param:0:x:0"));
        let shown = |runner: &mut NativeRunner, ticks: usize| {
            runner.display.menu_scroll_offset = ticks;
            let display = runner.display_snapshot(runner.menu.snapshot());
            let row = display.selected_row.expect("selected row");
            (
                display.lines[row].clone(),
                display.rows[row]
                    .as_ref()
                    .map(|row| (row.label.clone(), row.value.clone())),
            )
        };
        let scrolls = shown(&mut runner, 0) != shown(&mut runner, 8);
        runner.display.menu_scroll_offset = 0;
        assert_eq!(
            runner
                .next_continuous_display_snapshot_deadline(start, SNAPSHOT_TICK)
                .is_some(),
            scrolls,
            "label length {length}"
        );
    }
}
