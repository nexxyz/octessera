use super::fx_params::compile_fx_bus_params;
use super::types::FxBusSlotConfig;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FxKind {
    None,
    Tremolo,
    Delay,
    Vibrato,
    Chorus,
    Flanger,
    FilterLfo,
    Wah,
    Reverb,
    Glitch,
    AutoPan,
    Duck,
    Gate,
    FilterFollow,
    Vocoder,
    Saturator,
    Distortion,
    Bitcrusher,
    Compressor,
    Eq,
    Vinyl,
}

impl FxKind {
    /// Every kind with its saved name, each at its discriminant, so a table with one entry per
    /// kind is `NAMED.len()` long.
    const NAMED: [(&'static str, Self); 21] = [
        ("none", Self::None),
        ("tremolo", Self::Tremolo),
        ("delay", Self::Delay),
        ("vibrato", Self::Vibrato),
        ("chorus", Self::Chorus),
        ("flanger", Self::Flanger),
        ("filter_lfo", Self::FilterLfo),
        ("wah", Self::Wah),
        ("reverb", Self::Reverb),
        ("glitch", Self::Glitch),
        ("auto_pan", Self::AutoPan),
        ("duck", Self::Duck),
        ("gate", Self::Gate),
        ("filter_follow", Self::FilterFollow),
        ("vocoder", Self::Vocoder),
        ("saturator", Self::Saturator),
        ("distortion", Self::Distortion),
        ("bitcrusher", Self::Bitcrusher),
        ("compressor", Self::Compressor),
        ("eq", Self::Eq),
        ("vinyl", Self::Vinyl),
    ];

    pub(super) fn parse(kind: &str) -> Option<Self> {
        Self::NAMED
            .iter()
            .find(|(name, _)| *name == kind)
            .map(|(_, named)| *named)
    }
}

const _: () = {
    let mut index = 0;
    while index < FxKind::NAMED.len() {
        assert!(FxKind::NAMED[index].1 as usize == index);
        index += 1;
    }
};

/// Whether an FX type hears another instrument or bus, picked by its Source and Source Tap. Worked
/// out once per type, since the Route page asks on every LED frame.
pub fn fx_listens_to_source(kind: &str) -> bool {
    static LISTENS: [OnceLock<bool>; FxKind::NAMED.len()] =
        [const { OnceLock::new() }; FxKind::NAMED.len()];
    FxKind::parse(kind).is_some_and(|parsed| {
        *LISTENS[parsed as usize].get_or_init(|| {
            compile_fx_bus_params(&FxBusSlotConfig::Kind(kind.into()))
                .source()
                .is_some()
        })
    })
}
