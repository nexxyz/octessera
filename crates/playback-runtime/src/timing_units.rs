/// Transport pulses (MIDI clock, 24 PPQN) in a quarter-note beat and in a 4/4 bar.
pub(crate) const BEAT_PULSES: u64 = 24;
pub(crate) const BAR_PULSES: u64 = 4 * BEAT_PULSES;

pub(crate) const NOTE_UNIT_OPTIONS: &[&str] = &[
    "1/32T", "1/32", "1/16T", "1/16", "1/8T", "1/8", "1/4T", "1/4", "1/2T", "1/2", "1/1T", "1/1",
];

/// LFO periods add multi-bar cycles to the note units.
pub(crate) const LFO_PERIOD_OPTIONS: &[&str] = &[
    "1/32T", "1/32", "1/16T", "1/16", "1/8T", "1/8", "1/4T", "1/4", "1/2T", "1/2", "1/1T", "1/1",
    "2/1T", "2/1", "4/1T", "4/1", "8/1T", "8/1",
];

pub(crate) const DEFAULT_NOTE_UNIT: &str = "1/8";
pub(crate) const DEFAULT_NOTE_UNIT_PULSES: u32 = 12;

pub(crate) fn note_unit_selection_index(unit: &str) -> usize {
    NOTE_UNIT_OPTIONS
        .iter()
        .position(|option| *option == unit)
        .or_else(|| {
            NOTE_UNIT_OPTIONS
                .iter()
                .position(|option| *option == DEFAULT_NOTE_UNIT)
        })
        .expect("default note unit must be present in NOTE_UNIT_OPTIONS")
}

pub(crate) fn note_unit_to_pulses(unit: &str) -> u32 {
    note_unit_to_pulses_option(unit).unwrap_or(DEFAULT_NOTE_UNIT_PULSES)
}

pub(crate) fn note_unit_to_pulses_option(unit: &str) -> Option<u32> {
    match unit {
        "1/32T" => Some(2),
        "1/32" => Some(3),
        "1/16T" => Some(4),
        "1/16" => Some(6),
        "1/8T" => Some(8),
        "1/8" => Some(DEFAULT_NOTE_UNIT_PULSES),
        "1/4T" => Some(16),
        "1/4" => Some(24),
        "1/2T" => Some(32),
        "1/2" => Some(48),
        "1/1T" => Some(64),
        "1/1" => Some(96),
        _ => None,
    }
}

pub(crate) fn lfo_period_pulses(period: &str) -> u32 {
    match period {
        "2/1T" => 128,
        "2/1" => 192,
        "4/1T" => 256,
        "4/1" => 384,
        "8/1T" => 512,
        "8/1" => 768,
        _ => note_unit_to_pulses(period),
    }
}

pub(crate) fn note_unit_from_pulses(pulses: u32) -> &'static str {
    match pulses {
        2 => "1/32T",
        3 => "1/32",
        4 => "1/16T",
        6 => "1/16",
        8 => "1/8T",
        DEFAULT_NOTE_UNIT_PULSES => DEFAULT_NOTE_UNIT,
        16 => "1/4T",
        24 => "1/4",
        32 => "1/2T",
        48 => "1/2",
        64 => "1/1T",
        96 => "1/1",
        _ => DEFAULT_NOTE_UNIT,
    }
}

/// A Link event's Delay: a fraction of its layer's step, counted in 24ths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LinkDelay(u8);

impl LinkDelay {
    pub(crate) const ALL: [Self; 12] = [
        Self(0),
        Self(3),
        Self(4),
        Self(6),
        Self(8),
        Self(9),
        Self(12),
        Self(15),
        Self(16),
        Self(18),
        Self(20),
        Self(21),
    ];

    pub(crate) const fn wire_name(self) -> &'static str {
        match self.0 {
            3 => "1/8",
            4 => "1/6",
            6 => "1/4",
            8 => "1/3",
            9 => "3/8",
            12 => "1/2",
            15 => "5/8",
            16 => "2/3",
            18 => "3/4",
            20 => "5/6",
            21 => "7/8",
            _ => "0",
        }
    }

    pub(crate) fn from_wire_name(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|delay| delay.wire_name() == value)
    }

    pub(crate) const fn twenty_fourths(self) -> u64 {
        self.0 as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_link_delay_is_its_named_fraction_of_a_step() {
        for delay in LinkDelay::ALL {
            let (numerator, denominator) = delay.wire_name().split_once('/').unwrap_or(("0", "1"));
            let (numerator, denominator): (u64, u64) =
                (numerator.parse().unwrap(), denominator.parse().unwrap());
            assert_eq!(delay.twenty_fourths() * denominator, numerator * 24);
            assert_eq!(LinkDelay::from_wire_name(delay.wire_name()), Some(delay));
        }
    }

    #[test]
    fn note_unit_options_are_in_fast_to_slow_order_and_convert_to_24_ppqn() {
        assert_eq!(
            NOTE_UNIT_OPTIONS,
            [
                "1/32T", "1/32", "1/16T", "1/16", "1/8T", "1/8", "1/4T", "1/4", "1/2T", "1/2",
                "1/1T", "1/1"
            ]
        );
        assert_eq!(note_unit_to_pulses("1/32T"), 2);
        assert_eq!(note_unit_to_pulses("1/32"), 3);
        assert_eq!(note_unit_to_pulses("1/16T"), 4);
        assert_eq!(note_unit_to_pulses("1/8T"), 8);
        assert_eq!(note_unit_to_pulses("1/1T"), 64);
        assert_eq!(note_unit_from_pulses(3), "1/32");
        assert_eq!(note_unit_from_pulses(4), "1/16T");
    }

    #[test]
    fn note_unit_selection_index_preserves_option_order_and_defaults_invalid_labels() {
        for (index, option) in NOTE_UNIT_OPTIONS.iter().enumerate() {
            assert_eq!(note_unit_selection_index(option), index);
        }
        assert_eq!(
            note_unit_selection_index("invalid"),
            note_unit_selection_index(DEFAULT_NOTE_UNIT)
        );
        assert_eq!(
            NOTE_UNIT_OPTIONS[note_unit_selection_index("invalid")],
            DEFAULT_NOTE_UNIT
        );
    }

    #[test]
    fn invalid_note_units_use_the_canonical_runtime_default() {
        assert_eq!(
            note_unit_to_pulses(DEFAULT_NOTE_UNIT),
            DEFAULT_NOTE_UNIT_PULSES
        );
        assert_eq!(note_unit_to_pulses("invalid"), DEFAULT_NOTE_UNIT_PULSES);
        assert_eq!(
            note_unit_from_pulses(DEFAULT_NOTE_UNIT_PULSES),
            DEFAULT_NOTE_UNIT
        );
        assert_eq!(note_unit_from_pulses(7), DEFAULT_NOTE_UNIT);
    }
}
