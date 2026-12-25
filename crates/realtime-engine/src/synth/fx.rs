use super::fx_params::{FilterLfoKind, FxBusParams};
use super::runtime_state::*;
use super::types::*;
use std::f32::consts::PI;

mod algorithms;
pub(super) mod blend;
mod bus;
mod master;
mod state;
mod synced_rates;

pub use algorithms::REVERB_COMB_LENGTHS;
pub(super) use algorithms::{
    comb_bank_frame, comb_buffers, delay_line_state, follow_idle_source, process_bitcrusher,
    process_delay, resident_zeros, DELAY_MAX_MS,
};
pub(super) use bus::process_fx_bus_slot;
pub(super) use master::process_master_fx_slot;
#[cfg(test)]
pub(super) use state::fx_bus_state_matches_params;
pub(super) use state::{
    fx_bus_state_can_preserve, fx_bus_state_from_params, land_delay_time,
    master_fx_state_from_params, master_fx_state_matches_params, FxBusState, MasterFxState,
};
pub(super) use synced_rates::{clock_sync_mut, ClockRows, SyncedRates};
