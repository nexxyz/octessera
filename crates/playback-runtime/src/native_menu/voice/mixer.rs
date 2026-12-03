use super::{enum_item, group, number_item, InstrumentMenuConfig, NativeMenuItem};
use realtime_engine::synth::MixerRoute;

pub(super) fn mixer_group(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    group(
        "Mixer",
        vec![
            enum_item(
                "Route",
                format!("{prefix}.mixer.route"),
                MixerRoute::ALL
                    .into_iter()
                    .filter_map(MixerRoute::wire_name)
                    .collect(),
                MixerRoute::ALL
                    .iter()
                    .position(|route| *route == config.slot.route)
                    .unwrap_or(0),
            ),
            number_item(
                "Volume",
                format!("{prefix}.mixer.volume"),
                i32::from(config.slot.volume),
                0,
                100,
                1,
            ),
            pan_item(config, prefix),
        ],
    )
}

fn pan_item(config: &InstrumentMenuConfig<'_>, prefix: &str) -> NativeMenuItem {
    if config.slot.route.bus_index().is_some() {
        group("Pan Pos: from bus", vec![])
    } else {
        number_item(
            "Pan Pos",
            format!("{prefix}.mixer.panPos"),
            i32::from(config.slot.pan_pos),
            0,
            32,
            1,
        )
    }
}
