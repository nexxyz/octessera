use serde::{Serialize, Serializer};

platform_core::wire_name_enum! {
    /// The saved Play page.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(crate) enum PlayMode {
        Mix => "mix",
        Pan => "pan",
        Route => "route",
        Tempo => "tempo",
        Lfo => "lfo",
        Faders => "faders",
        Fx => "fx",
        Xy => "xy",
        Transpose => "transpose",
        Rate => "rate",
        TriggerGate => "trigger-gate",
        Launch => "launch",
    }
}

/// The Play page the grid shows now; `None` while the grid plays the active layer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ActivePlayMode {
    None,
    Page(PlayMode),
}

impl ActivePlayMode {
    pub(crate) const fn wire_name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Page(mode) => mode.wire_name(),
        }
    }
}

impl Serialize for ActivePlayMode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.wire_name())
    }
}
