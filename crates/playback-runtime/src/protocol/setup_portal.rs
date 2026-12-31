use super::{RuntimeErrorCode, USER_DATA_TRANSFER_CODE_ALPHABET};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const SETUP_PORTAL_SUFFIX_MAX_CHARS: usize = 4;
const SETUP_PORTAL_PASSPHRASE_GROUP_CHARS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeSetupPortalPhase {
    Starting,
    PortalReady,
    Finalizing,
    Succeeded,
    Stopped,
    Failed,
    TimedOut,
    Unsupported,
}

impl RuntimeSetupPortalPhase {
    /// How far the setup has come; every way it can end ranks the same.
    pub fn rank(&self) -> u8 {
        match self {
            Self::Starting => 0,
            Self::PortalReady => 1,
            Self::Finalizing => 2,
            _ => 3,
        }
    }

    pub fn is_terminal(&self) -> bool {
        !matches!(self, Self::Starting | Self::PortalReady | Self::Finalizing)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeSetupPortalDisposition {
    Accepted,
    AlreadyRunning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeSetupPortalErrorCode {
    OperationFailed,
    Unavailable,
    InvalidPayload,
    Unsupported,
    RadioRestartRequired,
}

impl From<RuntimeSetupPortalErrorCode> for RuntimeErrorCode {
    fn from(code: RuntimeSetupPortalErrorCode) -> Self {
        match code {
            RuntimeSetupPortalErrorCode::OperationFailed => Self::OperationFailed,
            RuntimeSetupPortalErrorCode::Unavailable => Self::Unavailable,
            RuntimeSetupPortalErrorCode::InvalidPayload => Self::InvalidPayload,
            RuntimeSetupPortalErrorCode::Unsupported => Self::Unsupported,
            RuntimeSetupPortalErrorCode::RadioRestartRequired => Self::OperationFailed,
        }
    }
}

/// `remote = "Self"` keeps the derived conversions apart, so the trait impls below can validate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(remote = "Self", rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeSetupPortalStatus {
    pub phase: RuntimeSetupPortalPhase,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub disposition: Option<RuntimeSetupPortalDisposition>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub portal_suffix: Option<String>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub portal_passphrase: Option<String>,
    pub reboot_required: bool,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub error_code: Option<RuntimeSetupPortalErrorCode>,
}

/// A field may be left out, but an explicit null is an error.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

impl RuntimeSetupPortalStatus {
    pub fn validate(&self) -> Result<(), String> {
        if self.reboot_required {
            return Err("setup portal rebootRequired must be false".into());
        }
        if let Some(suffix) = self.portal_suffix.as_deref() {
            validate_portal_suffix(suffix)?;
        }
        if let Some(passphrase) = self.portal_passphrase.as_deref() {
            validate_portal_passphrase(passphrase)?;
            if self.phase != RuntimeSetupPortalPhase::PortalReady {
                return Err(
                    "only portal_ready setup portal status can contain portalPassphrase".into(),
                );
            }
        }
        if self.disposition.is_some() != (self.phase == RuntimeSetupPortalPhase::Starting) {
            return Err("only and every starting setup portal status contains disposition".into());
        }
        if self.portal_suffix.is_some() != (self.phase == RuntimeSetupPortalPhase::PortalReady) {
            return Err(
                "only and every portal_ready setup portal status contains portalSuffix".into(),
            );
        }
        use RuntimeSetupPortalErrorCode as Code;
        let error_code_fits = match self.phase {
            RuntimeSetupPortalPhase::Failed => matches!(
                self.error_code,
                Some(
                    Code::OperationFailed
                        | Code::Unavailable
                        | Code::InvalidPayload
                        | Code::RadioRestartRequired
                )
            ),
            RuntimeSetupPortalPhase::TimedOut => self.error_code == Some(Code::Unavailable),
            RuntimeSetupPortalPhase::Unsupported => self.error_code == Some(Code::Unsupported),
            _ => self.error_code.is_none(),
        };
        if !error_code_fits {
            return Err("setup portal errorCode does not fit its phase".into());
        }
        Ok(())
    }
}

fn validate_portal_passphrase(value: &str) -> Result<(), String> {
    let grouped = value.split_once('-').is_some_and(|(first, second)| {
        is_portal_passphrase_group(first) && is_portal_passphrase_group(second)
    });
    if !grouped {
        return Err(
            "setup portal portalPassphrase must be two dash-joined groups of four transfer-code characters"
                .into(),
        );
    }
    Ok(())
}

fn is_portal_passphrase_group(group: &str) -> bool {
    group.len() == SETUP_PORTAL_PASSPHRASE_GROUP_CHARS
        && group
            .bytes()
            .all(|character| USER_DATA_TRANSFER_CODE_ALPHABET.contains(&character))
}

fn validate_portal_suffix(value: &str) -> Result<(), String> {
    if value.len() != SETUP_PORTAL_SUFFIX_MAX_CHARS
        || !value
            .bytes()
            .all(|character| character.is_ascii_digit() || matches!(character, b'a'..=b'f'))
    {
        return Err(
            "setup portal portalSuffix must be four lowercase hexadecimal characters".into(),
        );
    }
    Ok(())
}

impl Serialize for RuntimeSetupPortalStatus {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        Self::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for RuntimeSetupPortalStatus {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let status = Self::deserialize(deserializer)?;
        status.validate().map_err(serde::de::Error::custom)?;
        Ok(status)
    }
}
