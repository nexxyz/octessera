//! Every row group a Mode row switches: a fixed rate or time in Hz or ms, or a note value that
//! follows the tempo clock. A Mode row saves 0 for the fixed rows and 1 for the note rows; a note
//! row saves an index into `LFO_PERIOD_OPTIONS`, and the engine takes it as the clock pulses its
//! `pulses` key names. Only the rows the mode picks show and sound.

use crate::delay_timing::{pulses_hz, pulses_ms};
use crate::timing_units::{lfo_period_pulses, DEFAULT_NOTE_UNIT, LFO_PERIOD_OPTIONS};
use serde_json::Value;

/// Which menu a timing group's rows sit in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimingSection {
    PlayFx,
    Fx,
    Instrument,
}

/// One Mode row of the type `kind` and the rows it switches between.
pub(crate) struct TimingGroup {
    pub(crate) section: TimingSection,
    pub(crate) kind: &'static str,
    pub(crate) mode: &'static str,
    /// The unit the fixed rows are in, which the Mode row's 0 shows: `ms` or `Hz`.
    pub(crate) unit: &'static str,
    pub(crate) fixed: &'static [&'static str],
    pub(crate) note: &'static [&'static str],
    /// The audio key each note row's clock pulses go to, in `note` order.
    pub(crate) pulses: &'static [&'static str],
    /// The Phase Lock row, shown with the note rows.
    pub(crate) lock: Option<&'static str>,
    /// A bus LFO's Phase row, shown under Phase Lock while the lock is on; the instrument
    /// Vibrato's Phase also places each unlocked note, so it is no row of its timing group.
    pub(crate) phase: Option<&'static str>,
}

const fn group(
    section: TimingSection,
    kind: &'static str,
    mode: &'static str,
    unit: &'static str,
    fixed: &'static [&'static str],
    note: &'static [&'static str],
    pulses: &'static [&'static str],
) -> TimingGroup {
    TimingGroup {
        section,
        kind,
        mode,
        unit,
        fixed,
        note,
        pulses,
        lock: None,
        phase: None,
    }
}

/// An LFO's Rate Mode: Rate in Hz or a Rate Note, with Phase Lock in Note mode, and a bus LFO's
/// Phase with it.
const fn lfo_rate(section: TimingSection, kind: &'static str) -> TimingGroup {
    TimingGroup {
        lock: Some("phaseLock"),
        phase: match section {
            TimingSection::Fx => Some("phaseDeg"),
            _ => None,
        },
        ..group(
            section,
            kind,
            "rateMode",
            "Hz",
            &["rateHz"],
            &["rateNote"],
            &["ratePulses"],
        )
    }
}

/// The Release Mode of an FX that listens to a source: Release in ms or a Release Note.
const fn source_release(kind: &'static str) -> TimingGroup {
    group(
        TimingSection::Fx,
        kind,
        "releaseMode",
        "ms",
        &["releaseMs"],
        &["releaseNote"],
        &["releasePulses"],
    )
}

const TIMING_GROUPS: &[TimingGroup] = &[
    group(
        TimingSection::PlayFx,
        "stutter",
        "rateMode",
        "Hz",
        &["rateHz"],
        &["rateNote"],
        &["ratePulses"],
    ),
    group(
        TimingSection::PlayFx,
        "trance_gate",
        "rateMode",
        "Hz",
        &["rateHz"],
        &["rateNote"],
        &["ratePulses"],
    ),
    group(
        TimingSection::PlayFx,
        "dub_throw",
        "delayMode",
        "ms",
        &["delayMs"],
        &["delayNote"],
        &["timePulses"],
    ),
    group(
        TimingSection::Fx,
        "delay",
        "timeMode",
        "ms",
        &["timeMs"],
        &["timeNote"],
        &["timePulses"],
    ),
    lfo_rate(TimingSection::Fx, "tremolo"),
    lfo_rate(TimingSection::Fx, "vibrato"),
    lfo_rate(TimingSection::Fx, "chorus"),
    lfo_rate(TimingSection::Fx, "flanger"),
    lfo_rate(TimingSection::Fx, "filter_lfo"),
    lfo_rate(TimingSection::Fx, "wah"),
    lfo_rate(TimingSection::Fx, "auto_pan"),
    group(
        TimingSection::Fx,
        "glitch",
        "sliceMode",
        "ms",
        &["sliceMs"],
        &["sliceNote"],
        &["slicePulses"],
    ),
    source_release("duck"),
    source_release("gate"),
    source_release("filter_follow"),
    lfo_rate(TimingSection::Instrument, "vibrato"),
    group(
        TimingSection::PlayFx,
        "filter_sweep",
        "timeMode",
        "ms",
        &["sweepInMs", "sweepOutMs"],
        &["sweepInNote", "sweepOutNote"],
        &["sweepInPulses", "sweepOutPulses"],
    ),
    group(
        TimingSection::PlayFx,
        "hp_riser",
        "timeMode",
        "ms",
        &["sweepInMs", "sweepOutMs"],
        &["sweepInNote", "sweepOutNote"],
        &["sweepInPulses", "sweepOutPulses"],
    ),
    group(
        TimingSection::PlayFx,
        "tape_stop",
        "timeMode",
        "ms",
        &["stopMs", "startMs"],
        &["stopNote", "startNote"],
        &["stopPulses", "startPulses"],
    ),
    group(
        TimingSection::PlayFx,
        "reverse",
        "lengthMode",
        "ms",
        &["lengthMs"],
        &["lengthNote"],
        &["lengthPulses"],
    ),
];

impl TimingGroup {
    fn rows(&self) -> impl Iterator<Item = &'static str> {
        std::iter::once(self.mode)
            .chain(self.fixed.iter().copied())
            .chain(self.note.iter().copied())
            .chain(self.lock)
            .chain(self.phase)
    }

    /// Whether the mode `mode` hides `field`: the fixed rows in Note mode, the note rows, Phase
    /// Lock and Phase in fixed mode. `slot_hides` also hides Phase while Phase Lock is off.
    pub(crate) fn hides(&self, mode: i64, field: &str) -> bool {
        if self.fixed.contains(&field) {
            mode == 1
        } else if self.note.contains(&field)
            || self.lock == Some(field)
            || self.phase == Some(field)
        {
            mode != 1
        } else {
            false
        }
    }

    /// Whether a bus or master FX slot's `params` hide `field`: what its Mode hides, and Phase
    /// while Phase Lock is off.
    pub(crate) fn slot_hides(&self, params: &Value, field: &str) -> bool {
        let unlocked = || {
            self.lock
                .and_then(|lock| params.get(lock))
                .and_then(lock_value)
                == Some(false)
        };
        self.hides(self.mode_of(params), field) || (self.phase == Some(field) && unlocked())
    }

    /// Whether the Mode `mode` silences `field`: a fixed row in Note mode leaves a mapped or
    /// modulated value alone until the Mode goes back.
    pub(crate) fn silences(&self, field: &str, mode: Option<i64>) -> bool {
        self.fixed.contains(&field) && mode == Some(1)
    }

    /// The audio key the note row `field` sends its clock pulses as.
    pub(crate) fn pulses_key(&self, field: &str) -> Option<&'static str> {
        let index = self.note.iter().position(|note| *note == field)?;
        self.pulses.get(index).copied()
    }

    /// Each fixed row with the Hz or ms its note row plays at `bpm`, `note_index` giving that
    /// note row's saved index. A switch from Note back to the fixed unit writes these, rounded and
    /// clamped to each row, so what you hear stays where it is.
    pub(crate) fn fixed_from_notes<'a>(
        &'a self,
        note_index: impl Fn(&str) -> Option<i64> + 'a,
        bpm: f64,
    ) -> impl Iterator<Item = (&'static str, f64)> + 'a {
        self.fixed
            .iter()
            .zip(self.note)
            .filter_map(move |(fixed, note)| {
                let pulses = note_pulses(note_index(note)?);
                let played = if self.unit == "Hz" {
                    pulses_hz(pulses, bpm)
                } else {
                    pulses_ms(pulses, bpm) as f64
                };
                Some((*fixed, played))
            })
    }

    /// The Mode a slot's `params` play: 1 for the note rows, 0 for the fixed ones.
    pub(crate) fn mode_of(&self, params: &Value) -> i64 {
        params.get(self.mode).and_then(mode_value).unwrap_or(0)
    }
}

/// The timing groups of the type `kind` in `section`.
pub(crate) fn timing_groups(
    section: TimingSection,
    kind: &str,
) -> impl Iterator<Item = &'static TimingGroup> + '_ {
    TIMING_GROUPS
        .iter()
        .filter(move |group| group.section == section && group.kind == kind)
}

/// The timing group of the type `kind` in `section` that has the row `field`.
pub(crate) fn timing_group(
    section: TimingSection,
    kind: &str,
    field: &str,
) -> Option<&'static TimingGroup> {
    timing_groups(section, kind).find(|group| group.rows().any(|row| row == field))
}

/// Whether `field` is a Mode, note, Phase Lock or Phase row of any type's timing group in
/// `section`.
pub(crate) fn is_switch_row(section: TimingSection, field: &str) -> bool {
    TIMING_GROUPS.iter().any(|group| {
        group.section == section
            && (group.mode == field
                || group.note.contains(&field)
                || group.lock == Some(field)
                || group.phase == Some(field))
    })
}

/// What a timing row's saved `value` shows: the Mode row its unit or `note`, a note row its note
/// value; `None` for any other row.
pub(crate) fn timing_row_label(
    section: TimingSection,
    kind: &str,
    field: &str,
    value: i64,
) -> Option<&'static str> {
    let group = timing_group(section, kind, field)?;
    if group.mode == field {
        Some(if value == 1 { "note" } else { group.unit })
    } else if group.note.contains(&field) {
        Some(note_label(value))
    } else {
        None
    }
}

/// The note value a note row's index shows.
pub(crate) fn note_label(index: i64) -> &'static str {
    usize::try_from(index)
        .ok()
        .and_then(|index| LFO_PERIOD_OPTIONS.get(index))
        .copied()
        .unwrap_or(DEFAULT_NOTE_UNIT)
}

/// The clock pulses a note row's index plays.
pub(crate) fn note_pulses(index: i64) -> u32 {
    lfo_period_pulses(note_label(index))
}

/// A Mode row's saved value from a menu choice or a binding: `1` or `note` is the note value,
/// `0` or the fixed unit the fixed one.
pub(crate) fn mode_value(value: &Value) -> Option<i64> {
    match value {
        Value::String(mode) => Some(i64::from(mode == "note")),
        Value::Number(_) => value.as_f64().map(|mode| i64::from(mode >= 0.5)),
        _ => None,
    }
}

/// A Phase Lock row's saved on or off from its menu toggle or a binding: `true`, `"true"` or a
/// number from 0.5 up is on.
pub(crate) fn lock_value(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(lock) => Some(*lock),
        Value::String(lock) => Some(lock == "true"),
        Value::Number(_) => value.as_f64().map(|lock| lock >= 0.5),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_note_row_has_its_pulses_key_and_hides_with_its_fixed_row_flipped() {
        for group in TIMING_GROUPS {
            assert_eq!(group.note.len(), group.pulses.len(), "{}", group.kind);
            for (fixed, note) in group.fixed.iter().zip(group.note) {
                assert!(!group.hides(0, fixed) && group.hides(1, fixed));
                assert!(group.hides(0, note) && !group.hides(1, note));
            }
            assert!(!group.hides(0, group.mode) && !group.hides(1, group.mode));
            for shown_with_notes in group.lock.into_iter().chain(group.phase) {
                assert!(group.hides(0, shown_with_notes) && !group.hides(1, shown_with_notes));
            }
            if let Some(phase) = group.phase {
                let locked = serde_json::json!({ group.mode: 1 });
                let unlocked = serde_json::json!({ group.mode: 1, "phaseLock": false });
                assert!(!group.slot_hides(&locked, phase) && group.slot_hides(&unlocked, phase));
            }
            assert_eq!(
                group.phase.is_some(),
                group.lock.is_some() && group.section == TimingSection::Fx,
                "{}",
                group.kind
            );
        }
    }

    #[test]
    fn a_note_index_names_the_lfo_period_and_its_pulses() {
        assert_eq!(note_label(0), "1/32T");
        assert_eq!(note_label(5), "1/8");
        assert_eq!(note_pulses(7), 24);
        assert_eq!(note_pulses(17), 768);
        assert_eq!(note_label(-1), DEFAULT_NOTE_UNIT);
        assert_eq!(note_label(18), DEFAULT_NOTE_UNIT);
    }
}
