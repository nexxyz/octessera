//! The curve a source sweeps a number target along: the one its menu row steps by. It belongs to
//! the setting, so it is the same whether a Type, Mode or selection shows the row now or not.

use super::fx_param_specs::{fx_param_spec, fx_slot_param_key};
use crate::native_menu::{fx_param_curve, number_curve_for_key, NumberCurve};

pub(super) fn target_curve(key: &str) -> NumberCurve {
    fx_slot_param_key(key)
        .and_then(|(fx_type, field)| fx_param_spec(fx_type, field))
        .map_or_else(|| number_curve_for_key(key), fx_param_curve)
}
