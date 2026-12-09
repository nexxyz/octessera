use super::*;
use crate::native_runner::signal_view::SignalTapReader;
use crate::oled_frame::{OledPresentationInput, OledPresentationMetrics, OledSignalArea};
use realtime_engine::synth::{SignalSource, SignalTap};

fn press_main(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }));
}

fn presented(runner: &mut NativeRunner) -> OledPresentationInput {
    runner
        .capture_display_scene()
        .unwrap()
        .oled_presentation_input(OledPresentationMetrics::default(), None)
}

fn open_signal_view(key: &str) -> (NativeRunner, &'static SignalTap) {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    let tap: &'static SignalTap = Box::leak(Box::new(SignalTap::new()));
    runner.display.signal = SignalTapReader::new(tap);
    assert!(runner.menu.focus_item_key(key), "{key}");
    press_main(&mut runner);
    (runner, tap)
}

#[test]
fn signal_rows_name_their_instrument_bus_or_the_master() {
    for (key, source) in [
        ("signal.instrument.0", SignalSource::Instrument(0)),
        ("signal.bus.2", SignalSource::Bus(2)),
        ("signal.global", SignalSource::Master),
    ] {
        let (runner, _) = open_signal_view(key);
        assert_eq!(
            runner
                .display
                .full_screen_signal
                .as_ref()
                .map(|view| view.source),
            Some(source)
        );
    }
}

#[test]
fn a_stopped_signal_view_fills_the_body_with_a_flat_line_under_its_page() {
    let (mut runner, tap) = open_signal_view("signal.instrument.0");
    assert!(!runner.is_canonical_menu_presentation());
    let shown = presented(&mut runner);
    assert_eq!(shown.display.title, "/S/I1: Synth/Scope");
    assert!(shown.display.lines.is_empty());
    let view = shown.display.signal.unwrap();
    assert_eq!(view.area, OledSignalArea::Body);
    assert_eq!(*view.visual, crate::oled_frame::OledSignalVisual::Flat);
    assert_eq!(tap.selected(), None);
    assert_eq!(runner.display.signal.next_step_at(), None);
}

fn toast(runner: &NativeRunner) -> Option<&str> {
    runner
        .display
        .toast
        .as_ref()
        .map(|toast| toast.message.as_str())
}

#[test]
fn main_cycles_the_picture_turns_adjust_it_and_back_closes() {
    let (mut runner, _) = open_signal_view("signal.bus.0");
    let row = runner.menu.snapshot().selected_row;
    for label in ["Spectrum", "Waterfall", "Scope"] {
        press_main(&mut runner);
        assert!(presented(&mut runner).display.title.ends_with(label));
    }
    turn_main(&mut runner, 1);
    assert_eq!(runner.menu.snapshot().selected_row, row);
    assert_eq!(toast(&runner), Some("Window: 22 ms"));
    press_main(&mut runner);
    turn_main(&mut runner, 2);
    assert_eq!(toast(&runner), Some("Bands: 16"));
    press_main(&mut runner);
    turn_main(&mut runner, -1);
    assert_eq!(toast(&runner), Some("History: 4 s"));
    assert!(presented(&mut runner).display.title.ends_with("Waterfall"));

    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    device_input(&mut runner, json!({ "type": "button_a", "pressed": false }));
    assert!(runner.display.full_screen_signal.is_none());
    assert_eq!(runner.menu.current_key(), Some("signal.bus.0"));
    assert!(presented(&mut runner).display.signal.is_none());
}

#[test]
fn a_playing_signal_view_taps_its_own_source() {
    let start = Instant::now();
    let (mut runner, tap) = open_signal_view("signal.instrument.2");
    runner.display.transients.set_test_now(start);
    runner.transport.transport = RuntimeTransportState::Playing;
    let _ = presented(&mut runner);
    assert_eq!(tap.selected(), Some(SignalSource::Instrument(2)));
    let block: Vec<f32> = (0..2048).map(|frame| (frame as f32 * 0.05).sin()).collect();
    tap.publish_mono(block.into_iter(), 48_000);
    runner
        .display
        .transients
        .set_test_now(start + Duration::from_millis(66));
    let view = presented(&mut runner).display.signal.unwrap();
    assert!(matches!(
        *view.visual,
        crate::oled_frame::OledSignalVisual::Scope { .. }
    ));

    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    let _ = presented(&mut runner);
    assert_eq!(tap.selected(), None);
}

#[test]
fn a_longer_waterfall_reaches_the_scene_pump_less_often_and_the_band_shares_the_setting() {
    let start = Instant::now();
    let (mut runner, tap) = open_signal_view("signal.global");
    runner.display.transients.set_test_now(start);
    runner.transport.transport = RuntimeTransportState::Playing;
    press_main(&mut runner);
    press_main(&mut runner);
    turn_main(&mut runner, 2);
    assert_eq!(toast(&runner), Some("History: 32 s"));
    (runner.display.toast, runner.display.toast_expires_at) = (None, None);
    let _ = presented(&mut runner);
    assert_eq!(tap.selected(), Some(SignalSource::Master));
    runner.display.transients.acknowledge_snapshot_pending();
    let step = Duration::from_millis(66 * 4);
    assert_eq!(
        runner.next_timed_display_snapshot_deadline_after(Some(start)),
        Some(start + step)
    );
    let at = |offset: Duration| start + offset;
    runner
        .display
        .transients
        .set_test_now(at(step - Duration::from_millis(1)));
    assert_eq!(runner.pending_display_scene_generation(), None);
    runner.display.transients.set_test_now(at(step));
    assert!(runner.pending_display_scene_generation().is_some());

    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    let _ = super::device_config_apply::commit_setting(&mut runner, "homeVisual", 2);
    runner.menu.state.stack.clear();
    let band = presented(&mut runner).display.signal.unwrap();
    assert!(matches!(band.area, OledSignalArea::Band { .. }));
    runner.display.transients.acknowledge_snapshot_pending();
    assert_eq!(
        runner.next_timed_display_snapshot_deadline_after(Some(at(step))),
        Some(at(step) + step)
    );
}

#[test]
fn modifier_chords_pass_through_and_leaving_the_page_closes_the_signal_view() {
    let (mut runner, _) = open_signal_view("signal.instrument.0");
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    press_main(&mut runner);
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    let view = runner.display.full_screen_signal.as_ref().unwrap();
    assert_eq!(view.kind.label(), "Scope");
    assert!(runner.display.help_popup.is_some());
    assert!(presented(&mut runner).display.signal.is_none());
    runner.display.help_popup = None;
    runner.display.aux_mapping_peek_visible = false;

    runner.menu.state.stack.clear();
    assert!(runner.is_canonical_menu_presentation());
    let shown = presented(&mut runner).display.signal.unwrap();
    assert_eq!(shown.area, OledSignalArea::Band { slot: 4 });
    press_main(&mut runner);
    assert!(runner.display.full_screen_signal.is_none());
}

#[test]
fn an_aux_type_change_closes_the_signal_view_before_it_shows_a_midi_source() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    assert!(runner.menu.focus_item_key("aux:0:turn.instruments.0.type"));
    press_main(&mut runner);
    assert_eq!(
        runner.aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.turn_key.as_deref()),
        Some("instruments.0.type")
    );
    let tap: &'static SignalTap = Box::leak(Box::new(SignalTap::new()));
    runner.display.signal = SignalTapReader::new(tap);
    assert!(runner.menu.focus_item_key("signal.instrument.0"));
    press_main(&mut runner);
    runner.transport.transport = RuntimeTransportState::Playing;
    let _ = presented(&mut runner);
    assert_eq!(tap.selected(), Some(SignalSource::Instrument(0)));

    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    assert_eq!(runner.instruments[0].kind.wire_name(), "sampler");
    assert!(runner.shown_full_screen_signal().is_some());
    assert_eq!(tap.selected(), Some(SignalSource::Instrument(0)));
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
    );
    assert_eq!(runner.instruments[0].kind.wire_name(), "midi");
    assert!(runner.shown_full_screen_signal().is_none());
    assert!(presented(&mut runner).display.signal.is_none());
    assert_eq!(tap.selected(), None);
    press_main(&mut runner);
    assert!(runner.display.full_screen_signal.is_none());
}
