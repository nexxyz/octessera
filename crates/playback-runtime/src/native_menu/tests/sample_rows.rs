use super::*;

#[test]
fn unavailable_sample_display_uses_basename_across_separators() {
    assert_eq!(
        sample_display_name(
            r"userdata\User Kit\missing.wav",
            NativeSampleAvailability::Unavailable
        ),
        "N/A-missing.wav"
    );
    assert_eq!(
        sample_display_name(
            "samples/Drum/kick/Kick2.wav",
            NativeSampleAvailability::Available
        ),
        "Kick2.wav"
    );
}

#[test]
fn sample_browser_label_includes_selected_slot_context_without_body_rows() {
    let mut instruments = [instrument(InstrumentType::Sampler)];
    instruments[0].selected_sample_slot = 2;
    let mut cfg = config();
    cfg.instruments = &instruments;
    let browser = NativeSampleBrowser {
        instrument_slot: 0,
        sample_slot: 2,
        dir: String::new(),
        entries: Some(vec![SampleEntry {
            name: "Long Folder Name".into(),
            path: "Long Folder Name".into(),
            is_dir: true,
        }]),
    };
    cfg.sample_browser = Some(&browser);

    let root = NativeMenuModel::new(cfg).root;
    let browser = find_item_by_key(&root, "sample.choose:0:2").unwrap();

    assert_eq!(browser.label, "S3 Browse");
    assert_eq!(browser.children[0].label, "..");
    assert_eq!(browser.children[1].label, "[Long Folder Name]");
}

#[test]
fn loaded_sample_row_shows_filename_idle_and_full_path_when_selected() {
    let mut instruments = [instrument(InstrumentType::Sampler)];
    instruments[0].selected_sample_slot = 2;
    instruments[0].sample_paths[2] = Some("Drum/kick/long-sample-file.wav".into());
    let mut cfg = config();
    cfg.instruments = &instruments;

    let root = NativeMenuModel::new(cfg.clone()).root;
    let loaded =
        find_item_by_key(&root, "sample.loaded:0:2:Drum/kick/long-sample-file.wav").unwrap();
    assert_eq!(loaded.label, "S3: long-sample-file.wav");
    assert_eq!(loaded.pick, NativeMenuPick::Value);

    let mut menu = NativeMenuModel::new(cfg);
    let path = find_path_by_key(
        &menu.root,
        "sample.loaded:0:2:Drum/kick/long-sample-file.wav",
    )
    .unwrap();
    menu.state.cursor = *path.last().unwrap();
    menu.state.stack = path[..path.len() - 1].to_vec();
    let snapshot = menu.snapshot();
    let selected_row = snapshot.selected_row.unwrap();
    assert!(snapshot
        .lines
        .iter()
        .any(|line| line.contains("sample-file")));
    assert_eq!(
        snapshot.rows[selected_row]
            .as_ref()
            .map(|row| (row.label.as_str(), row.value.as_str())),
        Some(("S3", "long-sample-file.wav"))
    );
}

#[test]
fn unavailable_loaded_sample_row_shows_na_filename_but_keeps_source_key() {
    let mut instruments = [instrument(InstrumentType::Sampler)];
    instruments[0].selected_sample_slot = 2;
    instruments[0].sample_paths[2] = Some("userdata/User Kit/missing.wav".into());
    let mut availability = [vec![NativeSampleAvailability::Unknown; 8]];
    availability[0][2] = NativeSampleAvailability::Unavailable;
    let mut cfg = config();
    cfg.instruments = &instruments;
    cfg.instrument_sample_availability = &availability;

    let mut menu = NativeMenuModel::new(cfg);
    let path = find_path_by_key(
        &menu.root,
        "sample.loaded:0:2:userdata/User Kit/missing.wav",
    )
    .unwrap();
    menu.state.cursor = *path.last().unwrap();
    menu.state.stack = path[..path.len() - 1].to_vec();
    let snapshot = menu.snapshot();
    let selected_row = snapshot.selected_row.unwrap();

    assert_eq!(
        snapshot.rows[selected_row]
            .as_ref()
            .map(|row| (row.label.as_str(), row.value.as_str())),
        Some(("S3", "N/A-missing.wav"))
    );
    assert_eq!(
        find_item_by_key(
            &menu.root,
            "sample.loaded:0:2:userdata/User Kit/missing.wav"
        )
        .unwrap()
        .value,
        NativeMenuValue::Action(NativeMenuAction::PlatformEffect(
            PlatformAction::SampleOpen {
                instrument_slot: 0,
                sample_slot: 2,
                dir: "userdata/User Kit".into()
            }
        ))
    );
}

#[test]
fn sample_browser_empty_and_long_name_rows_preserve_display_contract() {
    let instruments = [instrument(InstrumentType::Sampler)];
    let mut cfg = config();
    cfg.instruments = &instruments;
    cfg.sample_favourite_dirs = &[];
    cfg.sample_builtin_favourite_dirs = &[];
    let browser = NativeSampleBrowser {
        instrument_slot: 0,
        sample_slot: 0,
        dir: String::new(),
        entries: Some(vec![]),
    };
    cfg.sample_browser = Some(&browser);

    let root = NativeMenuModel::new(cfg.clone()).root;
    let browser = find_item_by_key(&root, "sample.choose:0:0").unwrap();
    let labels = browser
        .children
        .iter()
        .map(|child| child.label.as_str())
        .collect::<Vec<_>>();

    assert!(labels.contains(&".."));
    assert!(labels.contains(&"(empty)"));

    let browser = NativeSampleBrowser {
        instrument_slot: 0,
        sample_slot: 0,
        dir: String::new(),
        entries: Some(vec![
            SampleEntry {
                name: "Extremely Long Directory Name".into(),
                path: "Extremely Long Directory Name".into(),
                is_dir: true,
            },
            SampleEntry {
                name: "extremely-long-sample-file.wav".into(),
                path: "extremely-long-sample-file.wav".into(),
                is_dir: false,
            },
        ]),
    };
    cfg.sample_browser = Some(&browser);

    let root = NativeMenuModel::new(cfg.clone()).root;
    let browser = find_item_by_key(&root, "sample.choose:0:0").unwrap();
    assert!(browser
        .children
        .iter()
        .any(|child| { child.label.starts_with('[') && child.label.contains("Directory") }));
    assert!(browser
        .children
        .iter()
        .any(|child| child.label.contains("sample-file.wav")));

    let mut menu = NativeMenuModel::new(cfg);
    menu.state.stack = find_path_by_key(&menu.root, "sample.choose:0:0").unwrap();
    for line in menu.snapshot().lines {
        assert!(line.chars().count() <= 20, "row too wide: {line:?}");
    }
}
