//! A binding that switches an instrument's type keeps the menu where the user is: a focused row the
//! new type still has stays focused, editing or not; an edit on a row it lost ends on the slot's
//! Type row, inside an open binding picker on the picker's own Type entry; focus anywhere else is
//! left alone.

use super::arp_edits::bind;
use super::arp_runs::arp_runner;
use super::*;

/// A runner whose I1 is a Synth, its menu built for it, focused on `key`, editing it or not.
fn synth_focused_on(key: &str, editing: bool) -> NativeRunner {
    let mut runner = arp_runner(ArpMode::None, 0);
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.menu.rebuild(runner.menu_config());
    assert!(runner.menu.focus_item_key(key), "{key}");
    runner.menu.state.editing = editing;
    runner
}

/// A type binding that lands while a row of the slot's old type is being edited ends the edit and
/// moves focus to the slot's Type row, so the next turn edits nothing of the new type.
#[test]
fn a_type_binding_ends_an_edit_on_a_row_its_old_type_had() {
    let mut runner = synth_focused_on("instruments.0.synth.osc1.levelPct", true);

    bind(&mut runner, "instruments.0.type", json!("sampler"));
    assert_eq!(runner.menu.current_key(), Some("instruments.0.type"));
    assert!(!runner.menu.state.editing);
    let before = runner.instruments[0].clone();
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 3, "id": "main" }),
    );

    assert_eq!(runner.instruments[0].kind, InstrumentType::Sampler);
    assert_eq!(runner.instruments[0], before);
}

/// A row the new type keeps stays focused and edited, also where the new type moves it: a Drum
/// has no Note Mode row, so the rows after it sit one higher.
#[test]
fn a_type_binding_keeps_an_edit_on_a_row_the_new_type_keeps() {
    for to in ["sampler", "drum"] {
        let name = "instruments.0.autoName";
        let mut runner = synth_focused_on(name, true);

        bind(&mut runner, "instruments.0.type", json!(to));

        assert_eq!(runner.menu.current_key(), Some(name), "{to}");
        assert!(runner.menu.state.editing, "{to}");
    }
}

/// The re-find path runs: the kept row's place among its siblings moved with the new type.
#[test]
fn a_drum_has_its_auto_label_row_at_another_place_than_a_synth() {
    let place = |kind| {
        let mut runner = synth_focused_on("instruments.0.type", false);
        runner.instruments[0].kind = kind;
        runner.menu.rebuild(runner.menu_config());
        assert!(runner.menu.focus_item_key("instruments.0.autoName"));
        runner.menu.state.cursor
    };
    assert_ne!(place(InstrumentType::Synth), place(InstrumentType::Drum));
}

/// Inside an open binding picker, an edit on an entry the new type lost lands on the picker's own
/// Type entry and stays in the picker; a picker with no Type entry, as an LFO's, which takes no
/// type, lands on the picker's row, and a turn after edits nothing.
#[test]
fn a_type_binding_keeps_an_open_picker_open() {
    for (picker, lands_on) in [
        ("midiCc.0.target", "midiCc.0.target.instruments.0.type"),
        ("linkLfos.0.target", "linkLfos.0.target"),
    ] {
        let entry = format!("{picker}.instruments.0.synth.osc1.levelPct");
        let mut runner = synth_focused_on(&entry, true);

        bind(&mut runner, "instruments.0.type", json!("sampler"));
        let at = runner.menu.current_key().map(str::to_owned);
        let editing = runner.menu.state.editing;
        let before = runner.instruments[0].clone();
        device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "delta": 3, "id": "main" }),
        );

        assert_eq!(at.as_deref(), Some(lands_on), "{picker}");
        assert!(!editing, "{picker}");
        assert_eq!(runner.instruments[0], before, "{picker}");
    }
}

/// Focus on another instrument's row or in Link, edited or not, is left alone.
#[test]
fn a_type_binding_leaves_focus_elsewhere_alone() {
    for key in ["instruments.1.mixer.volume", "layers.0.link.arp.gatePct"] {
        let mut runner = synth_focused_on(key, true);

        bind(&mut runner, "instruments.0.type", json!("sampler"));

        assert_eq!(runner.menu.current_key(), Some(key), "{key}");
        assert!(runner.menu.state.editing, "{key}");
    }
}
