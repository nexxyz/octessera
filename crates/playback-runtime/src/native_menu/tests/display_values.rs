use crate::native_menu::format_values::format_display_value;

#[test]
fn every_fx_type_has_a_short_name_of_at_most_four_characters() {
    use crate::native_menu::format_values::fx_type_short_label;
    use crate::native_menu::options::{FX_BUS_SLOT_OPTIONS, GLOBAL_FX_SLOT_OPTIONS};
    for fx_type in FX_BUS_SLOT_OPTIONS.iter().chain(GLOBAL_FX_SLOT_OPTIONS) {
        let short = fx_type_short_label(fx_type);
        assert_eq!(short.is_empty(), *fx_type == "none", "{fx_type}");
        assert!(short.chars().count() <= 4, "{fx_type}: {short}");
    }
}

fn shown(key: &str, raw: &str) -> String {
    format_display_value(Some(key), raw)
}

#[test]
fn values_show_their_unit_without_a_space_and_off_where_zero_switches_off() {
    for (key, raw, expected) in [
        ("mixer.buses.0.slot1.delay.timeMode", "note", "Note"),
        ("mixer.buses.0.slot1.delay.timeNote", "5", "1/8"),
        ("mixer.buses.0.slot1.delay.timeNote", "11", "1/1"),
        ("mixer.buses.0.slot1.delay.feedback", "49", "49"),
        ("mixer.buses.0.slot1.filter_lfo.centerHz", "1600", "1.6kHz"),
        ("mixer.buses.0.slot1.tremolo.rateHz", "450", "4.5Hz"),
        ("mixer.buses.0.slot1.compressor.ratio", "8", "4:1"),
        ("mixer.buses.0.slot1.chorus.baseMs", "80", "8ms"),
        ("play.fx.stutter.rateHz", "8", "8Hz"),
        ("play.fx.freeze.releaseMs", "2500", "2.5s"),
        ("play.fx.freeze.mixPct", "60", "60%"),
        ("play.fx.target", "fx_bus_2", "B2"),
        ("instruments.0.pluck.bodyFrequencyHz", "500", "500Hz"),
        ("instruments.0.vibrato.rateMode", "Hz", "Hz"),
        ("instruments.0.vibrato.rateMode", "note", "Note"),
        ("instruments.0.vibrato.rateNote", "3", "1/16"),
        ("instruments.0.vibrato.rateNote", "11", "1/1"),
        ("dsp.busIdleThreshold", "-140", "-140dB"),
        ("dsp.busIdleThreshold", "exact", "Exact"),
        ("dsp.workerWarningThreshold", "85", "85%"),
        ("transport.bpm", "120", "120bpm"),
        ("recording.maxMinutes", "30", "30min"),
        ("screenSleepSeconds", "0", "Off"),
        ("screenSleepSeconds", "300", "5min"),
        ("dimTimerSeconds", "90", "1m30s"),
        ("layers.0.build.ant.autoSpawnInterval", "0", "Off"),
        ("layers.0.build.brain.randomSeedCells", "0", "Off"),
        ("layers.0.link.delayStamps.0.retriggerCount", "0", "Off"),
        ("layers.0.build.sequencer.advanceSteps", "0", "Off"),
        ("layers.0.build.sequencer.advanceSteps", "8", "8"),
        ("layers.0.build.dla.cellLife", "0", "Off"),
        ("layers.0.build.crystal_growth.cellLife", "0", "Off"),
        ("instruments.0.sample.slots.7.loopFadeMs", "0", "Off"),
        ("instruments.0.sample.slots.7.loopFadeMs", "10", "10ms"),
        ("play.xy.smoothingMs", "80", "80ms"),
        ("instruments.0.drum.voices.0.sweepSemis", "24", "24st"),
        ("instruments.0.drum.voices.0.tuneSemis", "-3", "-3st"),
        ("instruments.0.sample.tuneSemis", "12", "12st"),
        ("instruments.0.tile.tuneSemis", "0", "0st"),
        ("instruments.0.tile.tuneCents", "-25", "-25c"),
        ("instruments.0.synth.osc1.detuneCents", "7", "7c"),
        ("play.fx.pitch_shift.semitones", "-12", "-12st"),
        ("play.fx.pitch_shift.cents", "50", "50c"),
        ("instruments.2.vibrato.depthCents", "20", "20c"),
        ("instruments.2.vibrato.rateHz", "550", "5.5Hz"),
        ("instruments.2.vibrato.rateHz", "1200", "12Hz"),
        ("instruments.2.vibrato.delayMs", "500", "500ms"),
        ("instruments.2.vibrato.delayMs", "0", "0ms"),
        ("instruments.2.vibrato.phaseDeg", "90", "90deg"),
    ] {
        assert_eq!(shown(key, raw), expected, "{key} = {raw}");
    }
}

#[test]
fn stored_ids_show_their_display_labels() {
    for (key, raw, expected) in [
        (
            "layers.0.link.mapping.activate.action",
            "note_on",
            "Note On",
        ),
        ("layers.0.link.arp.mode", "outside_in", "Outside In"),
        ("layers.0.link.triggerProbabilityMode", "zero", "0%"),
        ("hdmi.mode", "live-grid", "Live Grid"),
        ("instruments.0.type", "synth", "Synth"),
        ("mixer.buses.0.slot1.type", "filter_lfo", "Filter LFO"),
        ("mixer.master.slots.0.type", "compressor", "Compressor"),
        ("play.fx.type", "filter_sweep", "Filter Sweep"),
        ("hdmi.mode", "terminal", "Terminal"),
        ("numericDisplayMode", "numbers", "Numbers"),
        ("homeVisual", "waterfall", "Waterfall"),
        ("midiSyncMode", "external", "External"),
        ("midi.sendInstruments", "all", "All"),
        ("sound.voiceStealingMode", "fixed32", "Max 32"),
        ("sound.voiceStealingMode", "auto-soft", "Weak"),
        ("sound.voiceStealingMode", "auto-balanced", "Medium"),
        ("sound.voiceStealingMode", "auto-hard", "Strong"),
        ("sound.voiceStealingMode", "none", "Off"),
        ("masterVolume", "80", "80%"),
    ] {
        assert_eq!(shown(key, raw), expected, "{key} = {raw}");
    }
}
