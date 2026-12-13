use serde::{Deserialize, Serialize};

/// Declares one voice type's live parameter ids, one row `Variant => "dotted.path"` each. The
/// enum gets `ALL` in declaration order, which is also each id's discriminant and latest-value
/// cell offset, and `from_path`, an exact match on the dotted path. With `serialized as paths`
/// serde writes the path; otherwise it writes the variant name.
macro_rules! voice_param_ids {
    ($name:ident serialized as paths { $($variant:ident => $path:literal,)+ }) => {
        voice_param_ids!(@declare $name [$(#[serde(rename = $path)] $variant => $path,)+]);
    };
    ($name:ident { $($variant:ident => $path:literal,)+ }) => {
        voice_param_ids!(@declare $name [$($variant => $path,)+]);
    };
    (@declare $name:ident [$($(#[$meta:meta])* $variant:ident => $path:literal,)+]) => {
        #[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
        pub enum $name {
            $($(#[$meta])* $variant,)+
        }

        impl $name {
            pub const ALL: [Self; [$($path),+].len()] = [$(Self::$variant),+];

            pub fn from_path(path: &str) -> Option<Self> {
                Some(match path {
                    $($path => Self::$variant,)+
                    _ => return None,
                })
            }
        }
    };
}

voice_param_ids!(SynthParamId serialized as paths {
    Osc1LevelPct => "synth.osc1.levelPct",
    Osc1DetuneCents => "synth.osc1.detuneCents",
    Osc1PulseWidthPct => "synth.osc1.pulseWidthPct",
    Osc2LevelPct => "synth.osc2.levelPct",
    Osc2DetuneCents => "synth.osc2.detuneCents",
    Osc2PulseWidthPct => "synth.osc2.pulseWidthPct",
    AmpGainPct => "synth.amp.gainPct",
    AmpVelocitySensitivityPct => "synth.amp.velocitySensitivityPct",
    AmpEnvAttackMs => "synth.ampEnv.attackMs",
    AmpEnvDecayMs => "synth.ampEnv.decayMs",
    AmpEnvSustainPct => "synth.ampEnv.sustainPct",
    AmpEnvReleaseMs => "synth.ampEnv.releaseMs",
    FilterCutoffHz => "synth.filter.cutoffHz",
    FilterResonance => "synth.filter.resonance",
    FilterEnvAmountPct => "synth.filter.envAmountPct",
    FilterKeyTrackingPct => "synth.filter.keyTrackingPct",
    FilterEnvAttackMs => "synth.filterEnv.attackMs",
    FilterEnvDecayMs => "synth.filterEnv.decayMs",
    FilterEnvSustainPct => "synth.filterEnv.sustainPct",
    FilterEnvReleaseMs => "synth.filterEnv.releaseMs",
});

voice_param_ids!(FmParamId {
    RatioFineCents => "fm.ratioFineCents",
    Index => "fm.index",
    VelocityToIndexPct => "fm.velocityToIndexPct",
    ModShapePct => "fm.modShapePct",
    ModMixPct => "fm.modMixPct",
    IndexEnvAttackMs => "fm.indexEnv.attackMs",
    IndexEnvDecayMs => "fm.indexEnv.decayMs",
    IndexEnvSustainPct => "fm.indexEnv.sustainPct",
    IndexEnvReleaseMs => "fm.indexEnv.releaseMs",
    AmpGainPct => "fm.amp.gainPct",
    AmpVelocitySensitivityPct => "fm.amp.velocitySensitivityPct",
    AmpEnvAttackMs => "fm.ampEnv.attackMs",
    AmpEnvDecayMs => "fm.ampEnv.decayMs",
    AmpEnvSustainPct => "fm.ampEnv.sustainPct",
    AmpEnvReleaseMs => "fm.ampEnv.releaseMs",
    FilterCutoffHz => "fm.filter.cutoffHz",
    FilterResonance => "fm.filter.resonance",
    FilterEnvAmountPct => "fm.filter.envAmountPct",
    FilterKeyTrackingPct => "fm.filter.keyTrackingPct",
    FilterEnvAttackMs => "fm.filterEnv.attackMs",
    FilterEnvDecayMs => "fm.filterEnv.decayMs",
    FilterEnvSustainPct => "fm.filterEnv.sustainPct",
    FilterEnvReleaseMs => "fm.filterEnv.releaseMs",
});

voice_param_ids!(PluckParamId {
    DecayMs => "pluck.decayMs",
    BrightnessPct => "pluck.brightnessPct",
    PickPositionPct => "pluck.pickPositionPct",
    PickDepthPct => "pluck.pickDepthPct",
    DispersionPct => "pluck.dispersionPct",
    BodyAmountPct => "pluck.bodyAmountPct",
    BodyFrequencyHz => "pluck.bodyFrequencyHz",
    AmpGainPct => "pluck.amp.gainPct",
    AmpVelocitySensitivityPct => "pluck.amp.velocitySensitivityPct",
    AmpEnvAttackMs => "pluck.ampEnv.attackMs",
    AmpEnvDecayMs => "pluck.ampEnv.decayMs",
    AmpEnvSustainPct => "pluck.ampEnv.sustainPct",
    AmpEnvReleaseMs => "pluck.ampEnv.releaseMs",
    FilterCutoffHz => "pluck.filter.cutoffHz",
    FilterResonance => "pluck.filter.resonance",
    FilterEnvAmountPct => "pluck.filter.envAmountPct",
    FilterKeyTrackingPct => "pluck.filter.keyTrackingPct",
    FilterEnvAttackMs => "pluck.filterEnv.attackMs",
    FilterEnvDecayMs => "pluck.filterEnv.decayMs",
    FilterEnvSustainPct => "pluck.filterEnv.sustainPct",
    FilterEnvReleaseMs => "pluck.filterEnv.releaseMs",
});

voice_param_ids!(DrumParamId {
    TuneSemis => "drum.tuneSemis",
    DecayMs => "drum.decayMs",
    TonePct => "drum.tonePct",
    AttackMs => "drum.attackMs",
    SweepSemis => "drum.sweepSemis",
    SweepMs => "drum.sweepMs",
    NoiseMixPct => "drum.noiseMixPct",
    LevelPct => "drum.levelPct",
    AmpGainPct => "drum.amp.gainPct",
    AmpVelocitySensitivityPct => "drum.amp.velocitySensitivityPct",
    FilterCutoffHz => "drum.filter.cutoffHz",
    FilterResonance => "drum.filter.resonance",
    FilterEnvAmountPct => "drum.filter.envAmountPct",
    FilterKeyTrackingPct => "drum.filter.keyTrackingPct",
    FilterEnvAttackMs => "drum.filterEnv.attackMs",
    FilterEnvDecayMs => "drum.filterEnv.decayMs",
    FilterEnvSustainPct => "drum.filterEnv.sustainPct",
    FilterEnvReleaseMs => "drum.filterEnv.releaseMs",
});

impl DrumParamId {
    pub fn is_voice_param(self) -> bool {
        matches!(
            self,
            Self::TuneSemis
                | Self::DecayMs
                | Self::TonePct
                | Self::AttackMs
                | Self::SweepSemis
                | Self::SweepMs
                | Self::NoiseMixPct
                | Self::LevelPct
        )
    }
}

voice_param_ids!(SampleBankParamId serialized as paths {
    TuneSemis => "sample.tuneSemis",
    AmpGainPct => "sample.amp.gainPct",
    AmpVelocitySensitivityPct => "sample.amp.velocitySensitivityPct",
    FilterCutoffHz => "sample.filter.cutoffHz",
    FilterResonance => "sample.filter.resonance",
    Slot1StartPct => "sample.slots.0.startPct",
    Slot2StartPct => "sample.slots.1.startPct",
    Slot3StartPct => "sample.slots.2.startPct",
    Slot4StartPct => "sample.slots.3.startPct",
    Slot5StartPct => "sample.slots.4.startPct",
    Slot6StartPct => "sample.slots.5.startPct",
    Slot7StartPct => "sample.slots.6.startPct",
    Slot8StartPct => "sample.slots.7.startPct",
    Slot1Loop => "sample.slots.0.loop",
    Slot2Loop => "sample.slots.1.loop",
    Slot3Loop => "sample.slots.2.loop",
    Slot4Loop => "sample.slots.3.loop",
    Slot5Loop => "sample.slots.4.loop",
    Slot6Loop => "sample.slots.5.loop",
    Slot7Loop => "sample.slots.6.loop",
    Slot8Loop => "sample.slots.7.loop",
    FilterEnvAmountPct => "sample.filter.envAmountPct",
    FilterKeyTrackingPct => "sample.filter.keyTrackingPct",
    AmpEnvAttackMs => "sample.ampEnv.attackMs",
    AmpEnvDecayMs => "sample.ampEnv.decayMs",
    AmpEnvSustainPct => "sample.ampEnv.sustainPct",
    AmpEnvReleaseMs => "sample.ampEnv.releaseMs",
    FilterEnvAttackMs => "sample.filterEnv.attackMs",
    FilterEnvDecayMs => "sample.filterEnv.decayMs",
    FilterEnvSustainPct => "sample.filterEnv.sustainPct",
    FilterEnvReleaseMs => "sample.filterEnv.releaseMs",
});

impl SampleBankParamId {
    /// A sample slot's Start or Loop id: the slot, and whether it sets the Loop mode (`0` off,
    /// `1` forward, `2` ping-pong). A voice reads both when it starts, so neither touches a
    /// sounding one.
    pub fn sample_slot(self) -> Option<(usize, bool)> {
        Some(match self {
            Self::Slot1StartPct => (0, false),
            Self::Slot2StartPct => (1, false),
            Self::Slot3StartPct => (2, false),
            Self::Slot4StartPct => (3, false),
            Self::Slot5StartPct => (4, false),
            Self::Slot6StartPct => (5, false),
            Self::Slot7StartPct => (6, false),
            Self::Slot8StartPct => (7, false),
            Self::Slot1Loop => (0, true),
            Self::Slot2Loop => (1, true),
            Self::Slot3Loop => (2, true),
            Self::Slot4Loop => (3, true),
            Self::Slot5Loop => (4, true),
            Self::Slot6Loop => (5, true),
            Self::Slot7Loop => (6, true),
            Self::Slot8Loop => (7, true),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScalarMutation {
    Changed,
    Unchanged,
    Rejected,
}
