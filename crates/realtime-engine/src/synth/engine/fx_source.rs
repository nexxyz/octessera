use super::super::fx_params::{FxSource, FxSourceTap};

/// One frame of the signal an FX's Source and Source Tap pick: Post is after the source's fader.
/// A source that does not exist is silent.
pub(super) fn resolve_fx_source(
    (source, tap): (FxSource, FxSourceTap),
    instrument_out: &[f32],
    instrument_volume: &[f32],
    bus_input: &[f32],
    bus_volume: &[f32],
) -> f32 {
    let (signals, volumes, index) = match source {
        FxSource::Instrument(index) => (instrument_out, instrument_volume, index),
        FxSource::Bus(index) => (bus_input, bus_volume, index),
    };
    let signal = signals.get(index).copied().unwrap_or(0.0);
    match tap {
        FxSourceTap::Pre => signal,
        FxSourceTap::Post => signal * volumes.get(index).copied().unwrap_or(1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pre_taps_return_raw_values_and_post_taps_apply_only_the_source_fader() {
        for (source, tap, expected) in [
            (FxSource::Instrument(1), FxSourceTap::Pre, 0.75),
            (FxSource::Instrument(1), FxSourceTap::Post, 0.1875),
            (FxSource::Bus(1), FxSourceTap::Pre, -0.5),
            (FxSource::Bus(1), FxSourceTap::Post, -0.25),
            (FxSource::Bus(2), FxSourceTap::Post, 0.0),
        ] {
            let signal = resolve_fx_source(
                (source, tap),
                &[0.1, 0.75],
                &[0.9, 0.25],
                &[0.2, -0.5],
                &[0.8, 0.5],
            );
            assert_eq!(signal, expected, "{source:?} {tap:?}");
        }
    }
}
