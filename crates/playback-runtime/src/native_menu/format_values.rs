use crate::native_runner::timing_rows::{timing_row_label, TimingSection};
use fx_values::{format_fx_slot_param, format_play_fx_param};
use realtime_engine::synth::VoiceStealingMode;

mod fx_values;

/// A row value as the menu shows it: units and display labels for stored ids, every word in
/// Title Case.
pub(crate) fn format_display_value(key: Option<&str>, value: impl ToString) -> String {
    let raw = value.to_string();
    let Some(key) = key else {
        return raw;
    };
    if super::format::is_link_instrument_key(key) {
        return if raw == "none" { "None".into() } else { raw };
    }
    title_case(&display_value_text(key, raw))
}

/// Capitalizes the first letter of each word (split at spaces and hyphens); `ms` is a unit.
pub(crate) fn title_case(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut word_start = true;
    for ch in text.chars() {
        shown.push(if word_start {
            ch.to_ascii_uppercase()
        } else {
            ch
        });
        word_start = matches!(ch, ' ' | '-');
    }
    if shown == "Ms" {
        shown.make_ascii_lowercase();
    }
    shown
}

fn phase_degrees_text(raw: String) -> String {
    match raw.parse::<f64>() {
        Ok(degrees) if degrees.is_finite() => format!("{}deg", degrees.round() as i64),
        _ => raw,
    }
}

fn display_value_text(key: &str, raw: String) -> String {
    if key.starts_with("instruments.") && key.ends_with(".fm.ratio") {
        return match raw.as_str() {
            "0.5" => "1:2".into(),
            "1" => "1:1".into(),
            "2" => "2:1".into(),
            "3" => "3:1".into(),
            "4" => "4:1".into(),
            "5" => "5:1".into(),
            "6" => "6:1".into(),
            "8" => "8:1".into(),
            _ => raw,
        };
    }
    if key.starts_with("instruments.") && key.ends_with(".fm.ratioFineCents") {
        return format!("{:+}c", raw.parse::<i32>().unwrap_or(0));
    }
    if key.ends_with(".phaseDeg") {
        return phase_degrees_text(raw);
    }
    if let Some(text) = format_vibrato_value(key, &raw) {
        return text;
    }
    if key.starts_with("midiCc.") && key.ends_with(".cc") {
        match raw.as_str() {
            "128" => return "PB".into(),
            "129" => return "AT".into(),
            _ => {}
        }
    }
    if let Some(label) = enum_display_label(key, &raw) {
        return label.into();
    }
    if key.starts_with("instruments.") && key.ends_with(".midiDrum.tileNote") {
        let note = raw.parse::<i32>().unwrap_or(0).clamp(0, 127);
        let shown = format!("{note} {}", note_name(note));
        return match super::voice::gm_percussion_name(note) {
            Some(name) => format!("{shown} {name}"),
            None => shown,
        };
    }
    if key.starts_with("instruments.") && key.contains(".drum.voices.") && key.ends_with(".sound") {
        return match raw.as_str() {
            "kick" => "Kick".into(),
            "snare" => "Snare".into(),
            "closed_hat" => "Closed Hat".into(),
            "open_hat" => "Open Hat".into(),
            "low_tom" => "Low Tom".into(),
            "high_tom" => "High Tom".into(),
            "clap" => "Clap".into(),
            "rim" => "Rim".into(),
            _ => raw,
        };
    }
    if let Some((fx_type, param)) = crate::native_runner::play_fx::config::play_fx_param_key(key) {
        return format_play_fx_param(fx_type, param, &raw);
    }
    if key == "play.fx.target" {
        if let Some(slot) = raw.strip_prefix("instrument_") {
            return format!("I{slot}");
        }
        return compact_route_value(&raw);
    }
    if key == "play.xy.release" {
        return match raw.as_str() {
            "sample-hold" => "hold".into(),
            "reset-center" => "center".into(),
            _ => raw,
        };
    }
    if key.contains(".sample.slots.") && key.ends_with(".loop") && raw == "pingpong" {
        return "ping-pong".into();
    }
    if key == "midi.sendInstruments" {
        return match raw.as_str() {
            "midi" => "MIDI".into(),
            "all" => "All".into(),
            _ => raw,
        };
    }
    if key == "sound.optimizeFor" {
        return match raw.as_str() {
            "latency" => "Lat".into(),
            "capacity" => "Cap".into(),
            _ => raw,
        };
    }
    if key == "sound.voiceStealingMode" {
        return VoiceStealingMode::from_wire_name(&raw)
            .map_or(raw, |mode| cpu_guard_label(mode).into());
    }
    if raw == "0" && zero_means_off(key) {
        return "Off".into();
    }
    if let Some(text) = format_system_value(key, &raw) {
        return text;
    }
    if is_pan_key(key) {
        return format_pan_position(raw.parse::<i32>().unwrap_or(16));
    }
    if key.ends_with("mixer.route") {
        return compact_route_value(&raw);
    }
    if key.ends_with("pitch.lowestNote")
        || key.ends_with("pitch.highestNote")
        || key.ends_with("pitch.startingNote")
        || key.ends_with("pitch.tile.note")
    {
        return format_note_with_midi(raw.parse::<i32>().unwrap_or(60));
    }
    if key.ends_with("pitch.scale") {
        return platform_core::note_set_by_id(&raw)
            .map(|note_set| note_set.compact_label.to_string())
            .unwrap_or(raw);
    }
    if let Some((fx_type, field)) = crate::native_runner::fx_param_specs::fx_slot_param_key(key) {
        return format_fx_slot_param(key, fx_type, field, raw);
    }
    if key.ends_with("Pct") || key.ends_with("Percent") {
        return format!("{}%", raw.parse::<i32>().unwrap_or(0));
    }
    if key.ends_with("Ms") {
        return format_ms(raw.parse::<i32>().unwrap_or(0));
    }
    if key.ends_with("Hz") && !key.ends_with("cutoffHz") {
        return format_hz(raw.parse().unwrap_or(0));
    }
    if key.ends_with("Semis") {
        return format!("{}st", raw.parse::<i32>().unwrap_or(0));
    }
    if key.ends_with("Cents") {
        return format!("{}c", raw.parse::<i32>().unwrap_or(0));
    }
    raw
}

fn format_vibrato_value(key: &str, raw: &str) -> Option<String> {
    if !key.starts_with("instruments.") {
        return None;
    }
    let field = key.rsplit_once(".vibrato.")?.1;
    if let Some(label) = raw
        .parse::<i64>()
        .ok()
        .and_then(|value| timing_row_label(TimingSection::Instrument, "vibrato", field, value))
    {
        return Some(label.into());
    }
    if key.ends_with(".vibrato.rateHz") {
        let value = raw.parse::<i32>().unwrap_or(0);
        Some(format_fixed_unit(f64::from(value) / 100.0, "Hz"))
    } else {
        None
    }
}

/// Rows whose 0 switches their job off: auto-spawn intervals and counts, retriggers, timers,
/// Pitch Steps, the instrument and MIDI Drum Gates, Glide Time, Loop Fade, page turns
/// and lifespans.
fn zero_means_off(key: &str) -> bool {
    key.ends_with("Interval")
        || key.ends_with("randomCellsPerTick")
        || key.ends_with("randomSeedCells")
        || key.ends_with(".retriggerCount")
        || key.ends_with(".pitch.xSteps")
        || key.ends_with(".pitch.ySteps")
        || key.ends_with(".gateMs")
        || key.ends_with(".glide.timeMs")
        || key.ends_with(".loopFadeMs")
        || key.ends_with(".advanceSteps")
        || key.ends_with(".cellLife")
        || matches!(
            key,
            "play.xy.smoothingMs"
                | "play.transpose.bendGlideMs"
                | "screenSleepSeconds"
                | "dimTimerSeconds"
        )
}

fn format_system_value(key: &str, raw: &str) -> Option<String> {
    let text = match key {
        "screenSleepSeconds" | "dimTimerSeconds" => format_seconds(raw.parse().unwrap_or(0)),
        "recording.maxMinutes" => format!("{raw}min"),
        "transport.bpm" => format!("{raw}bpm"),
        "dsp.busIdleThreshold" if raw != "exact" => format!("{raw}dB"),
        "dsp.workerWarningThreshold" | "buttonBrightness" | "gridBrightness" | "masterVolume" => {
            format!("{raw}%")
        }
        _ => return None,
    };
    Some(text)
}

fn format_seconds(seconds: i32) -> String {
    match (seconds / 60, seconds % 60) {
        (0, seconds) => format!("{seconds}s"),
        (minutes, 0) => format!("{minutes}min"),
        (minutes, seconds) => format!("{minutes}m{seconds}s"),
    }
}

pub(super) fn format_hz(hz: i32) -> String {
    if hz >= 1000 {
        format!("{}kHz", format_fixed(f64::from(hz) / 1000.0, 1))
    } else {
        format!("{hz}Hz")
    }
}

pub(super) fn format_ms(ms: i32) -> String {
    if ms.abs() >= 1000 && ms % 100 != 0 {
        let centis = (ms.abs() + 5) / 10;
        let sign = if ms < 0 { "-" } else { "" };
        format!("{sign}{}.{:02}s", centis / 100, centis % 100)
    } else if ms.abs() >= 1000 {
        format!("{:.1}s", f64::from(ms) / 1000.0)
    } else {
        format!("{ms}ms")
    }
}

/// The display label of a stored enum id; the saved value stays the id.
fn enum_display_label(key: &str, raw: &str) -> Option<&'static str> {
    if key.starts_with("instruments.") && key.ends_with(".type") && !key.contains(".filter.") {
        return Some(instrument_kind_label(raw));
    }
    if key.starts_with("mixer.") && key.ends_with(".type") {
        return Some(fx_type_label(raw)).filter(|label| !label.is_empty());
    }
    let label = match (key, raw) {
        ("play.fx.type", "filter_sweep") => "filter sweep",
        ("play.fx.type", "pitch_shift") => "pitch",
        ("play.fx.type", "tape_stop") => "tape stop",
        ("play.fx.type", "trance_gate") => "gate",
        ("play.fx.type", "dub_throw") => "dub",
        ("play.fx.type", "hp_riser") => "HP riser",
        (_, "instruments") if key.ends_with(".build.listenTo") => "insts",
        ("hdmi.mode", "terminal") => "Terminal",
        ("hdmi.mode", "live-grid") => "Live Grid",
        ("hdmi.mode", "plain-grid") => "Plain Grid",
        ("hdmi.mode", "active-behavior") => "Behavior",
        ("hdmi.mode", "cycle-behaviors") => "Cycle",
        (_, "note_on") if key.contains(".link.mapping.") => "note on",
        (_, "note_off") if key.contains(".link.mapping.") => "note off",
        (_, "zero") if key.ends_with(".triggerProbabilityMode") => "0%",
        (_, "full") if key.ends_with(".triggerProbabilityMode") => "100%",
        (_, "outside_in") if key.ends_with(".arp.mode") => "outside in",
        (_, "octave_spread") if key.ends_with(".arp.mode") => "octave spread",
        (_, "chord_strike") if key.ends_with(".arp.mode") => "chord strike",
        (_, "ping_pong") if key.ends_with(".arp.direction") || key.ends_with(".scanDirection") => {
            "ping-pong"
        }
        (_, "layer_key") if key.ends_with(".arp.degrees") => "layer key",
        (_, "note_key") if key.ends_with(".arp.degrees") => "note key",
        (_, "on_off") if key.ends_with(".levelMode") => "on/off",
        (_, "low_med_high") if key.ends_with(".levelMode") => "low/med/high",
        (_, "scale") if key.ends_with(".pitch.mode") => "Scale",
        (_, "stamp") if key.ends_with(".pitch.mode") => "Stamp",
        _ => return None,
    };
    Some(label)
}

/// What the CPU Guard row shows for `mode`.
fn cpu_guard_label(mode: VoiceStealingMode) -> &'static str {
    match mode {
        VoiceStealingMode::Fixed32 => "Max 32",
        VoiceStealingMode::Fixed64 => "Max 64",
        VoiceStealingMode::AutoSoft => "Weak",
        VoiceStealingMode::AutoBalanced => "Medium",
        VoiceStealingMode::AutoHard => "Strong",
        VoiceStealingMode::None => "Off",
    }
}

/// An instrument type's display name, also its auto label.
pub(crate) fn instrument_kind_label(kind: &str) -> &'static str {
    match kind {
        "synth" => "Synth",
        "fm" => "FM",
        "pluck" => "Plucked",
        "drum" => "Drum",
        "sampler" => "Sampler",
        "midi" => "MIDI Inst.",
        "midi_drum" => "MIDI Drum",
        _ => "None",
    }
}

/// An FX type's display name: slot rows, the Type value and auto bus labels.
pub(crate) fn fx_type_label(slot_type: &str) -> &'static str {
    match slot_type {
        "none" => "None",
        "delay" => "Delay",
        "duck" => "Duck",
        "gate" => "Gate",
        "filter_follow" => "Filter Follow",
        "vocoder" => "Vocoder",
        "reverb" => "Reverb",
        "tremolo" => "Tremolo",
        "saturator" => "Saturator",
        "distortion" => "Distortion",
        "bitcrusher" => "Bitcrusher",
        "vibrato" => "Vibrato",
        "chorus" => "Chorus",
        "flanger" => "Flanger",
        "filter_lfo" => "Filter LFO",
        "wah" => "Wah",
        "auto_pan" => "Auto Pan",
        "glitch" => "Glitch",
        "compressor" => "Compressor",
        "eq" => "EQ",
        "vinyl" => "Vinyl",
        _ => "",
    }
}

/// An FX type's short name for an Aux target's label, so it fits the toast: `B1 Rvb Mix`.
pub(crate) fn fx_type_short_label(slot_type: &str) -> &'static str {
    match slot_type {
        "delay" => "Dly",
        "duck" => "Duck",
        "gate" => "Gate",
        "filter_follow" => "FFol",
        "vocoder" => "Voc",
        "reverb" => "Rvb",
        "tremolo" => "Trem",
        "saturator" => "Sat",
        "distortion" => "Dist",
        "bitcrusher" => "Crsh",
        "vibrato" => "Vib",
        "chorus" => "Cho",
        "flanger" => "Flg",
        "filter_lfo" => "FLFO",
        "wah" => "Wah",
        "auto_pan" => "APan",
        "glitch" => "Glch",
        "compressor" => "Cmp",
        "eq" => "EQ",
        "vinyl" => "Vnl",
        _ => "",
    }
}

pub(super) fn compact_route_value(value: &str) -> String {
    value
        .strip_prefix("fx_bus_")
        .map(|suffix| format!("B{suffix}"))
        .unwrap_or_else(|| value.into())
}

pub(super) fn format_fixed_unit(value: f64, unit: &str) -> String {
    format!("{}{unit}", format_fixed(value, 2))
}

pub(super) fn format_fixed(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub(crate) fn format_note_with_midi(note: i32) -> String {
    let note = note.clamp(0, 127);
    format!("{} ({note})", note_name(note))
}

/// Sharp note name with middle C as C4, so MIDI 0 is C-1: `C4`, `F#2`.
fn note_name(note: i32) -> String {
    let name = platform_core::NOTE_SET_ROOTS[(note % 12) as usize];
    let octave = note / 12 - 1;
    format!("{name}{octave}")
}

/// An instrument's or a bus's Pan row, `instruments.N.mixer.pan` or `mixer.buses.N.pan`.
pub(crate) fn is_pan_key(key: &str) -> bool {
    let mut steps = key.split('.');
    matches!(
        [
            steps.next(),
            steps.next(),
            steps.next(),
            steps.next(),
            steps.next()
        ],
        [
            Some("instruments"),
            Some(_),
            Some("mixer"),
            Some("pan"),
            None
        ] | [Some("mixer"), Some("buses"), Some(_), Some("pan"), None]
    )
}

fn format_pan_position(value: i32) -> String {
    let pos = value.clamp(0, 32);
    let distance = pos - 16;
    if distance == 0 {
        "C".into()
    } else if distance < 0 {
        format!("L{}", distance.abs())
    } else {
        format!("R{distance}")
    }
}
