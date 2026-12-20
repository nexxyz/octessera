//! How a slot voices its new notes: Glide, Unison, and Max Voices, the most voices it sounds at
//! once. The slot config carries them as its `glide` and `unison` objects and its `maxVoices`.

use super::note_glide::GlideConfig;
use super::scalar_param::ScalarMutation;
use super::types::{MAX_VOICES_PER_SLOT, SLOT_MAX_VOICES_DEFAULT};
use super::unison::UnisonConfig;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoicingConfig {
    pub glide: GlideConfig,
    pub unison: UnisonConfig,
    #[serde(rename = "maxVoices")]
    pub max_voices: u8,
}

impl Default for VoicingConfig {
    fn default() -> Self {
        Self {
            glide: GlideConfig::default(),
            unison: UnisonConfig::default(),
            max_voices: SLOT_MAX_VOICES_DEFAULT as u8,
        }
    }
}

impl VoicingConfig {
    pub(super) fn clamped(self) -> Self {
        Self {
            glide: self.glide.clamped(),
            unison: self.unison.clamped(),
            max_voices: self.max_voices.clamp(1, MAX_VOICES_PER_SLOT as u8),
        }
    }
}

/// Sets a slot's Max Voices to `value`, rounded into 1..=64.
pub(super) fn set_max_voices(max_voices: &mut u8, value: f32) -> ScalarMutation {
    if !value.is_finite() {
        return ScalarMutation::Rejected;
    }
    let voices = value.round().clamp(1.0, MAX_VOICES_PER_SLOT as f32) as u8;
    if *max_voices == voices {
        return ScalarMutation::Unchanged;
    }
    *max_voices = voices;
    ScalarMutation::Changed
}
