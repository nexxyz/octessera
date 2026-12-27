//! An auto-mapped turn whose menu row is hidden is left out, and the player's own binding has it.

use super::*;

fn auto_runner(behavior: &str) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.skip_startup_splash();
    select_behavior(&mut runner, behavior);
    runner.aux_auto_map_enabled = true;
    runner.aux_priority = AuxPriority::Auto;
    runner
}

fn turns(runner: &NativeRunner) -> Vec<Option<String>> {
    let plain = (0..3).map(|index| runner.effective_aux_slot(index));
    let shifted = (0..3).map(|index| runner.effective_shift_aux_slot(index));
    plain
        .chain(shifted)
        .map(|slot| slot.turn.map(|turn| turn.label))
        .collect()
}

fn labels(expected: [&str; 6]) -> Vec<Option<String>> {
    expected
        .into_iter()
        .map(|label| (!label.is_empty()).then(|| label.to_owned()))
        .collect()
}

fn footer(runner: &NativeRunner, index: usize) -> Option<String> {
    let hints = runner.aux_hints();
    hints.normal[index]
        .turn
        .as_ref()
        .map(|turn| turn.text.clone())
}

/// One page: Page X, Page Y and Advance are off the page, so Aux 2 turns what the player bound to
/// it, in the menu and in the performance view; a second page brings Page X and Advance back.
#[test]
fn a_one_page_sequencer_leaves_its_page_turns_to_your_bindings() {
    let mut runner = auto_runner("sequencer");
    runner.aux_bindings[1] = Some(NativeAuxBinding {
        turn_key: Some("masterVolume".into()),
        press_action: None,
    });
    assert!(runner
        .menu
        .focus_item_key("layers.0.build.sequencer.pagesX"));
    let own = runner.aux_binding_key_label("masterVolume");
    let one_page = labels(["Step", &own, "", "", "", ""]);
    assert_eq!(turns(&runner), one_page);
    assert_eq!(footer(&runner, 1).as_deref(), Some(own.as_str()));
    assert_eq!(footer(&runner, 2), None);
    let volume = runner.menu.number_for_key("masterVolume");
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "id": "aux2", "delta": -1 }),
    );
    assert_ne!(runner.menu.number_for_key("masterVolume"), volume);

    for input in [
        json!({ "type": "encoder_press", "id": "main" }),
        json!({ "type": "encoder_turn", "id": "main", "delta": 1 }),
        json!({ "type": "encoder_press", "id": "main" }),
    ] {
        device_input(&mut runner, input);
    }

    assert_eq!(
        turns(&runner),
        labels(["Step", "Page X", "", "Advance", "", ""])
    );
    assert_eq!(footer(&runner, 1).as_deref(), Some("L1 Page X"));
}

#[test]
fn an_oscillator_maps_its_pulse_width_only_while_its_wave_is_pulse() {
    let mut runner = auto_runner("life");
    let wave = "instruments.0.synth.osc1.waveform";
    assert!(runner.menu.focus_item_key(wave));
    let mut seen = [false; 2];
    for _ in 0..8 {
        let pulse = runner.menu.value_for_key(wave).as_deref() == Some("pulse");
        let width = if pulse { "PW" } else { "" };
        assert_eq!(
            turns(&runner),
            labels(["Wave", "Level", "Detune", width, "Octave", ""])
        );
        seen[usize::from(pulse)] = true;
        device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 }),
        );
    }
    assert_eq!(seen, [true, true]);
}

fn keys(item: &crate::native_menu::NativeMenuItem, found: &mut Vec<String>) {
    found.extend(item.key.clone());
    for child in &item.children {
        keys(child, found);
    }
}

/// Every auto-mapped turn, on every menu row of every behavior and instrument type, is one of the
/// menu's rows, so none is searched for in the whole menu again and again.
#[test]
fn every_auto_mapped_turn_has_a_menu_row() {
    let mut missing = std::collections::BTreeSet::new();
    let kinds = [
        InstrumentType::Synth,
        InstrumentType::Fm,
        InstrumentType::Pluck,
        InstrumentType::Drum,
        InstrumentType::Sampler,
    ];
    for behavior in platform_core::list_native_behavior_ids() {
        let mut runner = auto_runner(behavior);
        for (instrument, kind) in runner.instruments.iter_mut().zip(kinds) {
            instrument.kind = kind;
        }
        runner.rebuild_menu();
        let mut rows = Vec::new();
        keys(&runner.menu.root, &mut rows);
        for row in rows {
            let map = runner.resolve_aux_auto_map("", Some(&row), None);
            for turn in map.into_iter().flatten().filter_map(|slot| slot.turn) {
                if runner.menu.item_for_key(&turn.key).is_none() {
                    missing.insert(format!("{row}: {}", turn.key));
                }
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}
