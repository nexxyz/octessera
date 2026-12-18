//! A keyboard's pitch bend on the I1 synth, then a preset load, Panic or Stop, then one note:
//! the load and Panic put the bend back at center, so the note sounds as in a session never
//! bent; Stop keeps a slot's own bend, so the note still sounds bent.
use crate::device_menu::{confirm, open, select, tap};
use crate::instruments::{log_spectrum, pitch_ratio};
use crate::midi::{enable_midi, start};
use crate::preset_loads::{load_preset, save_as};
use crate::support::{keep_audio, seed_scenario_store, session_root};
use octessera_desktop_lib::headless::HeadlessSession;
use playback_runtime::scenario::{button, press_main};

/// The log spectrum of the I1 synth while one note sounds after `then`, with the keyboard's
/// wheel all the way up first when `bent`.
fn note_spectrum(name: &str, bent: bool, then: fn(&mut HeadlessSession)) -> Vec<f64> {
    let root = session_root(name);
    let _ = std::fs::remove_dir_all(&root);
    seed_scenario_store(&root);
    let mut session = start(&root);
    enable_midi(&mut session);
    save_as(&mut session, "A");
    if bent {
        session.midi_in(&[0xE0, 0x7F, 0x7F]).unwrap();
        session.render(2048).unwrap();
    }
    then(&mut session);
    session.settle().unwrap();
    let rate = f64::from(session.sample_rate());
    session.render((0.2 * rate) as usize).unwrap();
    let from = session.audio().len() / 2 + (0.05 * rate) as usize;
    session.midi_in(&[0x90, 60, 99]).unwrap();
    session.render((0.4 * rate) as usize).unwrap();
    session.midi_in(&[0x80, 60, 0]).unwrap();
    session.settle().unwrap();
    keep_audio(&session, name);
    assert!(
        session.audio()[from * 2..(from + (0.3 * rate) as usize) * 2]
            .iter()
            .any(|sample| sample.abs() > 0.01),
        "{name}: the note is silent"
    );
    log_spectrum(&session, from, 0.3)
}

fn nothing(_: &mut HeadlessSession) {}

fn load(session: &mut HeadlessSession) {
    load_preset(session, "A");
    for _ in 0..20 {
        session.settle().unwrap();
        session.render(256).unwrap();
    }
}

fn panic(session: &mut HeadlessSession) {
    open(session, &["System"]);
    select(session, "Panic");
    tap(session, press_main());
    confirm(session);
}

fn stop(session: &mut HeadlessSession) {
    for (name, pressed) in [
        ("button_s", true),
        ("button_s", false),
        ("button_shift", true),
        ("button_s", true),
        ("button_s", false),
        ("button_shift", false),
    ] {
        tap(session, button(name, pressed));
    }
}

/// Within half a semitone of `expected`.
fn within_half_a_semitone(ratio: f64, expected: f64) -> bool {
    (ratio / expected).log2().abs() < 1.0 / 24.0
}

#[test]
fn a_preset_load_and_panic_put_a_keyboard_bend_back_at_center_and_stop_keeps_it() {
    let reference = note_spectrum("bend-rest-unbent", false, nothing);
    let bent = pitch_ratio(&reference, &note_spectrum("bend-rest-bent", true, nothing));
    // The wheel all the way up bends the note by the default Bend Range, two semitones.
    let full_bend = 2.0_f64.powf(2.0 / 12.0);
    assert!(
        within_half_a_semitone(bent, full_bend),
        "the wheel bends the note {bent:.3}x, expected {full_bend:.3}x"
    );
    for (name, then) in [
        ("bend-rest-load", load as fn(&mut HeadlessSession)),
        ("bend-rest-panic", panic),
    ] {
        let ratio = pitch_ratio(&reference, &note_spectrum(name, true, then));
        assert!(
            within_half_a_semitone(ratio, 1.0),
            "{name}: the note sounds {ratio:.3}x the unbent one, bent {bent:.3}x"
        );
    }
    let ratio = pitch_ratio(&reference, &note_spectrum("bend-rest-stop", true, stop));
    assert!(
        within_half_a_semitone(ratio, bent),
        "Stop keeps the slot's own bend: {ratio:.3}x the unbent note, bent {bent:.3}x"
    );
}
