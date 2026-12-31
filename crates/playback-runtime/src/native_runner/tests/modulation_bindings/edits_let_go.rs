//! An edit that sets several rows at once takes them from the controls resting on them, so the next
//! full recomposition puts no old value back; the rows it does not set keep their control.

use super::offered_choices::{bound, set_enum, sweep, Control};
use super::*;
use crate::native_runner::modulation::source::ModulationSourceId;
use crate::native_runner::tests::in_place_menu_actions::confirm_key;

type Edit = fn(&mut NativeRunner);

/// What `kind` offers a control on I1.
fn bindable_rows(kind: InstrumentType) -> Vec<String> {
    let runner = bound("keys", with_type(kind), Control::CcIn, "transport.bpm");
    let mut rows = Vec::new();
    offered_bindings(
        &runner.menu.item_for_key("midiCc.0.target").unwrap(),
        &mut rows,
    );
    rows.retain(|spec| spec.key.starts_with("instruments.0."));
    rows.into_iter().map(|spec| spec.key).collect()
}

/// I1 is a `kind`; I2 is free and the others are taken.
fn with_type(kind: InstrumentType) -> impl Fn(&mut NativeRunner) {
    move |runner| {
        for slot in 0..INSTRUMENT_COUNT {
            runner.instruments[slot].kind = match slot {
                0 => kind,
                1 => InstrumentType::None,
                _ => InstrumentType::Synth,
            };
        }
    }
}

/// `edit`, made with a control resting at either end of each row I1 offers as a `kind`, leaves the
/// rows it sets as it sets them through a bus mute, until the control moves; `kept` rows stay
/// where the control holds them.
fn assert_lets_go(kind: InstrumentType, edit: Edit, kept: fn(&str) -> bool) {
    let mut untouched = bound("keys", with_type(kind), Control::CcIn, "transport.bpm");
    edit(&mut untouched);
    untouched.rebuild_menu();
    let (mut set, mut held_on) = (0, 0);
    for key in bindable_rows(kind) {
        let row = key.strip_prefix("instruments.0.").unwrap();
        for top in [false, true] {
            let mut runner = bound("keys", with_type(kind), Control::CcIn, &key);
            sweep(&mut runner, Control::CcIn, top);
            let held = shown(&mut runner, &key);
            if row == "type" && held.as_deref() != Some(kind.wire_name()) {
                continue;
            }
            edit(&mut runner);
            let edited = shown(&mut runner, &key);
            runner.toggle_bus_mute(0);
            assert_eq!(shown(&mut runner, &key), edited, "{key}, top {top}");
            if kept(row) {
                let resting = ModulationSourceId::midi_cc(0).unwrap();
                let holds = runner.modulation_process.has_source(resting);
                assert!(holds, "{key}, top {top} is still held");
                // The voice picker names its choices after their sounds: "V1: Kick".
                let choice = |value: Option<String>| match value {
                    Some(value) if row == "drum.voice" => Some(value[..2].to_string()),
                    value => value,
                };
                let [edited, held] = [edited, held].map(choice);
                assert_eq!(edited, held, "{key}, top {top} keeps its control");
                held_on += 1;
                continue;
            }
            assert_eq!(edited, untouched.menu_row_value(&key), "{key}, top {top}");
            set += 1;
            if edited.is_some() {
                sweep(&mut runner, Control::CcIn, !top);
                sweep(&mut runner, Control::CcIn, top);
                assert_eq!(shown(&mut runner, &key), held, "{key} moved to top {top}");
            }
        }
    }
    assert!(
        set > 0 && held_on > 0,
        "{kind:?}: {set} set, {held_on} kept"
    );
}

fn shown(runner: &mut NativeRunner, key: &str) -> Option<String> {
    runner.rebuild_menu();
    runner.menu_row_value(key)
}

#[test]
fn a_factory_load_lets_go_of_the_rows_it_sets_and_no_other() {
    assert_lets_go(
        InstrumentType::Synth,
        |runner| drop(confirm_key(runner, "synth.preset.0.organ")),
        |row| !row.starts_with("synth.") || row == "synth.amp.gainPct",
    );
    assert_lets_go(
        InstrumentType::Fm,
        |runner| drop(confirm_key(runner, "fm.preset.0.bell")),
        |row| !row.starts_with("fm.") || row == "fm.amp.gainPct",
    );
    assert_lets_go(
        InstrumentType::Pluck,
        |runner| drop(confirm_key(runner, "pluck.preset.0.steel")),
        |row| !row.starts_with("pluck.") || row == "pluck.amp.gainPct",
    );
}

#[test]
fn a_kit_load_lets_go_of_the_rows_it_sets_and_no_other() {
    assert_lets_go(
        InstrumentType::Drum,
        |runner| drop(confirm_key(runner, "drum.kit.0.tight")),
        |row| {
            !row.starts_with("drum.voices.")
                && !row.starts_with("drum.filter")
                && row != "drum.amp.velocitySensitivityPct"
        },
    );
    assert_lets_go(
        InstrumentType::Sampler,
        |runner| drop(confirm_key(runner, "sample.kit.0.synthkit")),
        |row| {
            !row.starts_with("sample.slots.")
                && !row.starts_with("sample.ampEnv.")
                && !row.starts_with("sample.filter")
                && row != "sample.amp.velocitySensitivityPct"
        },
    );
}

#[test]
fn load_defaults_lets_go_of_the_rows_it_sets_and_no_other() {
    let defaults: Edit = |runner| {
        assert!(runner.reset_instrument_type_to_defaults(0).is_some());
    };
    for kind in [
        InstrumentType::Synth,
        InstrumentType::Sampler,
        InstrumentType::Drum,
        InstrumentType::Fm,
        InstrumentType::Pluck,
        InstrumentType::Midi,
        InstrumentType::MidiDrum,
    ] {
        assert_lets_go(kind, defaults, |row| {
            let shared = !row.contains('.') && !row.starts_with("velocity");
            let kept = ["mixer.", "glide.", "vibrato.", "unison."];
            shared
                || kept.iter().any(|rows| row.starts_with(rows))
                || matches!(row, "sample.selectedSlot" | "drum.voice")
                || row.ends_with(".enabled")
                || row.ends_with(".channel")
        });
    }
}

#[test]
fn a_drum_voices_new_sound_lets_go_of_that_voice_alone() {
    assert_lets_go(
        InstrumentType::Drum,
        |runner| {
            // A control resting on the voice picker's top shows the last voice instead.
            let shown = (0..8).map(|voice| format!("instruments.0.drum.voices.{voice}.sound"));
            let mut shown = shown.filter(|key| runner.menu.item_for_key(key).is_some());
            let sound = shown.next().unwrap();
            set_enum(runner, &sound, "clap");
        },
        |row| !row.starts_with("drum.voices.0."),
    );
}

#[test]
fn a_reset_lets_go_of_every_row_of_the_instrument() {
    for row in ["type", "mixer.volume", "synth.osc1.levelPct"] {
        let key = format!("instruments.0.{row}");
        let mut runner = bound(
            "keys",
            with_type(InstrumentType::Synth),
            Control::CcIn,
            &key,
        );
        sweep(&mut runner, Control::CcIn, true);
        confirm_key(&mut runner, "instruments.0.reset");
        runner.toggle_bus_mute(0);
        assert_eq!(
            runner.instruments[0],
            NativeInstrumentSlot::reset(0),
            "{key}"
        );
    }
}

#[test]
fn a_clone_lets_go_of_every_row_of_the_slot_it_fills() {
    for row in ["type", "mixer.volume", "synth.osc1.levelPct"] {
        let key = format!("instruments.1.{row}");
        let all_synths = |runner: &mut NativeRunner| {
            with_type(InstrumentType::Synth)(runner);
            runner.instruments[1].kind = InstrumentType::Synth;
        };
        let mut runner = bound("keys", all_synths, Control::CcIn, &key);
        sweep(&mut runner, Control::CcIn, row != "type");
        runner.instruments[1].kind = InstrumentType::None;
        runner.rebuild_menu();
        confirm_key(&mut runner, "instruments.0.clone");
        let cloned = runner.instruments[1].clone();
        assert_eq!(cloned.kind, InstrumentType::Synth, "{row}");
        assert_eq!(cloned.volume, runner.instruments[0].volume, "{row}");
        assert_eq!(
            cloned.synth_config, runner.instruments[0].synth_config,
            "{row}"
        );
        runner.toggle_bus_mute(0);
        assert_eq!(runner.instruments[1], cloned, "{row}");
    }
}
