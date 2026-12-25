//! How a bus or master FX slot's and a Play FX's stored params show: a timing group's Mode or
//! note row by its label, every other value in the unit its key names.

use super::{format_fixed, format_fixed_unit, format_hz, format_ms};
use crate::native_runner::timing_rows::{timing_row_label, TimingSection};
use realtime_engine::synth::REVERB_COMB_LENGTHS;

/// A bus or master FX slot parameter: a timing group's note row as its note value, any other
/// number in the unit its key names.
pub(super) fn format_fx_slot_param(key: &str, fx_type: &str, field: &str, raw: String) -> String {
    let Ok(value) = raw.parse::<i32>() else {
        return match (field, raw.as_str()) {
            ("sourceTap", "pre") => "Pre".into(),
            ("sourceTap", "post") => "Post".into(),
            _ => raw,
        };
    };
    timing_row_label(TimingSection::Fx, fx_type, field, i64::from(value))
        .map_or_else(|| format_fx_param_display(key, value), str::to_owned)
}

/// A Play FX parameter: stored whole, in the unit its key names.
pub(super) fn format_play_fx_param(fx_type: &str, param: &str, raw: &str) -> String {
    let value = raw.parse::<i32>().unwrap_or(0);
    if let Some(label) = timing_row_label(TimingSection::PlayFx, fx_type, param, i64::from(value)) {
        return label.into();
    }
    if param.ends_with("Hz") {
        format!("{value}Hz")
    } else if param.ends_with("Pct") {
        format!("{value}%")
    } else if param.ends_with("Ms") {
        format_ms(value)
    } else if param == "semitones" {
        format!("{value}st")
    } else if param == "cents" {
        format!("{value}c")
    } else {
        value.to_string()
    }
}

fn format_fx_param_display(key: &str, value: i32) -> String {
    if key.ends_with(".decay") {
        return format_reverb_decay_seconds(value as f64 / 1000.0);
    }
    if key.ends_with("rateHz") {
        return format_fixed_unit(value as f64 / 100.0, "Hz");
    }
    if key.ends_with("Hz") {
        return format_hz(value);
    }
    if key.ends_with("Db") || key.ends_with("GainDb") || key.ends_with("thresholdDb") {
        return format!("{:+.1}dB", value as f64 / 2.0);
    }
    if key.ends_with("clip") || key.ends_with("q") || key.ends_with("midQ") {
        return format_fixed(value as f64 / 100.0, 2);
    }
    if key.ends_with("depthMs") || key.ends_with("baseMs") {
        return format!("{}ms", format_fixed(value as f64 / 10.0, 1));
    }
    if key.ends_with("drive") {
        return format_fixed(value as f64 / 10.0, 1);
    }
    if key.ends_with("ratio") {
        return format!("{}:1", format_fixed(value as f64 / 2.0, 1));
    }
    if key.ends_with("Pct") {
        return format!("{value}%");
    }
    if key.ends_with("Semis") {
        return format!("{value:+}st");
    }
    if key.ends_with("Ms") {
        return format_ms(value);
    }
    value.to_string()
}

fn format_reverb_decay_seconds(value: f64) -> String {
    let feedback = value.clamp(0.0, 0.995);
    if feedback <= 0.0 {
        return "0.0s".into();
    }
    let comb_samples: usize = REVERB_COMB_LENGTHS.iter().sum();
    let average_delay_seconds = comb_samples as f64 / 4.0 / 44_100.0;
    let seconds = (-3.0 * average_delay_seconds) / feedback.log10();
    format!("{seconds:.1}s")
}
