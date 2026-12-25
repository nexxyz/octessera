//! FX parameters as their exact bits, so a comparison sees every field of every type.
use super::*;

#[derive(Debug, Eq, PartialEq)]
pub(super) struct FxParamBits {
    variant: u8,
    floats: [u32; 6],
    integers: [usize; 2],
    sync: [u32; 4],
}

fn sync_bits(sync: ClockSync) -> [u32; 4] {
    [
        u32::from(sync.mode),
        sync.pulses.to_bits(),
        u32::from(sync.lock),
        sync.phase_deg.to_bits(),
    ]
}

fn source_bits(source: FxSource, tap: FxSourceTap) -> [usize; 2] {
    let source = match source {
        FxSource::Instrument(index) => index * 2,
        FxSource::Bus(index) => index * 2 + 1,
    };
    [source, usize::from(tap == FxSourceTap::Post)]
}

pub(super) fn fx_param_bits(params: FxBusParams) -> FxParamBits {
    let mut bits = FxParamBits {
        variant: 0,
        floats: [0; 6],
        integers: [0; 2],
        sync: [0; 4],
    };
    match params {
        FxBusParams::None => {}
        FxBusParams::Tremolo {
            rate_hz,
            rate_sync,
            depth,
        } => {
            bits.sync = sync_bits(rate_sync);
            bits.variant = 1;
            bits.floats[0] = rate_hz.to_bits();
            bits.floats[1] = depth.to_bits();
        }
        FxBusParams::Delay {
            time_ms,
            time_sync,
            feedback,
            mix,
            spread,
        } => {
            bits.sync = sync_bits(time_sync);
            bits.variant = 2;
            bits.floats[0] = time_ms.to_bits();
            bits.floats[1] = feedback.to_bits();
            bits.floats[2] = mix.to_bits();
            bits.floats[3] = spread.to_bits();
        }
        FxBusParams::ModDelay {
            kind,
            rate_hz,
            rate_sync,
            depth_ms,
            base_ms,
            feedback,
            mix,
        } => {
            bits.sync = sync_bits(rate_sync);
            bits.variant = 3;
            bits.integers[0] = match kind {
                ModDelayKind::Vibrato => 0,
                ModDelayKind::Chorus => 1,
                ModDelayKind::Flanger => 2,
            };
            bits.floats[0] = rate_hz.to_bits();
            bits.floats[1] = depth_ms.to_bits();
            bits.floats[2] = base_ms.to_bits();
            bits.floats[3] = feedback.to_bits();
            bits.floats[4] = mix.to_bits();
        }
        FxBusParams::FilterLfo {
            kind,
            rate_hz,
            rate_sync,
            depth,
            center_hz,
            q,
        } => {
            bits.sync = sync_bits(rate_sync);
            bits.variant = 4;
            bits.integers[0] = match kind {
                FilterLfoKind::FilterLfo => 0,
                FilterLfoKind::Wah => 1,
            };
            bits.floats[0] = rate_hz.to_bits();
            bits.floats[1] = depth.to_bits();
            bits.floats[2] = center_hz.to_bits();
            bits.floats[3] = q.to_bits();
        }
        FxBusParams::Reverb { mix, decay, damp } => {
            bits.variant = 5;
            bits.floats[0] = mix.to_bits();
            bits.floats[1] = decay.to_bits();
            bits.floats[2] = damp.to_bits();
        }
        FxBusParams::Glitch {
            chance,
            slice_ms,
            slice_sync,
            mix,
        } => {
            bits.sync = sync_bits(slice_sync);
            bits.variant = 6;
            bits.floats[0] = chance.to_bits();
            bits.floats[1] = slice_ms.to_bits();
            bits.floats[2] = mix.to_bits();
        }
        FxBusParams::AutoPan {
            rate_hz,
            rate_sync,
            depth,
        } => {
            bits.sync = sync_bits(rate_sync);
            bits.variant = 7;
            bits.floats[0] = rate_hz.to_bits();
            bits.floats[1] = depth.to_bits();
        }
        FxBusParams::Duck {
            source,
            source_tap,
            threshold,
            amount,
            attack_ms,
            release_ms,
            release_sync,
        } => {
            bits.sync = sync_bits(release_sync);
            bits.variant = 8;
            bits.integers = source_bits(source, source_tap);
            bits.floats[0] = threshold.to_bits();
            bits.floats[1] = amount.to_bits();
            bits.floats[2] = attack_ms.to_bits();
            bits.floats[3] = release_ms.to_bits();
        }
        FxBusParams::Gate {
            source,
            source_tap,
            threshold,
            amount,
            attack_ms,
            release_ms,
            release_sync,
        } => {
            bits.sync = sync_bits(release_sync);
            bits.variant = 15;
            bits.integers = source_bits(source, source_tap);
            bits.floats[0] = threshold.to_bits();
            bits.floats[1] = amount.to_bits();
            bits.floats[2] = attack_ms.to_bits();
            bits.floats[3] = release_ms.to_bits();
        }
        FxBusParams::FilterFollow {
            source,
            source_tap,
            center_hz,
            amount,
            q,
            attack_ms,
            release_ms,
            release_sync,
        } => {
            bits.sync = sync_bits(release_sync);
            bits.variant = 16;
            bits.integers = source_bits(source, source_tap);
            bits.floats[0] = center_hz.to_bits();
            bits.floats[1] = amount.to_bits();
            bits.floats[2] = q.to_bits();
            bits.floats[3] = attack_ms.to_bits();
            bits.floats[4] = release_ms.to_bits();
        }
        FxBusParams::Vocoder {
            source,
            source_tap,
            mix,
            shift_semis,
            noise,
            attack_ms,
            release_ms,
        } => {
            bits.variant = 17;
            bits.integers = source_bits(source, source_tap);
            bits.floats[0] = mix.to_bits();
            bits.floats[1] = shift_semis.to_bits();
            bits.floats[2] = noise.to_bits();
            bits.floats[3] = attack_ms.to_bits();
            bits.floats[4] = release_ms.to_bits();
        }
        FxBusParams::Saturator { drive, mix } => {
            bits.variant = 9;
            bits.floats[0] = drive.to_bits();
            bits.floats[1] = mix.to_bits();
        }
        FxBusParams::Distortion { drive, clip, mix } => {
            bits.variant = 10;
            bits.floats[0] = drive.to_bits();
            bits.floats[1] = clip.to_bits();
            bits.floats[2] = mix.to_bits();
        }
        FxBusParams::Bitcrusher {
            rate_div,
            bits: depth,
            mix,
        } => {
            bits.variant = 11;
            bits.integers[0] = rate_div as usize;
            bits.integers[1] = depth as usize;
            bits.floats[0] = mix.to_bits();
        }
        FxBusParams::Compressor {
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_db,
            mix,
        } => {
            bits.variant = 12;
            bits.floats[0] = threshold_db.to_bits();
            bits.floats[1] = ratio.to_bits();
            bits.floats[2] = attack_ms.to_bits();
            bits.floats[3] = release_ms.to_bits();
            bits.floats[4] = makeup_db.to_bits();
            bits.floats[5] = mix.to_bits();
        }
        FxBusParams::Eq {
            low_gain_db,
            mid_gain_db,
            mid_freq_hz,
            mid_q,
            high_gain_db,
            mix,
        } => {
            bits.variant = 13;
            bits.floats[0] = low_gain_db.to_bits();
            bits.floats[1] = mid_gain_db.to_bits();
            bits.floats[2] = mid_freq_hz.to_bits();
            bits.floats[3] = mid_q.to_bits();
            bits.floats[4] = high_gain_db.to_bits();
            bits.floats[5] = mix.to_bits();
        }
        FxBusParams::Vinyl {
            saturation,
            crackle,
            warp_depth,
            mix,
        } => {
            bits.variant = 14;
            bits.floats[0] = saturation.to_bits();
            bits.floats[1] = crackle.to_bits();
            bits.floats[2] = warp_depth.to_bits();
            bits.floats[3] = mix.to_bits();
        }
    }
    bits
}
