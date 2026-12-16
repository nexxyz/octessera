use crate::native_runner::InstrumentType;
use crate::protocol::SyncSource;

use super::binding_picker_rows::name_parameter_pickers;
use super::click_picker::name_click_pickers_from_menu;
use super::format_values::compact_route_value;
use super::fx::{fx_buses_group, global_fx_group};
use super::instrument_menu_config::instrument_menu_config;
use super::link::{link_layer_group, link_mappings_group};
use super::play::play_group;
use super::section_labels::{BUILD_LABEL, LINK_LABEL, SHAPE_LABEL};
use super::system::system_group;
use super::voice::instrument_group;
use super::{
    enum_item, number_item, selected_index, NativeMenuConfig, NativeMenuItem, NativeMenuPick,
    NativeMenuValue,
};

pub(super) fn build_root(config: &NativeMenuConfig, tree: &[NativeMenuItem]) -> NativeMenuItem {
    let sync_index = if config.sync_source == SyncSource::External {
        1
    } else {
        0
    };
    let mut root = NativeMenuItem {
        label: "Menu".into(),
        breadcrumb: None,
        key: None,
        value: NativeMenuValue::Group,
        children: vec![
            build_group(config),
            link_group(config),
            shape_group(config),
            play_group(config),
            NativeMenuItem {
                label: "".into(),
                breadcrumb: None,
                key: None,
                value: NativeMenuValue::Group,
                children: vec![],
                pick: NativeMenuPick::None,
            },
            system_group(config, sync_index),
        ],
        pick: NativeMenuPick::None,
    };
    name_parameter_pickers(&mut root, tree);
    name_click_pickers_from_menu(&mut root, tree);
    root
}

fn build_group(config: &NativeMenuConfig) -> NativeMenuItem {
    NativeMenuItem {
        label: BUILD_LABEL.into(),
        breadcrumb: None,
        key: None,
        value: NativeMenuValue::Group,
        children: config
            .layer_labels
            .iter()
            .enumerate()
            .map(|(index, label)| NativeMenuItem {
                label: label.clone(),
                breadcrumb: None,
                key: None,
                value: NativeMenuValue::Group,
                children: config
                    .build_items_by_layer
                    .get(index)
                    .cloned()
                    .unwrap_or_else(|| config.build_items.clone()),
                pick: NativeMenuPick::None,
            })
            .chain(std::iter::once(number_item(
                "Seed",
                "randomSeed",
                i32::from(config.random_seed),
                1,
                9999,
                1,
            )))
            .collect(),
        pick: NativeMenuPick::None,
    }
}

fn link_group(config: &NativeMenuConfig) -> NativeMenuItem {
    let instrument_options = config.instrument_labels.to_vec();
    NativeMenuItem {
        label: LINK_LABEL.into(),
        breadcrumb: None,
        key: None,
        value: NativeMenuValue::Group,
        children: config
            .layer_labels
            .iter()
            .enumerate()
            .zip(&config.link_layers)
            .map(|((index, label), sense)| {
                link_layer_group(index, label.clone(), &instrument_options, sense, config)
            })
            .chain([
                number_item("BPM", "transport.bpm", i32::from(config.bpm), 40, 240, 1),
                number_item(
                    "Swing A",
                    "transport.swingA",
                    i32::from(config.swing_a),
                    1,
                    7,
                    1,
                ),
                number_item(
                    "Swing B",
                    "transport.swingB",
                    i32::from(config.swing_b),
                    1,
                    7,
                    1,
                ),
                number_item(
                    "Vel Scale",
                    "sound.velocityScalePct",
                    i32::from(config.velocity_scale_pct),
                    0,
                    200,
                    5,
                ),
                enum_item(
                    "Vel Curve",
                    "sound.velocityCurve",
                    vec!["linear", "soft", "hard"],
                    selected_index(&["linear", "soft", "hard"], &config.velocity_curve),
                ),
                link_mappings_group(config),
            ])
            .collect(),
        pick: NativeMenuPick::None,
    }
}

fn shape_group(config: &NativeMenuConfig) -> NativeMenuItem {
    NativeMenuItem {
        label: SHAPE_LABEL.into(),
        breadcrumb: None,
        key: None,
        value: NativeMenuValue::Group,
        children: config
            .instrument_labels
            .iter()
            .enumerate()
            .map(|(index, label)| instrument_item(config, index, label))
            .chain([
                fx_buses_group(config.fx_buses, config.note_bpm),
                global_fx_group(
                    config.global_fx_slots,
                    config.global_fx_params,
                    config.note_bpm,
                ),
            ])
            .collect(),
        pick: NativeMenuPick::None,
    }
}

pub(super) fn instrument_item(
    config: &NativeMenuConfig,
    index: usize,
    label: &str,
) -> NativeMenuItem {
    let mut item = instrument_group(instrument_menu_config(
        config,
        index,
        instrument_item_label(config, index, label),
    ));
    item.breadcrumb = Some(instrument_breadcrumb_label(config, index, label));
    item
}

pub(super) fn instrument_item_label(
    config: &NativeMenuConfig,
    index: usize,
    base_label: &str,
) -> String {
    let short = instrument_breadcrumb_label(config, index, base_label);
    let slot = &config.instruments[index];
    let suffix = match slot.kind {
        InstrumentType::Midi => format!("ch{}", slot.midi_channel),
        InstrumentType::MidiDrum => format!("ch{}", slot.midi_drum.settings.channel),
        InstrumentType::None => return short,
        InstrumentType::Synth
        | InstrumentType::Fm
        | InstrumentType::Pluck
        | InstrumentType::Drum
        | InstrumentType::Sampler => {
            compact_route_value(slot.route.wire_name().unwrap_or_default())
        }
    };
    format!("{short} {suffix}")
}

fn instrument_breadcrumb_label(
    config: &NativeMenuConfig,
    index: usize,
    base_label: &str,
) -> String {
    let prefix = base_label.split_whitespace().next().unwrap_or(base_label);
    let kind =
        super::format_values::instrument_kind_label(config.instruments[index].kind.wire_name());
    format!("{prefix} {kind}")
}
