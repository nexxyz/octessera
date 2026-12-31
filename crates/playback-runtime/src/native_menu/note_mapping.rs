use super::{
    action_item, enum_item, group, mark_active, number_item, selected_index, wire_enum_item,
    NativeMenuItem, PlatformAction,
};
use crate::native_menu::{NativeMenuAction, NativeMenuPick, NativeMenuValue};
use crate::native_runner::{ArpDegrees, ArpMode, NativeLinkLayer, NoteMode};
use platform_core::RangeMode;

/// Link > Lx > Note Mapping: its Mode, then in Scale mode the scale rows and in Stamp mode the
/// stamp rows and what a Custom Arp takes from the scale; the layer keeps both sets of values.
pub(super) fn note_mapping_group(
    layer_index: usize,
    prefix: &str,
    sense: &NativeLinkLayer,
) -> NativeMenuItem {
    let mode = wire_enum_item(
        "Mode",
        format!("{prefix}.pitch.mode"),
        NoteMode::ALL,
        NoteMode::wire_name,
        sense.note_stamps.mode,
    );
    let rows = match sense.note_stamps.mode {
        NoteMode::Scale => scale_rows(layer_index, prefix, sense),
        NoteMode::Stamp => {
            let mut rows = stamp_rows(layer_index, prefix, sense);
            rows.extend(custom_arp_rows(layer_index, prefix, sense));
            rows
        }
    };
    group("Note Mapping", std::iter::once(mode).chain(rows).collect())
}

/// Note Mapping as the binding pickers offer it: every scale row.
pub(super) fn note_mapping_binding_rows(
    layer_index: usize,
    prefix: &str,
    sense: &NativeLinkLayer,
) -> NativeMenuItem {
    group("Note Mapping", scale_rows(layer_index, prefix, sense))
}

fn stamp_rows(layer_index: usize, prefix: &str, sense: &NativeLinkLayer) -> Vec<NativeMenuItem> {
    vec![
        number_item(
            "Tile Note",
            format!("{prefix}.pitch.tile.note"),
            i32::from(sense.note_stamps.selected),
            0,
            127,
            1,
        ),
        action_item(
            "Assign",
            format!("{prefix}.pitch.assign"),
            NativeMenuAction::PlatformEffect(PlatformAction::NoteStampAssign(layer_index)),
        ),
    ]
}

/// The scale rows a Custom Arp's degrees read, whatever the tiles play.
fn custom_arp_rows(
    layer_index: usize,
    prefix: &str,
    sense: &NativeLinkLayer,
) -> Vec<NativeMenuItem> {
    let degrees = (sense.arp.mode == ArpMode::Custom).then_some(sense.arp.pattern.degrees);
    match degrees {
        Some(ArpDegrees::LayerKey) => vec![
            note_set_item(layer_index, prefix, &sense.scale),
            root_item(prefix, sense),
        ],
        Some(ArpDegrees::NoteKey) => vec![note_set_item(layer_index, prefix, &sense.scale)],
        Some(ArpDegrees::Chromatic) | None => vec![],
    }
}

fn root_item(prefix: &str, sense: &NativeLinkLayer) -> NativeMenuItem {
    enum_item(
        "Root",
        format!("{prefix}.pitch.root"),
        platform_core::NOTE_SET_ROOTS.to_vec(),
        selected_index(platform_core::NOTE_SET_ROOTS, &sense.root),
    )
}

/// The Scale mode rows, most used first.
fn scale_rows(layer_index: usize, prefix: &str, sense: &NativeLinkLayer) -> Vec<NativeMenuItem> {
    let mut rows = vec![
        note_set_item(layer_index, prefix, &sense.scale),
        root_item(prefix, sense),
        number_item(
            "1st Note",
            format!("{prefix}.pitch.startingNote"),
            i32::from(sense.starting_note),
            0,
            127,
            1,
        ),
    ];
    let steps = [("X", "x", sense.x_steps), ("Y", "y", sense.y_steps)];
    for (label, key, steps) in steps {
        rows.push(number_item(
            format!("{label} Steps"),
            format!("{prefix}.pitch.{key}Steps"),
            steps,
            -16,
            16,
            1,
        ));
    }
    rows.extend([
        number_item(
            "Low Note",
            format!("{prefix}.pitch.lowestNote"),
            i32::from(sense.lowest_note),
            0,
            127,
            1,
        ),
        number_item(
            "High Note",
            format!("{prefix}.pitch.highestNote"),
            i32::from(sense.highest_note),
            0,
            127,
            1,
        ),
        wire_enum_item(
            "Out of Range",
            format!("{prefix}.pitch.outOfRange"),
            RangeMode::ALL,
            RangeMode::wire_name,
            sense.out_of_range,
        ),
    ]);
    rows
}

fn note_set_item(layer_index: usize, prefix: &str, selected_id: &str) -> NativeMenuItem {
    let ids = platform_core::note_set_ids().collect::<Vec<_>>();
    let children = platform_core::note_set_categories()
        .iter()
        .map(|category| note_set_category_item(*category, layer_index))
        .collect();
    let mut item = NativeMenuItem {
        label: "Scale".into(),
        breadcrumb: None,
        key: Some(format!("{prefix}.pitch.scale")),
        value: NativeMenuValue::Enum {
            options: ids.iter().map(|id| (*id).into()).collect(),
            selected: selected_index(&ids, selected_id),
        },
        children,
        pick: NativeMenuPick::Value,
    };
    mark_selected_note_set(&mut item);
    item
}

/// Points a note set picker's folders at its selected set; other items are left alone.
pub(super) fn mark_selected_note_set(item: &mut NativeMenuItem) {
    let NativeMenuValue::Enum { options, selected } = &item.value else {
        return;
    };
    if item.pick != NativeMenuPick::Value {
        return;
    }
    let Some(selected_id) = options.get(*selected).cloned() else {
        return;
    };
    mark_active(&mut item.children, &|entry| {
        matches!(
            &entry.value,
            NativeMenuValue::Action(NativeMenuAction::SelectNoteSet { note_set_id, .. })
                if *note_set_id == selected_id
        )
    });
}

fn note_set_category_item(
    category: platform_core::NoteSetCategory,
    layer_index: usize,
) -> NativeMenuItem {
    let children = std::iter::once(NativeMenuItem {
        label: "..".into(),
        breadcrumb: None,
        key: None,
        value: NativeMenuValue::Action(NativeMenuAction::NavigateBack),
        children: vec![],
        pick: NativeMenuPick::None,
    })
    .chain(
        platform_core::note_set_registry()
            .iter()
            .filter(move |note_set| note_set.category == category)
            .map(|note_set| NativeMenuItem {
                label: note_set.label.into(),
                breadcrumb: None,
                key: None,
                value: NativeMenuValue::Action(NativeMenuAction::SelectNoteSet {
                    layer_index,
                    note_set_id: note_set.id.into(),
                }),
                children: vec![],
                pick: NativeMenuPick::None,
            }),
    )
    .collect();
    NativeMenuItem {
        label: category.label().into(),
        breadcrumb: None,
        key: Some(format!("note_set.category.{}", category.id())),
        value: NativeMenuValue::Group,
        children,
        pick: NativeMenuPick::None,
    }
}
