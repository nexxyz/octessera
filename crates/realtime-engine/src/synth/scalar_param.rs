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

// A slot's Vibrato, which every internal voice of the slot follows; Enabled and Phase Lock take
// `1` on and `0` off, Rate hundredths of a hertz, Rate Mode `0` for Hz and `1` for the note
// Rate Pulses long on the tempo clock.
voice_param_ids!(VibratoParamId {
    Enabled => "vibrato.enabled",
    DepthCents => "vibrato.depthCents",
    RateHz => "vibrato.rateHz",
    DelayMs => "vibrato.delayMs",
    PhaseDeg => "vibrato.phaseDeg",
    RateMode => "vibrato.rateMode",
    RatePulses => "vibrato.ratePulses",
    PhaseLock => "vibrato.phaseLock",
});

// A slot's Glide and Unison, which its new notes follow; Legato takes `1` and Always `0`.
voice_param_ids!(GlideUnisonParamId {
    GlideTimeMs => "glide.timeMs",
    GlideLegato => "glide.mode",
    UnisonVoices => "unison.voices",
    UnisonDetuneCents => "unison.detuneCents",
    MaxVoices => "maxVoices",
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
    Slot1LoopStartPct => "sample.slots.0.loopStartPct",
    Slot2LoopStartPct => "sample.slots.1.loopStartPct",
    Slot3LoopStartPct => "sample.slots.2.loopStartPct",
    Slot4LoopStartPct => "sample.slots.3.loopStartPct",
    Slot5LoopStartPct => "sample.slots.4.loopStartPct",
    Slot6LoopStartPct => "sample.slots.5.loopStartPct",
    Slot7LoopStartPct => "sample.slots.6.loopStartPct",
    Slot8LoopStartPct => "sample.slots.7.loopStartPct",
    Slot1LoopEndPct => "sample.slots.0.loopEndPct",
    Slot2LoopEndPct => "sample.slots.1.loopEndPct",
    Slot3LoopEndPct => "sample.slots.2.loopEndPct",
    Slot4LoopEndPct => "sample.slots.3.loopEndPct",
    Slot5LoopEndPct => "sample.slots.4.loopEndPct",
    Slot6LoopEndPct => "sample.slots.5.loopEndPct",
    Slot7LoopEndPct => "sample.slots.6.loopEndPct",
    Slot8LoopEndPct => "sample.slots.7.loopEndPct",
    Slot1LoopFadeMs => "sample.slots.0.loopFadeMs",
    Slot2LoopFadeMs => "sample.slots.1.loopFadeMs",
    Slot3LoopFadeMs => "sample.slots.2.loopFadeMs",
    Slot4LoopFadeMs => "sample.slots.3.loopFadeMs",
    Slot5LoopFadeMs => "sample.slots.4.loopFadeMs",
    Slot6LoopFadeMs => "sample.slots.5.loopFadeMs",
    Slot7LoopFadeMs => "sample.slots.6.loopFadeMs",
    Slot8LoopFadeMs => "sample.slots.7.loopFadeMs",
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

/// One live parameter of an instrument slot, in the family whose config holds it.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceParam {
    Synth(SynthParamId),
    Fm(FmParamId),
    Pluck(PluckParamId),
    /// One kit voice's parameter, or one the whole kit shares, whose `voice` is 0.
    Drum {
        voice: u8,
        param: DrumParamId,
    },
    SampleBank(SampleBankParamId),
    Vibrato(VibratoParamId),
    GlideUnison(GlideUnisonParamId),
}

impl VoiceParam {
    /// The parameter at the dotted path an instrument's config has it at: `fm.index`, or
    /// `drum.voices.2.tuneSemis` for one kit voice's.
    pub fn from_path(path: &str) -> Option<Self> {
        if let Some((voice, field)) = path
            .strip_prefix("drum.voices.")
            .and_then(|path| path.split_once('.'))
        {
            return Some(Self::Drum {
                voice: voice.parse().ok()?,
                param: DrumParamId::from_path(&format!("drum.{field}"))?,
            });
        }
        match path.split('.').next()? {
            "synth" => SynthParamId::from_path(path).map(Self::Synth),
            "fm" => FmParamId::from_path(path).map(Self::Fm),
            "pluck" => PluckParamId::from_path(path).map(Self::Pluck),
            "drum" => DrumParamId::from_path(path).map(|param| Self::Drum { voice: 0, param }),
            "sample" => SampleBankParamId::from_path(path).map(Self::SampleBank),
            "vibrato" => VibratoParamId::from_path(path).map(Self::Vibrato),
            _ => GlideUnisonParamId::from_path(path).map(Self::GlideUnison),
        }
    }
}

/// Which part of a sample slot's playback a live bank parameter sets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SampleSlotField {
    StartPct,
    LoopMode,
    LoopStartPct,
    LoopEndPct,
    LoopFadeMs,
}

impl SampleBankParamId {
    /// A sample slot's Start or Loop id: the slot and the playback field it sets (Loop mode is
    /// `0` off, `1` forward, `2` ping-pong). A voice reads them all when it starts, so none
    /// touches a sounding one. The ids run slot by slot within each field, in `SampleSlotField`
    /// order, from `Slot1StartPct`.
    pub fn sample_slot(self) -> Option<(usize, SampleSlotField)> {
        use SampleSlotField::*;
        const FIELDS: [SampleSlotField; 5] =
            [StartPct, LoopMode, LoopStartPct, LoopEndPct, LoopFadeMs];
        let offset = (self as usize).checked_sub(Self::Slot1StartPct as usize)?;
        let field = *FIELDS.get(offset / SLOTS_PER_FIELD)?;
        Some((offset % SLOTS_PER_FIELD, field))
    }
}

const SLOTS_PER_FIELD: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScalarMutation {
    Changed,
    Unchanged,
    Rejected,
}
