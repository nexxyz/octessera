//! How a slot voices its new notes beyond one voice per note: Glide and Unison. The slot config
//! carries them as its `glide` and `unison` objects.

use super::note_glide::GlideConfig;
use super::unison::UnisonConfig;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoicingConfig {
    pub glide: GlideConfig,
    pub unison: UnisonConfig,
}

impl VoicingConfig {
    pub(super) fn clamped(self) -> Self {
        Self {
            glide: self.glide.clamped(),
            unison: self.unison.clamped(),
        }
    }
}
