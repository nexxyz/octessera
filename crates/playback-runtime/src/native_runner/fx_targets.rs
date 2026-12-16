use super::*;

pub(super) fn play_fx_tile_id(x: usize, y: usize) -> String {
    format!("momentary-fx:{x}:{y}")
}

/// Whether `id` is the Play FX tile id of tile (`x`, `y`), without building that id.
pub(super) fn is_play_fx_tile_id(id: &str, x: usize, y: usize) -> bool {
    id.strip_prefix("momentary-fx:")
        .and_then(|tile| tile.split_once(':'))
        .is_some_and(|(id_x, id_y)| id_x.parse() == Ok(x) && id_y.parse() == Ok(y))
}

pub(super) fn momentary_fx_target(value: &str) -> RuntimeMomentaryFxTarget {
    if let Some(index) = value
        .strip_prefix("fx_bus_")
        .and_then(|value| value.parse::<usize>().ok())
        .and_then(|value| value.checked_sub(1))
    {
        return RuntimeMomentaryFxTarget::FxBus { index };
    }
    if let Some(index) = value
        .strip_prefix("instrument_")
        .and_then(|value| value.parse::<usize>().ok())
        .and_then(|value| value.checked_sub(1))
    {
        return RuntimeMomentaryFxTarget::Instrument { index };
    }
    RuntimeMomentaryFxTarget::Global
}
