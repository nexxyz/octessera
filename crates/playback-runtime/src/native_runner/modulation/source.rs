use platform_core::LAYER_COUNT;

pub(crate) const AXIS_SLOT_COUNT: usize = 2;
const LAYER_XY_SOURCE_COUNT: usize = AXIS_SLOT_COUNT * 2;
const GLOBAL_LFO_SOURCE_COUNT: usize = 8;
const MIDI_CC_SOURCE_COUNT: usize = 8;
const PLAY_XY_BASE: usize = LAYER_COUNT * LAYER_XY_SOURCE_COUNT;
const GLOBAL_LFO_BASE: usize = PLAY_XY_BASE + 2;
const MIDI_CC_BASE: usize = GLOBAL_LFO_BASE + GLOBAL_LFO_SOURCE_COUNT;
// The Intensity slots, then the wheels' came after the others, so they follow them and move no older
// source.
const LAYER_INTENSITY_BASE: usize = MIDI_CC_BASE + MIDI_CC_SOURCE_COUNT;

platform_core::wire_name_enum! {
    /// What a layer's mapping slots and value lanes follow: its tile's column, its row or its
    /// intensity, or a wheel of the MIDI keyboard on its channel, where channel pressure is one too.
    #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
    pub(crate) enum ModulationAxis {
        X => "x",
        Y => "y",
        Intensity => "intensity",
        PitchWheel => "pitchWheel",
        ModWheel => "modWheel",
        Pressure => "pressure",
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct ModulationSourceId(usize);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ModulationSourceError {
    LayerIndex,
    AxisSlot,
    LfoSlot,
    MidiCcSlot,
}

impl ModulationAxis {
    /// The wheel it is among a keyboard's, none for what a tile gives.
    pub(crate) fn wheel(self) -> Option<usize> {
        (self as usize).checked_sub(Self::PitchWheel as usize)
    }

    /// Whether its lanes shift along the grid with a Grid Offs.
    pub(crate) fn is_on_grid(self) -> bool {
        matches!(self, Self::X | Self::Y)
    }

    /// Its group's name in a layer's Link menu.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::X => "X Axis",
            Self::Y => "Y Axis",
            Self::Intensity => "Intensity",
            Self::PitchWheel => "Pitch Wheel",
            Self::ModWheel => "Mod Wheel",
            Self::Pressure => "Pressure",
        }
    }

    /// Its name in front of one of its rows, where the group is not in sight.
    pub(crate) const fn short_label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Intensity => "Int",
            Self::PitchWheel => "Pitch",
            Self::ModWheel => "Mod",
            Self::Pressure => "Press",
        }
    }
}

impl ModulationSourceId {
    #[cfg(test)]
    pub(crate) const COUNT: usize = LAYER_INTENSITY_BASE
        + (ModulationAxis::ALL.len() - ModulationAxis::Intensity as usize)
            * LAYER_COUNT
            * AXIS_SLOT_COUNT;

    pub(crate) fn layer_axis(
        layer_index: usize,
        axis: ModulationAxis,
        slot: usize,
    ) -> Result<Self, ModulationSourceError> {
        if layer_index >= LAYER_COUNT {
            return Err(ModulationSourceError::LayerIndex);
        }
        if slot >= AXIS_SLOT_COUNT {
            return Err(ModulationSourceError::AxisSlot);
        }
        Ok(Self(
            match (axis as usize).checked_sub(ModulationAxis::Intensity as usize) {
                Some(later) => {
                    LAYER_INTENSITY_BASE
                        + (later * LAYER_COUNT + layer_index) * AXIS_SLOT_COUNT
                        + slot
                }
                None => {
                    layer_index * LAYER_XY_SOURCE_COUNT + AXIS_SLOT_COUNT * axis as usize + slot
                }
            },
        ))
    }

    pub(crate) fn global_lfo(slot: usize) -> Result<Self, ModulationSourceError> {
        if slot >= GLOBAL_LFO_SOURCE_COUNT {
            return Err(ModulationSourceError::LfoSlot);
        }
        Ok(Self(GLOBAL_LFO_BASE + slot))
    }

    pub(crate) fn midi_cc(slot: usize) -> Result<Self, ModulationSourceError> {
        if slot >= MIDI_CC_SOURCE_COUNT {
            return Err(ModulationSourceError::MidiCcSlot);
        }
        Ok(Self(MIDI_CC_BASE + slot))
    }

    pub(crate) const fn play_x() -> Self {
        Self(PLAY_XY_BASE)
    }

    pub(crate) const fn play_y() -> Self {
        Self(PLAY_XY_BASE + 1)
    }

    pub(crate) fn is_global_lfo(self) -> bool {
        (GLOBAL_LFO_BASE..MIDI_CC_BASE).contains(&self.0)
    }

    #[cfg(test)]
    pub(crate) fn all() -> Vec<Self> {
        (0..Self::COUNT)
            .filter_map(Self::from_stable_index)
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn from_stable_index(index: usize) -> Option<Self> {
        (index < Self::COUNT).then_some(Self(index))
    }

    #[cfg(test)]
    pub(crate) fn stable_index(self) -> usize {
        self.0
    }

    #[cfg(test)]
    pub(crate) fn label(self) -> String {
        if self.0 >= LAYER_INTENSITY_BASE {
            let index = self.0 - LAYER_INTENSITY_BASE;
            let slots = LAYER_COUNT * AXIS_SLOT_COUNT;
            let axis = ModulationAxis::ALL[ModulationAxis::Intensity as usize + index / slots];
            return format!(
                "L{} {}{}",
                index % slots / AXIS_SLOT_COUNT + 1,
                axis.short_label(),
                index % AXIS_SLOT_COUNT + 1
            );
        }
        if self.0 < PLAY_XY_BASE {
            let layer_index = self.0 / LAYER_XY_SOURCE_COUNT;
            let axis_slot = self.0 % LAYER_XY_SOURCE_COUNT;
            let axis = ["X", "Y"][axis_slot / AXIS_SLOT_COUNT];
            return format!(
                "L{} {}{}",
                layer_index + 1,
                axis,
                axis_slot % AXIS_SLOT_COUNT + 1
            );
        }
        match self.0 - PLAY_XY_BASE {
            0 => "Play X".into(),
            1 => "Play Y".into(),
            _ if self.is_global_lfo() => format!("LFO{}", self.0 - GLOBAL_LFO_BASE + 1),
            _ => format!("CC{}", self.0 - MIDI_CC_BASE + 1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_order_is_complete_and_stable() {
        let sources = ModulationSourceId::all();
        assert_eq!(sources.len(), ModulationSourceId::COUNT);
        assert_eq!(sources[0].label(), "L1 X1");
        assert_eq!(sources[3].label(), "L1 Y2");
        assert_eq!(sources[4].label(), "L2 X1");
        assert_eq!(sources[31].label(), "L8 Y2");
        assert_eq!(sources[32].label(), "Play X");
        assert_eq!(sources[33].label(), "Play Y");
        assert_eq!(sources[34].label(), "LFO1");
        assert_eq!(sources[41].label(), "LFO8");
        assert_eq!(sources[42].label(), "CC1");
        assert_eq!(sources[49].label(), "CC8");
        assert_eq!(sources[50].label(), "L1 Int1");
        assert_eq!(sources[51].label(), "L1 Int2");
        assert_eq!(sources[65].label(), "L8 Int2");
        assert_eq!(sources[66].label(), "L1 Pitch1");
        assert_eq!(sources[81].label(), "L8 Pitch2");
        assert_eq!(sources[82].label(), "L1 Mod1");
        assert_eq!(sources[98].label(), "L1 Press1");
        assert_eq!(sources[113].label(), "L8 Press2");
        assert_eq!(sources.len(), 114);
        assert!(!sources[42].is_global_lfo());
        assert!(sources[41].is_global_lfo());
        assert!(!sources[50].is_global_lfo());
        for (index, source) in sources.into_iter().enumerate() {
            assert_eq!(source.stable_index(), index);
            assert_eq!(ModulationSourceId::from_stable_index(index), Some(source));
        }
    }

    #[test]
    fn source_constructors_reject_invalid_identity_parts() {
        assert_eq!(
            ModulationSourceId::layer_axis(LAYER_COUNT, ModulationAxis::X, 0),
            Err(ModulationSourceError::LayerIndex)
        );
        assert_eq!(
            ModulationSourceId::layer_axis(0, ModulationAxis::X, AXIS_SLOT_COUNT),
            Err(ModulationSourceError::AxisSlot)
        );
        assert_eq!(
            ModulationSourceId::global_lfo(GLOBAL_LFO_SOURCE_COUNT),
            Err(ModulationSourceError::LfoSlot)
        );
        assert_eq!(
            ModulationSourceId::midi_cc(MIDI_CC_SOURCE_COUNT),
            Err(ModulationSourceError::MidiCcSlot)
        );
    }
}
