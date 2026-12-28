use crate::native_runner::play_pages::PlayMode;
use crate::native_runner::state_link::LaneCurve;
use crate::native_runner::trigger_probability::TileProbability;
use crate::native_runner::{
    ArpDegrees, ArpDirection, ArpMode, ArpTiming, AuxPriority, InstrumentType, LaunchAt,
    MidiSendInstruments, NativeHdmiMode, ScanAxis, ScanDirection, ScanLanes, ScanMapping, ScanMode,
    StepVariant, TriggerProbabilityMode,
};
use platform_core::{KeysQuantize, RangeMode, TriggerAction};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::json;
use std::fmt::Debug;

fn assert_wire_names<T: Copy + Debug + PartialEq + Serialize>(
    all: &[T],
    expected: &[(T, &str)],
    wire_name: fn(T) -> &'static str,
    from_wire_name: fn(&str) -> Option<T>,
) {
    assert_eq!(all, variants(expected).as_slice());
    for &(variant, wire) in expected {
        assert_eq!(wire_name(variant), wire, "{variant:?}");
        assert_eq!(from_wire_name(wire), Some(variant), "{wire}");
        assert_eq!(json!(variant), json!(wire), "{variant:?}");
        assert_eq!(from_wire_name(&wire.to_uppercase()), None, "{wire}");
        assert_eq!(from_wire_name(&format!(" {wire}")), None, "{wire}");
    }
    assert_eq!(from_wire_name(""), None);
    assert_eq!(from_wire_name("unknown"), None);
}

fn assert_deserializes<T: Copy + Debug + PartialEq + DeserializeOwned>(
    expected: &[(T, &str)],
    unknown_error: &str,
) {
    for &(variant, wire) in expected {
        assert_eq!(serde_json::from_value::<T>(json!(wire)).ok(), Some(variant));
    }
    let error = serde_json::from_value::<T>(json!("bogus")).unwrap_err();
    assert_eq!(error.to_string(), unknown_error);
}

fn variants<T: Copy>(expected: &[(T, &str)]) -> Vec<T> {
    expected.iter().map(|&(variant, _)| variant).collect()
}

#[test]
fn link_scan_enums_keep_their_wire_names() {
    use ScanAxis::*;
    use ScanDirection::*;
    use ScanLanes::*;
    let modes = [(ScanMode::None, "none"), (ScanMode::Scanning, "scanning")];
    assert_wire_names(
        &ScanMode::ALL,
        &modes,
        ScanMode::wire_name,
        ScanMode::from_wire_name,
    );
    let axes = [(Rows, "rows"), (Columns, "columns")];
    assert_wire_names(
        &ScanAxis::ALL,
        &axes,
        ScanAxis::wire_name,
        ScanAxis::from_wire_name,
    );
    let lanes = [(Poly, "poly"), (Mono, "mono")];
    assert_wire_names(
        &ScanLanes::ALL,
        &lanes,
        ScanLanes::wire_name,
        ScanLanes::from_wire_name,
    );
    let mappings = [
        (ScanMapping::Continue, "continue"),
        (ScanMapping::Repeat, "repeat"),
    ];
    assert_wire_names(
        &ScanMapping::ALL,
        &mappings,
        ScanMapping::wire_name,
        ScanMapping::from_wire_name,
    );
    let moments = [
        (LaunchAt::Step, "step"),
        (LaunchAt::Beat, "beat"),
        (LaunchAt::Bar, "bar"),
    ];
    assert_wire_names(
        &LaunchAt::ALL,
        &moments,
        LaunchAt::wire_name,
        LaunchAt::from_wire_name,
    );
    let directions = [
        (Forward, "forward"),
        (Reverse, "reverse"),
        (PingPong, "ping_pong"),
    ];
    assert_wire_names(
        &ScanDirection::ALL,
        &directions,
        ScanDirection::wire_name,
        ScanDirection::from_wire_name,
    );
}

#[test]
fn link_arp_enums_keep_their_wire_names() {
    use ArpMode::*;
    let modes = [
        (None, "none"),
        (Direct, "direct"),
        (Up, "up"),
        (Down, "down"),
        (Bounce, "bounce"),
        (OutsideIn, "outside_in"),
        (Rotating, "rotating"),
        (Random, "random"),
        (OctaveSpread, "octave_spread"),
        (ChordStrike, "chord_strike"),
        (Strum, "strum"),
        (Custom, "custom"),
    ];
    assert_wire_names(
        &ArpMode::ALL,
        &modes,
        ArpMode::wire_name,
        ArpMode::from_wire_name,
    );
    let timings = [(ArpTiming::Synced, "synced"), (ArpTiming::Free, "free")];
    assert_wire_names(
        &ArpTiming::ALL,
        &timings,
        ArpTiming::wire_name,
        ArpTiming::from_wire_name,
    );
    assert_eq!(ArpTiming::default(), ArpTiming::Synced);
    let directions = [
        (ArpDirection::Forward, "forward"),
        (ArpDirection::Backward, "backward"),
        (ArpDirection::PingPong, "ping_pong"),
    ];
    assert_wire_names(
        &ArpDirection::ALL,
        &directions,
        ArpDirection::wire_name,
        ArpDirection::from_wire_name,
    );
    assert_eq!(ArpDirection::default(), ArpDirection::Forward);
    let degrees = [
        (ArpDegrees::Chromatic, "chromatic"),
        (ArpDegrees::LayerKey, "layer_key"),
        (ArpDegrees::NoteKey, "note_key"),
    ];
    assert_wire_names(
        &ArpDegrees::ALL,
        &degrees,
        ArpDegrees::wire_name,
        ArpDegrees::from_wire_name,
    );
    assert_eq!(ArpDegrees::default(), ArpDegrees::LayerKey);
    let variants = [
        (StepVariant::Note, "note"),
        (StepVariant::Octave, "octave"),
        (StepVariant::Flat, "flat"),
        (StepVariant::FlatOctave, "flat_octave"),
    ];
    assert_wire_names(
        &StepVariant::ALL,
        &variants,
        StepVariant::wire_name,
        StepVariant::from_wire_name,
    );
}

#[test]
fn runner_setting_enums_keep_their_wire_names() {
    let priorities = [(AuxPriority::Manual, "manual"), (AuxPriority::Auto, "auto")];
    assert_wire_names(
        &AuxPriority::ALL,
        &priorities,
        AuxPriority::wire_name,
        AuxPriority::from_wire_name,
    );
    assert_eq!(AuxPriority::default(), AuxPriority::Manual);
    let sends = [
        (MidiSendInstruments::Midi, "midi"),
        (MidiSendInstruments::All, "all"),
    ];
    assert_wire_names(
        &MidiSendInstruments::ALL,
        &sends,
        MidiSendInstruments::wire_name,
        MidiSendInstruments::from_wire_name,
    );
    let curves = [(LaneCurve::Linear, "linear"), (LaneCurve::Curve, "curve")];
    assert_wire_names(
        &LaneCurve::ALL,
        &curves,
        LaneCurve::wire_name,
        LaneCurve::from_wire_name,
    );
    use NativeHdmiMode::*;
    let hdmi = [
        (Terminal, "terminal"),
        (LiveGrid, "live-grid"),
        (PlainGrid, "plain-grid"),
        (ActiveBehavior, "active-behavior"),
        (CycleBehaviors, "cycle-behaviors"),
    ];
    assert_wire_names(
        &NativeHdmiMode::ALL,
        &hdmi,
        NativeHdmiMode::wire_name,
        NativeHdmiMode::from_wire_name,
    );
}

#[test]
fn instrument_type_keeps_its_wire_names() {
    use InstrumentType::*;
    let types = [
        (None, "none"),
        (Synth, "synth"),
        (Fm, "fm"),
        (Pluck, "pluck"),
        (Drum, "drum"),
        (Sampler, "sampler"),
        (Midi, "midi"),
        (MidiDrum, "midi_drum"),
    ];
    assert_wire_names(
        &InstrumentType::ALL,
        &types,
        InstrumentType::wire_name,
        InstrumentType::from_wire_name,
    );
}

#[test]
fn trigger_probability_enums_keep_their_wire_names() {
    use TriggerProbabilityMode::*;
    let modes = [(Zero, "zero"), (Custom, "custom"), (Full, "full")];
    assert_wire_names(
        &TriggerProbabilityMode::ALL,
        &modes,
        TriggerProbabilityMode::wire_name,
        TriggerProbabilityMode::from_wire_name,
    );
    let tiles = [
        (TileProbability::Zero, "zero"),
        (TileProbability::Low, "low"),
        (TileProbability::High, "high"),
        (TileProbability::Full, "full"),
    ];
    assert_wire_names(
        &TileProbability::ALL,
        &tiles,
        TileProbability::wire_name,
        TileProbability::from_wire_name,
    );
}

#[test]
fn play_mode_keeps_its_wire_names() {
    use PlayMode::*;
    let modes = [
        (Mix, "mix"),
        (Pan, "pan"),
        (Route, "route"),
        (Tempo, "tempo"),
        (Lfo, "lfo"),
        (Faders, "faders"),
        (Fx, "fx"),
        (Xy, "xy"),
        (Transpose, "transpose"),
        (Rate, "rate"),
        (TriggerGate, "trigger-gate"),
        (Launch, "launch"),
    ];
    assert_wire_names(
        &PlayMode::ALL,
        &modes,
        PlayMode::wire_name,
        PlayMode::from_wire_name,
    );
}

#[test]
fn core_enums_keep_their_wire_names_and_serde_errors() {
    use TriggerAction::*;
    let actions = [(None, "none"), (NoteOn, "note_on"), (NoteOff, "note_off")];
    assert_wire_names(
        &TriggerAction::ALL,
        &actions,
        TriggerAction::wire_name,
        TriggerAction::from_wire_name,
    );
    assert_deserializes(
        &actions,
        "unknown variant `bogus`, expected one of `none`, `note_on`, `note_off`",
    );
    let ranges = [(RangeMode::Clamp, "clamp"), (RangeMode::Wrap, "wrap")];
    assert_wire_names(
        &RangeMode::ALL,
        &ranges,
        RangeMode::wire_name,
        RangeMode::from_wire_name,
    );
    assert_deserializes(
        &ranges,
        "unknown variant `bogus`, expected `clamp` or `wrap`",
    );
    let quantize = [
        (KeysQuantize::Immediate, "immediate"),
        (KeysQuantize::Step, "step"),
    ];
    assert_wire_names(
        &KeysQuantize::ALL,
        &quantize,
        KeysQuantize::wire_name,
        KeysQuantize::from_wire_name,
    );
    assert_deserializes(
        &quantize,
        "unknown variant `bogus`, expected `immediate` or `step`",
    );
}
