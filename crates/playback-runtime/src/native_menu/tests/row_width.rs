use super::*;
use crate::native_menu::format::{format_item_bar_value, format_item_row};
use crate::native_runner::{NativeRunner, NativeRunnerConfig};
use crate::oled_frame::{
    menu_row_clips, menu_row_scrolls_value, menu_row_text_overflows, OledFont, OledMenuRowInput,
    OledMenuRowKind,
};

const FONTS: [OledFont; 2] = [OledFont::Octessera, OledFont::Original];

const NUMBER_SAMPLES: i32 = 2000;

pub(super) fn shown_values(item: &NativeMenuItem) -> Vec<NativeMenuValue> {
    match &item.value {
        NativeMenuValue::Enum { options, .. } => (0..options.len())
            .map(|selected| NativeMenuValue::Enum {
                options: options.clone(),
                selected,
            })
            .collect(),
        NativeMenuValue::Number {
            min,
            max,
            step,
            curve,
            ..
        } => {
            let stride = ((max - min) / NUMBER_SAMPLES).max(*step).max(1) as usize;
            (*min..=*max)
                .step_by(stride)
                .chain([*max])
                .map(|value| NativeMenuValue::Number {
                    value,
                    min: *min,
                    max: *max,
                    step: *step,
                    curve: *curve,
                })
                .collect()
        }
        NativeMenuValue::Bool { .. } => [false, true]
            .map(|value| NativeMenuValue::Bool { value })
            .to_vec(),
        other => vec![other.clone()],
    }
}

fn oled_row(item: &NativeMenuItem) -> Option<OledMenuRowInput> {
    Some(oled_input(format_item_row(item, false, false).1?))
}

fn oled_input(row: NativeMenuRow) -> OledMenuRowInput {
    OledMenuRowInput {
        kind: match row.kind {
            NativeMenuRowKind::Value => OledMenuRowKind::Value,
            NativeMenuRowKind::Group => OledMenuRowKind::Group,
            NativeMenuRowKind::Action => OledMenuRowKind::Action,
            NativeMenuRowKind::Entry => OledMenuRowKind::Entry,
            NativeMenuRowKind::Picker => OledMenuRowKind::Picker,
        },
        label: row.label,
        value: row.value,
        text_cursor: None,
        aux_cap: None,
        preview: false,
        active: false,
    }
}

#[test]
fn the_bpm_row_fits_the_widest_incoming_tempo() {
    let mut cfg = config();
    cfg.bpm = 240;
    let mut menu = NativeMenuModel::new(cfg);
    menu.incoming_bpm = Some(240);
    assert!(menu.focus_item_key("transport.bpm"));
    let shown = menu.snapshot();
    let row = shown.rows[shown.selected_row.unwrap()].clone().unwrap();
    assert_eq!(row.value, "240bpm (240)");
    let row = oled_input(row);
    for font in FONTS {
        assert!(!menu_row_clips(&row, false, font), "{font:?}");
    }
}

fn shows_a_name(item: &NativeMenuItem) -> bool {
    item.label.split_once(": ").is_some_and(|(scope, _)| {
        scope.len() > 1
            && scope.starts_with(['L', 'I', 'B'])
            && scope[1..].bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn first_clipped_row(item: &NativeMenuItem) -> Option<String> {
    if shows_a_name(item) {
        return None;
    }
    for value in shown_values(item) {
        let shown = NativeMenuItem {
            value,
            ..item.clone()
        };
        let Some(mut row) = oled_row(&shown) else {
            continue;
        };
        if row.kind == OledMenuRowKind::Entry {
            continue;
        }
        if matches!(item.value, NativeMenuValue::Text { .. }) {
            row.value = "W".repeat(40);
            if FONTS.into_iter().any(|font| {
                menu_row_text_overflows(&row, false, true, font)
                    && !menu_row_scrolls_value(&row, false, true, font)
            }) {
                return Some(format!("{} | <name>", row.label));
            }
            continue;
        }
        let bar = format_item_bar_value(&shown, "bar").is_some();
        let clips =
            |font| menu_row_clips(&row, false, font) || bar && menu_row_clips(&row, true, font);
        if FONTS.into_iter().any(clips) {
            return Some(format!("{} | {}", row.label, row.value));
        }
    }
    None
}

fn row_shape(item: &NativeMenuItem) -> String {
    let range = match &item.value {
        NativeMenuValue::Enum { options, .. } => options.join(","),
        NativeMenuValue::Number { min, max, step, .. } => format!("{min}..{max}/{step}"),
        NativeMenuValue::Group | NativeMenuValue::Action(_) => item.children.is_empty().to_string(),
        NativeMenuValue::Bool { .. } => "bool".into(),
        NativeMenuValue::Text { .. } => "text".into(),
    };
    format!("{}|{:?}|{range}", item.label, item.key)
}

fn collect_clipped(
    item: &NativeMenuItem,
    path: &str,
    seen: &mut std::collections::HashSet<String>,
    clipped: &mut std::collections::BTreeMap<String, String>,
) {
    let path = format!("{path} > {}", item.label);
    if let Some(row) = seen
        .insert(row_shape(item))
        .then(|| first_clipped_row(item))
        .flatten()
    {
        clipped
            .entry(row)
            .or_insert_with(|| format!("{path} [{}]", item.key.as_deref().unwrap_or("-")));
    }
    for child in &item.children {
        collect_clipped(child, &path, seen, clipped);
    }
}

pub(super) fn behavior_menus() -> Vec<NativeMenuModel> {
    platform_core::list_native_behavior_ids()
        .iter()
        .map(|behavior_id| {
            let runner = NativeRunner::new(NativeRunnerConfig {
                behavior_id: (*behavior_id).into(),
                ..NativeRunnerConfig::default()
            })
            .unwrap();
            NativeMenuModel::new(runner.menu_config())
        })
        .collect()
}

fn system_configs() -> Vec<NativeMenuConfig<'static>> {
    [
        crate::native_runner::UsbDataRole::Gadget,
        crate::native_runner::UsbDataRole::Host,
    ]
    .into_iter()
    .flat_map(|role| [(true, role, true), (true, role, false)])
    .chain([true, false].map(|midi| (false, crate::native_runner::UsbDataRole::Gadget, midi)))
    .map(|(raspberry, role, midi_to_computer)| {
        let mut cfg = config();
        cfg.board = true;
        cfg.hdmi_mode = crate::NativeHdmiMode::CycleBehaviors;
        cfg.usb_data_role_available = raspberry;
        cfg.usb_data_role = role;
        cfg.midi_to_computer = midi_to_computer;
        cfg
    })
    .collect()
}

#[test]
fn every_menu_row_fits_its_oled_slot_in_pixels() {
    let mut seen = std::collections::HashSet::new();
    let mut clipped = std::collections::BTreeMap::new();
    for menu in representative_help_menus()
        .into_iter()
        .chain(system_configs().into_iter().map(NativeMenuModel::new))
        .chain(behavior_menus())
    {
        for child in &menu.root.children {
            collect_clipped(child, "Menu", &mut seen, &mut clipped);
        }
    }
    let report: Vec<String> = clipped
        .iter()
        .map(|(row, path)| format!("{row:<36} {path}"))
        .collect();
    assert!(
        clipped.is_empty(),
        "{} clipped rows:\n{}",
        clipped.len(),
        report.join("\n")
    );
}

/// Every Play FX row, the note and fixed rows a Mode hides included, shows its label and every
/// value it offers unclipped on the OLED in both fonts.
#[test]
fn every_play_fx_row_fits_its_label_and_widest_value() {
    use crate::native_menu::play_fx_param_row;
    use crate::native_runner::play_fx::config::{play_fx_param_specs, play_fx_types};
    let clipped = play_fx_types()
        .flat_map(|fx_type| {
            play_fx_param_specs(fx_type)
                .iter()
                .map(move |spec| play_fx_param_row(fx_type, spec, spec.default))
        })
        .filter_map(|row| first_clipped_row(&row))
        .collect::<Vec<_>>();
    assert!(clipped.is_empty(), "clipped Play FX rows: {clipped:#?}");
}

/// A Saved Copies row, as long as a board without a clock numbers them, fits beside its `!`.
#[test]
fn the_longest_saved_copy_label_fits_its_row() {
    let copies: Vec<(String, String)> = ["Bak 12-28 23:58:58", "12-28 23:58:58 #20"]
        .into_iter()
        .map(|label| ("bak-1".into(), label.into()))
        .collect();
    let group = crate::native_menu::system_maintenance::saved_copies_group(&copies);
    let rows: Vec<_> = group
        .children
        .iter()
        .filter(|item| copies.iter().any(|(_, label)| *label == item.label))
        .collect();
    assert_eq!(rows.len(), copies.len());
    for item in rows {
        let row = oled_row(item).unwrap();
        assert_eq!(row.kind, OledMenuRowKind::Action);
        for font in FONTS {
            assert!(!menu_row_clips(&row, false, font), "{} {font:?}", row.label);
        }
    }
}
