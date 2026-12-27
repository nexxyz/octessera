use super::AudioOutputSet;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UsbDataRole {
    #[default]
    Gadget,
    Host,
}

impl UsbDataRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gadget => "gadget",
            Self::Host => "host",
        }
    }

    pub const fn is_host(self) -> bool {
        matches!(self, Self::Host)
    }

    /// Host needs the port, so USB audio and MIDI must be off.
    pub(super) fn check_free(self, usb_audio: bool, midi_to_computer: bool) -> Result<(), String> {
        let taken_by = match self {
            Self::Host if usb_audio => "audioOutputs.usb",
            Self::Host if midi_to_computer => "usb.midiOutEnabled",
            _ => return Ok(()),
        };
        Err(format!(
            "runtimeConfig.{taken_by} must be false when runtimeConfig.usb.dataRole is host"
        ))
    }

    /// What `USB To` calls the role.
    pub(crate) const fn menu_value(self) -> &'static str {
        match self {
            Self::Gadget => "Computer",
            Self::Host => "USB Gear",
        }
    }

    pub(super) fn from_menu_value(value: &str) -> Option<Self> {
        [Self::Gadget, Self::Host]
            .into_iter()
            .find(|role| role.menu_value() == value)
    }
}

/// The audio outputs and USB settings of a full config, as the runtime loads them and a board
/// applies them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceIoConfig {
    pub audio_outputs: AudioOutputSet,
    pub midi_to_computer: bool,
    pub data_role: UsbDataRole,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UsbSettings {
    data_role: UsbDataRole,
    #[serde(rename = "midiOutEnabled")]
    midi_to_computer: bool,
}

impl DeviceIoConfig {
    pub fn from_runtime_config(runtime: &Value) -> Result<Self, String> {
        let setting = |key: &str| {
            runtime
                .get(key)
                .ok_or_else(|| format!("runtimeConfig.{key} is required"))
        };
        let audio_outputs = AudioOutputSet::decode(setting("audioOutputs")?)?;
        let usb = setting("usb")?;
        if !usb.is_object() {
            return Err("runtimeConfig.usb must be an object".into());
        }
        let usb = UsbSettings::deserialize(usb)
            .map_err(|error| format!("runtimeConfig.usb is invalid: {error}"))?;
        usb.data_role
            .check_free(audio_outputs.usb(), usb.midi_to_computer)?;
        Ok(Self {
            audio_outputs,
            midi_to_computer: usb.midi_to_computer,
            data_role: usb.data_role,
        })
    }
}

impl super::audio_io_settings::NativeAudioIoSettings {
    pub(super) fn validate_usb_data_role(&self) -> Result<(), String> {
        self.usb_data_role
            .check_free(self.audio_outputs.usb(), self.midi_to_computer)
    }
}
