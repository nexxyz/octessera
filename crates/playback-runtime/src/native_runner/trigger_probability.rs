use super::{NativeLinkLayer, GRID_HEIGHT, GRID_WIDTH};
use platform_core::{TileTriggerIntent, TriggerAction};

platform_core::wire_name_enum! {
    /// A layer's trigger probability: every trigger off, the tile map, or every trigger on.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum TriggerProbabilityMode {
        Zero => "zero",
        Custom => "custom",
        Full => "full",
    }
}

platform_core::wire_name_enum! {
    /// One tile of a layer's custom trigger probability map.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum TileProbability {
        Zero => "zero",
        Low => "low",
        High => "high",
        Full => "full",
    }
}

impl TileProbability {
    /// The next state a probability stamp paints: zero, low, high, full, then zero again.
    pub(super) const fn next(self) -> Self {
        match self {
            Self::Zero => Self::Low,
            Self::Low => Self::High,
            Self::High => Self::Full,
            Self::Full => Self::Zero,
        }
    }

    /// The share of its triggers a tile painted so plays on `layer`.
    pub(super) fn pct(self, layer: &NativeLinkLayer) -> u8 {
        let (low, high) = (
            layer.trigger_probability_low_pct,
            layer.trigger_probability_high_pct,
        );
        match self {
            Self::Zero => 0,
            Self::Low => low.min(high),
            Self::High => high.max(low),
            Self::Full => 100,
        }
    }
}

pub(super) type TileProbabilityMap = [TileProbability; GRID_WIDTH * GRID_HEIGHT];

pub(super) const FULL_PROBABILITY_MAP: TileProbabilityMap =
    [TileProbability::Full; GRID_WIDTH * GRID_HEIGHT];

/// Whether `intent` plays: a note-off passes while the layer's Always Note Off is on; off, it rolls
/// like any other trigger, whatever its instrument.
pub(super) fn trigger_probability_allows(
    link_layer: Option<&NativeLinkLayer>,
    map: Option<&TileProbabilityMap>,
    rng: &mut u64,
    intent: &TileTriggerIntent,
) -> bool {
    if link_layer.is_some_and(|layer| {
        layer.always_note_off && layer.event(intent.kind).action == TriggerAction::NoteOff
    }) {
        return true;
    }
    let pct = trigger_probability_pct(link_layer, map, intent.x, intent.y);
    if pct == 0 {
        return false;
    }
    if pct >= 100 {
        return true;
    }
    next_probability_random(rng) < f64::from(pct) / 100.0
}

fn trigger_probability_pct(
    link_layer: Option<&NativeLinkLayer>,
    map: Option<&TileProbabilityMap>,
    x: usize,
    y: usize,
) -> u8 {
    let Some(layer) = link_layer else {
        return 100;
    };
    match layer.trigger_probability_mode {
        TriggerProbabilityMode::Zero => 0,
        TriggerProbabilityMode::Custom => {
            let tile = map
                .and_then(|map| map.get(y.saturating_mul(GRID_WIDTH).saturating_add(x)))
                .copied()
                .unwrap_or(TileProbability::Full);
            tile.pct(layer)
        }
        TriggerProbabilityMode::Full => 100,
    }
}

fn next_probability_random(rng: &mut u64) -> f64 {
    *rng = rng
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*rng >> 11) as f64) / ((1_u64 << 53) as f64)
}

pub(super) mod payload;
