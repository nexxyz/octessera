//! Every help TSV row must be the help some live menu row shows; a row no menu state reaches is
//! dead text.

use super::help::same_help_entry;
use super::*;

#[test]
pub(crate) fn every_help_tsv_row_is_shown_for_some_live_menu_row() {
    let mut targets = representative_help_menus()
        .into_iter()
        .chain(rows_only_other_states_show())
        .chain(super::row_width::behavior_menus())
        .flat_map(|menu| menu.help_targets())
        .collect::<Vec<_>>();
    targets.sort_by(|a, b| {
        (&a.kind, &a.key, &a.path, a.board as u8).cmp(&(&b.kind, &b.key, &b.path, b.board as u8))
    });
    targets.dedup();
    targets.push(NativeMenuHelpTarget {
        path: "Performance View".into(),
        key: "view:performance".into(),
        kind: "view".into(),
        label: "Performance View".into(),
        board: HelpBoard::default(),
    });
    let shown = targets
        .iter()
        .filter_map(crate::native_help::resolve_native_help_entry)
        .collect::<Vec<_>>();
    let never_shown = crate::native_help::native_help_entries_for_tests()
        .iter()
        .filter(|entry| entry.key != "action:behavior_select:*")
        .filter(|entry| !shown.iter().any(|row| same_help_entry(entry, row)))
        .map(|entry| format!("{} {} {}", entry.title, entry.key, entry.path))
        .collect::<Vec<_>>();
    assert!(
        never_shown.is_empty(),
        "help TSV rows no live menu row shows: {never_shown:#?}"
    );
}

/// Menu states the representative menus leave out: Stamp mode, a non-favorite sample folder, a
/// note-gated synth on a bus and a note-gated MIDI Drum, every bus FX timing group in Note mode,
/// a note-rate Vibrato and a bound fader.
fn rows_only_other_states_show() -> Vec<NativeMenuModel> {
    let mut menus = Vec::new();
    let mut stamp_link = link_layer();
    stamp_link.note_stamps.mode = crate::native_runner::NoteMode::Stamp;
    let mut stamp = config();
    stamp.link_layers[0] = std::borrow::Cow::Borrowed(&stamp_link);
    menus.push(NativeMenuModel::new(stamp));

    let mut sampler_instruments = [instrument(InstrumentType::Sampler)];
    sampler_instruments[0].name = "sampler".into();
    let browser = NativeSampleBrowser {
        instrument_slot: 0,
        sample_slot: 0,
        dir: String::new(),
        entries: Some(Vec::new()),
    };
    let mut unfavored = config();
    unfavored.sample_browser = Some(&browser);
    unfavored.instruments = &sampler_instruments;
    menus.push(NativeMenuModel::new(unfavored));

    let mut gated_instruments = [instrument(InstrumentType::Synth)];
    gated_instruments[0].gate.by_note = true;
    gated_instruments[0].route = realtime_engine::synth::MixerRoute::FxBus(0);
    gated_instruments[0].vibrato.by_note = true;
    let mut gated = config();
    gated.instruments = &gated_instruments;
    menus.push(NativeMenuModel::new(gated));

    let mut gated_drums = [instrument(InstrumentType::MidiDrum)];
    gated_drums[0].midi_drum.settings.gate.by_note = true;
    let mut gated_drum = config();
    gated_drum.instruments = &gated_drums;
    menus.push(NativeMenuModel::new(gated_drum));

    let note_buses = FX_BUS_SLOT_OPTIONS
        .iter()
        .flat_map(|fx_type| {
            crate::native_runner::timing_rows::timing_groups(
                crate::native_runner::timing_rows::TimingSection::Fx,
                fx_type,
            )
        })
        .map(|group| {
            let mut buses = config().fx_buses.to_vec();
            buses[0].slots[0].fx_type = group.kind.into();
            buses[0].slots[0].params = serde_json::json!({ group.mode: 1 });
            buses
        })
        .collect::<Vec<_>>();
    for buses in &note_buses {
        let mut note_timed = config();
        note_timed.fx_buses = buses;
        menus.push(NativeMenuModel::new(note_timed));
    }

    let mut targeted = config();
    targeted.faders.targets[0][0] = Some(NativeParamBindingSpec {
        key: "masterVolume".into(),
        label: Some("Master Vol".into()),
        kind: "number".into(),
        min: Some(0),
        max: Some(100),
        step: Some(1),
        user_min: None,
        user_max: None,
        options: Vec::new(),
        invert: false,
    });
    menus.push(NativeMenuModel::new(targeted));

    menus
}
