//! A target row's label as its toasts name it, with the part of its instrument or layer it sits
//! in where siblings share the row's name: `Amp Attack` and `Flt Attack`, `O2 Wave`, `V3 Decay`,
//! `X Bend From`, `Arp Mode`, `Arp Length`.

use crate::native_runner::ModulationAxis;

/// `label` with what tells it from its siblings, `label` itself for a row without such siblings.
pub(super) fn qualified_target_label(key: &str, label: &str) -> String {
    match target_qualifier(key, label) {
        Some(qualifier) if !label.is_empty() => format!("{qualifier} {label}"),
        _ => label.to_owned(),
    }
}

fn target_qualifier(key: &str, label: &str) -> Option<String> {
    let parts = key.split('.').collect::<Vec<_>>();
    if let Some(lane) = link_lane_qualifier(&parts, label) {
        return Some(lane);
    }
    if let Some(voice) = parts
        .windows(3)
        .find(|window| window[..2] == ["drum", "voices"])
        .and_then(|window| window[2].parse::<usize>().ok())
    {
        let voice = format!("V{}", voice + 1);
        return (!label.starts_with(&voice)).then_some(voice);
    }
    let part = |name: &str| parts.contains(&name);
    let qualifier = if part("ampEnv") {
        "Amp"
    } else if part("filterEnv") || key.ends_with(".filter.type") {
        "Flt"
    } else if part("indexEnv") {
        "Idx"
    } else if part("osc1") {
        "O1"
    } else if part("osc2") {
        "O2"
    } else if part("unison") {
        "Uni"
    } else if key.contains(".link.arp.") && !label.starts_with("Arp") {
        "Arp"
    } else if key.ends_with(".link.triggerProbabilityMode") {
        "Prob"
    } else {
        return None;
    };
    Some(qualifier.into())
}

/// A row of a Link lane source, such as X or Intensity, names its group, and its lane unless the label is the lane's own
/// name (the lane's switch): `X Bend`, `Y Vel From`, `Int Amount`.
fn link_lane_qualifier(parts: &[&str], label: &str) -> Option<String> {
    let at = parts.iter().position(|part| *part == "link")?;
    let axis = ModulationAxis::from_wire_name(parts.get(at + 1)?)?.short_label();
    let (lane, lane_label) = match *parts.get(at + 2)? {
        "bend" => ("Bend", "Bend"),
        "velocity" => ("Vel", "Velocity"),
        "filterCutoff" => ("Cutoff", "Filter Cutoff"),
        "filterResonance" => ("Res", "Filter Res"),
        _ => return Some(axis.into()),
    };
    Some(if label == lane_label {
        axis.into()
    } else {
        format!("{axis} {lane}")
    })
}

#[cfg(test)]
#[test]
fn sibling_rows_name_the_part_they_sit_in() {
    for (key, label, qualified) in [
        (
            "instruments.0.synth.ampEnv.attackMs",
            "Attack",
            "Amp Attack",
        ),
        ("instruments.0.fm.indexEnv.decayMs", "Decay", "Idx Decay"),
        ("instruments.0.synth.filter.type", "Type", "Flt Type"),
        ("instruments.0.type", "Type", "Type"),
        ("instruments.0.synth.osc2.waveform", "Wave", "O2 Wave"),
        ("instruments.0.drum.voices.2.decayMs", "Decay", "V3 Decay"),
        (
            "instruments.0.drum.voices.2.decayMs",
            "V3 Decay",
            "V3 Decay",
        ),
        ("layers.0.link.y.velocity.from", "From", "Y Vel From"),
        ("layers.0.link.x.bend.enabled", "Bend", "X Bend"),
        (
            "layers.0.link.intensity.filterCutoff.to",
            "To",
            "Int Cutoff To",
        ),
        ("layers.0.link.intensity.amountPct", "Amount", "Int Amount"),
        ("layers.0.link.modWheel.bend.to", "To", "Mod Bend To"),
        (
            "layers.0.link.pressure.velocity.enabled",
            "Velocity",
            "Press Velocity",
        ),
        ("layers.0.link.arp.mode", "Mode", "Arp Mode"),
        ("layers.0.link.arp.length", "Length", "Arp Length"),
        ("instruments.0.synth.filter.cutoffHz", "Cutoff", "Cutoff"),
    ] {
        assert_eq!(qualified_target_label(key, label), qualified, "{key}");
    }
}
