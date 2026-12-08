use super::*;
use crate::native_menu::PlatformAction;
use crate::oled_frame::{render_oled_frame, OledAuxCap, OledPresentationMetrics};

fn fn_main_click(runner: &mut NativeRunner) {
    runner.skip_startup_splash();
    device_input(runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
    device_input(runner, json!({ "type": "button_fn", "pressed": false }));
}

/// The popup draws each encoder's cap once, beside its `Trn` line with its `Clk` line below,
/// each control followed by its target as the use toast shows it, wrapping onto the next lines.
fn assert_mapping_entry(popup: &NativeHelpPopup, cap: (u8, bool), control: &str, target: &str) {
    let (encoder, shift) = cap;
    let cap_at = popup
        .caps
        .iter()
        .position(|line_cap| *line_cap == Some(OledAuxCap { encoder, shift }))
        .unwrap_or_else(|| panic!("cap {cap:?} in {:?}", popup.caps));
    let lines = &popup.lines;
    assert!(lines[cap_at].starts_with("Trn "), "{cap:?}: {lines:?}");
    let at = cap_at
        + lines[cap_at..]
            .iter()
            .position(|line| line.starts_with(&format!("{control} ")))
            .unwrap();
    let shown = std::iter::once(&lines[at])
        .chain(
            lines[at + 1..]
                .iter()
                .take_while(|line| !line.starts_with("Trn ") && !line.starts_with("Clk ")),
        )
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        shown.starts_with(&format!("{control} {target}")),
        "{cap:?} {control}: {shown}"
    );
}

fn pixel(frame: &[u8], x: usize, y: usize) -> u16 {
    let offset = (y * 128 + x) * 2;
    u16::from_be_bytes([frame[offset], frame[offset + 1]])
}

/// Every scroll position of the popup in both glyph sets: each line with a cap draws it in the
/// gutter and no other line does, and every text line starts right of the gutter.
#[test]
fn the_aux_map_popup_draws_each_cap_in_the_gutter_beside_its_lines() {
    for font in ["octessera", "original"] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.display.ui.main_font = font.into();
        runner.menu.state.stack = synth_stack(&runner, "Filter");
        runner.menu.select_label("Cutoff");
        runner.shift_aux_bindings[1] = Some(NativeAuxBinding {
            turn_key: Some("masterVolume".into()),
            press_action: Some(NativeMenuAction::PlatformEffect(PlatformAction::MidiPanic)),
        });
        fn_main_click(&mut runner);
        let popup = runner.display.help_popup.clone().unwrap();
        let caps = popup.caps.iter().flatten().collect::<Vec<_>>();
        assert_eq!(caps.len(), 6);
        assert!((1..6).all(|index| !caps[..index].contains(&caps[index])));
        let last = popup.lines.len() + 1 - OLED_BODY_ROWS;
        for scroll in 0..=last {
            runner.display.help_popup.as_mut().unwrap().scroll = scroll;
            let input = runner
                .capture_presentation_scene(false)
                .unwrap()
                .oled_presentation_input(
                    OledPresentationMetrics::from_status(Some(0.1), false),
                    None,
                );
            let frame = render_oled_frame(&input);
            assert_eq!(input.display.lines.len(), OLED_BODY_ROWS);
            for row in 0..OLED_BODY_ROWS {
                let top = 11 + row * 13;
                let lit = |xs: std::ops::Range<usize>| {
                    xs.into_iter()
                        .any(|x| (top - 1..top + 10).any(|y| pixel(&frame, x, y) != 0))
                };
                let at = format!("{font} scroll {scroll} row {row}");
                let close = row == OLED_BODY_ROWS - 1;
                let cap = popup
                    .caps
                    .get(scroll + row)
                    .copied()
                    .flatten()
                    .filter(|_| !close);
                assert_eq!(lit(0..7), cap.is_some(), "{at}: cap");
                assert!(!lit(7..9), "{at}: gutter");
                if input.selected_row != Some(row) {
                    assert!(!lit(9..12), "{at}: text left of the gutter inset");
                    assert!(lit(12..124), "{at}: text");
                }
            }
        }
    }
}

#[test]
fn fn_main_opens_scrollable_aux_mapping_popup_and_aux_inputs_are_ignored() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.state.stack = synth_stack(&runner, "Filter");
    runner.menu.select_label("Cutoff");
    runner.menu.state.editing = true;
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some("masterVolume".into()),
        press_action: Some(NativeMenuAction::PlatformEffect(PlatformAction::MidiPanic)),
    });
    runner.shift_aux_bindings[2] = Some(NativeAuxBinding {
        turn_key: Some("masterVolume".into()),
        press_action: Some(NativeMenuAction::PlatformEffect(
            PlatformAction::PresetRefresh,
        )),
    });

    fn_main_click(&mut runner);
    let snapshot = runner.snapshot().unwrap();
    let popup = runner.display.help_popup.as_ref().unwrap();
    assert_eq!(snapshot["display"]["title"], "AUX MAP");
    assert_eq!(popup.lines[0], "Auto: Synth Filter");
    let volume = format!("Master Vol: {}", runner.display.ui.master_volume);
    assert_eq!(snapshot["display"]["lines"][1], format!("1-Trn {volume}"));
    assert_eq!(snapshot["display"]["lines"][2], "Clk MIDI Panic");
    assert_mapping_entry(popup, (1, false), "Trn", &volume);
    assert_mapping_entry(popup, (1, false), "Clk", "MIDI Panic");
    assert_mapping_entry(popup, (2, false), "Trn", "I1 Res: ");
    assert_mapping_entry(popup, (3, false), "Trn", "I1 Env");
    assert_mapping_entry(popup, (1, true), "Trn", "I1 Key");
    assert_mapping_entry(popup, (2, true), "Trn", "I1 Type: ");
    assert_mapping_entry(popup, (3, true), "Trn", &volume);
    assert_mapping_entry(popup, (3, true), "Clk", "Refresh");
    assert_eq!(popup.caps.iter().flatten().count(), 6);
    assert!(popup
        .lines
        .iter()
        .all(|line| crate::oled_frame::gutter_text_fits(line)));
    assert!(!runner.display.ui.fn_held);
    assert!(runner.menu.state.editing);

    let volume = runner.display.ui.master_volume;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "main", "delta": 1 }),
    );
    assert_eq!(runner.display.help_popup.as_ref().unwrap().scroll, 1);
    let turn_output = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    let click_output = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );
    assert_eq!(runner.display.ui.master_volume, volume);
    assert!(!turn_output
        .iter()
        .chain(&click_output)
        .any(|message| matches!(
            message,
            RunnerMessage::PlatformEffects { effects }
                if effects.iter().any(|effect| matches!(effect, RuntimePlatformEffect::MidiPanic))
        )));
    assert!(runner.menu.state.editing);

    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    assert!(!runner.display.aux_mapping_peek_visible);
    assert!(runner.display.help_popup.is_none());
    assert!(runner.menu.state.editing);
}

#[test]
fn aux_mapping_popup_shows_empty_slots_stopped_and_playing_and_help_has_priority() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.aux_auto_map_enabled = false;
    fn_main_click(&mut runner);

    let popup = runner.display.help_popup.as_ref().unwrap();
    assert_eq!(popup.title, "AUX MAP");
    assert_eq!(popup.lines[1..], ["Trn -", "Clk -"].repeat(6));
    for shift in [false, true] {
        for encoder in 1..=3 {
            assert_mapping_entry(popup, (encoder, shift), "Trn", "-");
            assert_mapping_entry(popup, (encoder, shift), "Clk", "-");
        }
    }
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);

    fn_main_click(&mut runner);
    assert!(runner.display.help_popup.is_none() && !runner.display.aux_mapping_peek_visible);

    runner.transport.transport = RuntimeTransportState::Playing;
    fn_main_click(&mut runner);
    assert!(runner.display.aux_mapping_peek_visible);
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(!runner.display.aux_mapping_peek_visible);
    assert!(runner.display.help_popup.is_none());

    fn_main_click(&mut runner);
    device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": true }),
    );
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(!runner.display.aux_mapping_peek_visible);
    assert!(runner.display.help_popup.is_none());
    device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": false }),
    );

    assert!(runner.menu.focus_item_key("masterVolume"));
    fn_main_click(&mut runner);
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": true }),
    );
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(!runner.display.aux_mapping_peek_visible);
    assert!(runner
        .display
        .help_popup
        .as_ref()
        .is_some_and(|popup| popup.title.starts_with("Help:")));
    let menu_path = runner.menu.current_focus_path();
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(runner.display.help_popup.is_none());
    assert_eq!(runner.menu.current_focus_path(), menu_path);
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_shift", "pressed": false }),
    );
}

#[test]
fn prolonged_fn_hold_does_not_open_aux_mapping_popup() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    runner.test_set_display_time(Instant::now() + Duration::from_secs(2));

    assert!(!runner.display.aux_mapping_peek_visible);
    assert!(runner.display.help_popup.is_none());
}
