//! Link > Lx > Arp: Mode, Speed, Timing and Gate, then Octaves, or in Custom the Pattern group
//! with its grid Assign, Degrees, Direction and Length.

use super::model_search::replace_group_children_containing_direct_key;
use super::{
    action_item, group, number_item, shown_while, wire_enum_item, NativeMenuAction, NativeMenuItem,
    NativeMenuModel, PlatformAction,
};
use crate::native_runner::{ArpDegrees, ArpDirection, ArpMode, ArpSpeed, ArpTiming, NativeLinkArp};
use platform_core::ShownWhile;

/// The layer's Arp rows as its Mode shows them, Mode alone while it is None; `every_row` holds
/// Octaves and Pattern both, for the binding pickers.
pub(super) fn arp_group(index: usize, arp: &NativeLinkArp, every_row: bool) -> NativeMenuItem {
    let prefix = format!("layers.{index}.link.arp");
    let custom = arp.mode == ArpMode::Custom;
    let mut rows = vec![
        wire_enum_item(
            "Speed",
            format!("{prefix}.speed"),
            ArpSpeed::ALL,
            ArpSpeed::wire_name,
            arp.speed,
        ),
        wire_enum_item(
            "Timing",
            format!("{prefix}.timing"),
            ArpTiming::ALL,
            ArpTiming::wire_name,
            arp.timing,
        ),
        number_item(
            "Gate",
            format!("{prefix}.gatePct"),
            i32::from(arp.gate_pct),
            1,
            100,
            1,
        ),
    ];
    if every_row || !custom {
        rows.push(number_item(
            "Octaves",
            format!("{prefix}.octaveSpread"),
            i32::from(arp.octave_spread),
            0,
            3,
            1,
        ));
    }
    let mode = wire_enum_item(
        "Mode",
        format!("{prefix}.mode"),
        ArpMode::ALL,
        ArpMode::wire_name,
        arp.mode,
    );
    let playing = ShownWhile::PickedOther {
        field: "mode",
        option: "none",
    };
    let rows = rows.into_iter().map(|row| shown_while(playing, row));
    let mut children = std::iter::once(mode).chain(rows).collect::<Vec<_>>();
    if every_row || custom {
        children.push(pattern_group(index, &prefix, arp));
    }
    group("Arp", children)
}

impl NativeMenuModel {
    /// Shows Octaves or, in Custom, the Pattern group after the layer's Arp Mode changes.
    pub fn show_link_arp_rows(&mut self, layer_index: usize, arp: &NativeLinkArp) {
        let open_path = self.open_path_rows();
        let rows = arp_group(layer_index, arp, false);
        replace_group_children_containing_direct_key(
            &mut self.root,
            &format!("layers.{layer_index}.link.arp.mode"),
            &rows.children,
        );
        self.keep_open_path(&open_path);
    }
}

fn pattern_group(index: usize, prefix: &str, arp: &NativeLinkArp) -> NativeMenuItem {
    group(
        "Pattern",
        vec![
            action_item(
                "Assign",
                format!("{prefix}.assign"),
                NativeMenuAction::PlatformEffect(PlatformAction::ArpPatternAssign(index)),
            ),
            wire_enum_item(
                "Degrees",
                format!("{prefix}.degrees"),
                ArpDegrees::ALL,
                ArpDegrees::wire_name,
                arp.pattern.degrees,
            ),
            wire_enum_item(
                "Direction",
                format!("{prefix}.direction"),
                ArpDirection::ALL,
                ArpDirection::wire_name,
                arp.pattern.direction,
            ),
            number_item(
                "Length",
                format!("{prefix}.length"),
                i32::from(arp.pattern.length),
                1,
                crate::native_runner::PATTERN_STEPS as i32,
                1,
            ),
        ],
    )
}
