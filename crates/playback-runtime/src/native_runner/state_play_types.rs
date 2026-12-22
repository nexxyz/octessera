//! The Play page's live state: the XY touch, its glides and bindings, and the Play FX tiles.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeXyTouch {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) display_x: f32,
    pub(super) display_y: f32,
    pub(super) active: bool,
}

impl Default for NativeXyTouch {
    /// Centered and not pressed.
    fn default() -> Self {
        Self {
            x: 0.5,
            y: 0.5,
            display_x: 0.5,
            display_y: 0.5,
            active: false,
        }
    }
}

/// The Play XY surface: the live touch and glides, and the saved axis bindings and options.
#[derive(Clone, Debug)]
pub(super) struct NativeXyState {
    pub(super) touch: NativeXyTouch,
    pub(super) release: String,
    pub(super) smoothing_ms: u16,
    pub(super) invert_x: bool,
    pub(super) invert_y: bool,
    pub(super) x_glide: Option<NativeXyGlide>,
    pub(super) y_glide: Option<NativeXyGlide>,
    pub(super) x_binding: Option<NativeParamBinding>,
    pub(super) y_binding: Option<NativeParamBinding>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeXyGlide {
    pub(super) from: f32,
    pub(super) target: f32,
    pub(super) started_at: Instant,
    pub(super) duration: Duration,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativePlayFxAssignment {
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) config: super::play_fx::config::PlayFxConfig,
}

/// A sounding Play FX type: the lit tile and the engine voice it drives, which a same-type sweep
/// takeover keeps from the tile that started it. `edits` are the rows turned since it began
/// sounding; the tile's own stored settings stay as they were.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct NativeActivePlayFx {
    pub(super) tile_id: String,
    pub(super) fx_type: String,
    pub(super) voice_id: String,
    pub(super) edits: std::collections::BTreeMap<String, i64>,
}
