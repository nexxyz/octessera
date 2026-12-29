use super::binding_picker::parameter_picker_group;
use super::{
    bool_item, enum_item, number_item, selected_index, wire_enum_item, NativeMenuConfig,
    NativeMenuItem,
};
use crate::native_runner::launch::LAUNCH_AT_KEY;
use crate::native_runner::played_bends::{BEND_GLIDE_KEY, MAX_BEND_GLIDE_MS};
use crate::native_runner::LaunchAt;

pub(crate) const XY_GLIDE_MAX_MS: i32 = 5000;

/// The Transpose page's own setting: the bend strip's Bend Glide.
pub(super) fn transpose_settings_items(bend_glide_ms: u16) -> [NativeMenuItem; 1] {
    [number_item(
        "Bend Glide",
        BEND_GLIDE_KEY,
        i32::from(bend_glide_ms),
        0,
        MAX_BEND_GLIDE_MS,
        1,
    )]
}

/// The Launch page's own setting: Launch At.
pub(super) fn launch_at_item(launch_at: LaunchAt) -> NativeMenuItem {
    wire_enum_item(
        "Launch At",
        LAUNCH_AT_KEY,
        LaunchAt::ALL,
        LaunchAt::wire_name,
        launch_at,
    )
}

const XY_RELEASES: [&str; 2] = ["sample-hold", "reset-center"];

pub(super) fn xy_pad_items(config: &NativeMenuConfig) -> Vec<NativeMenuItem> {
    let [invert_x, invert_y, glide, release] = xy_settings_items(
        [config.xy_invert_x, config.xy_invert_y],
        config.xy_smoothing_ms,
        &config.xy_release,
    );
    vec![
        parameter_picker_group("X Axis", "xy:x".into(), config.xy_x_binding.as_ref()),
        invert_x,
        parameter_picker_group("Y Axis", "xy:y".into(), config.xy_y_binding.as_ref()),
        invert_y,
        glide,
        release,
    ]
}

/// The XY pad's own settings: Invert X, Invert Y, Glide and Release.
pub(super) fn xy_settings_items(
    [invert_x, invert_y]: [bool; 2],
    smoothing_ms: u16,
    release: &str,
) -> [NativeMenuItem; 4] {
    [
        bool_item("Invert X", "play.xy.invertX", invert_x),
        bool_item("Invert Y", "play.xy.invertY", invert_y),
        number_item(
            "Glide",
            "play.xy.smoothingMs",
            i32::from(smoothing_ms),
            0,
            XY_GLIDE_MAX_MS,
            1,
        ),
        enum_item(
            "Release",
            "play.xy.release",
            XY_RELEASES.to_vec(),
            selected_index(&XY_RELEASES, release),
        ),
    ]
}
