use super::{
    RuntimeAudioCommand, RuntimeBluetoothDeviceAction, RuntimeErrorCode, RuntimeErrorDomain,
    RuntimeErrorFacts, RuntimeOperation, RuntimeStoreResult,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How a preset save treats an existing preset of the same name; unset saves a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresetSaveMode {
    Overwrite,
}

/// How a default save is written; unset writes it now, deferred waits for the host's quiet period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DefaultSaveMode {
    Deferred,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuntimePlatformEffect {
    StoreListPresets,
    StoreLoadPreset {
        name: String,
    },
    /// Lists the recovery copy and the rolling backups, as `store_files::saved_copies` names them.
    StoreListSavedCopies,
    StoreLoadSavedCopy {
        name: String,
    },
    StoreSavePreset {
        name: String,
        payload: Value,
        #[serde(default)]
        mode: Option<PresetSaveMode>,
        revision: u64,
    },
    StoreDeletePreset {
        name: String,
    },
    /// Renames the stored preset `from` to `name`; an existing `name` is replaced only in
    /// overwrite mode.
    StoreRenamePreset {
        from: String,
        name: String,
        #[serde(default)]
        mode: Option<PresetSaveMode>,
    },
    StoreLoadDefault,
    StoreSaveDefault {
        payload: Value,
        #[serde(default)]
        mode: Option<DefaultSaveMode>,
    },
    StoreLoadSystem,
    StoreResetSystem,
    StoreSaveSystem {
        payload: Value,
    },
    StoreSaveBackup {
        payload: Value,
    },
    StoreSaveRecovery {
        payload: Value,
    },
    ApplyDeviceConfig {
        payload: Value,
    },
    UsbSdTransferStart,
    UsbSdTransferStop,
    MaintenanceHold {
        active: bool,
    },
    BluetoothScan {
        active: bool,
    },
    BluetoothDevice {
        address: String,
        action: RuntimeBluetoothDeviceAction,
    },
    RecordingStartAudio {
        #[serde(rename = "maxMinutes")]
        max_minutes: u16,
    },
    RecordingStartAudioOled {
        #[serde(rename = "maxMinutes")]
        max_minutes: u16,
    },
    RecordingStop,
    MidiListOutputsRequest,
    MidiListInputsRequest,
    MidiSelectOutput {
        id: Option<String>,
    },
    MidiSelectInput {
        id: Option<String>,
    },
    MidiPanic,
    /// The desktop's audio outputs, answered by an `AudioOutputStatus`.
    AudioOutputsRequest,
    /// Plays on the desktop audio output named `id`, or on the system default.
    AudioSelectOutput {
        id: Option<String>,
    },
    Reboot,
    Shutdown,
    RestartApp,
    UpdateCheck,
    UpdateApply,
    Rollback,
    SystemInfoRequest,
    SetupPortalOpen,
    SetupPortalClose,
    UserDataTransferOpen,
    UserDataTransferClose,
    SampleListRequest {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        #[serde(rename = "sampleSlot")]
        sample_slot: usize,
        dir: String,
    },
    AudioCommand {
        command: RuntimeAudioCommand,
    },
}

impl RuntimePlatformEffect {
    pub fn operation(&self) -> RuntimeOperation {
        match self {
            Self::StoreListPresets => RuntimeOperation::StoreListPresets,
            Self::StoreListSavedCopies => RuntimeOperation::StoreListSavedCopies,
            Self::StoreLoadPreset { .. } | Self::StoreLoadSavedCopy { .. } => {
                RuntimeOperation::StoreLoadPreset
            }
            Self::StoreSavePreset { .. } | Self::StoreRenamePreset { .. } => {
                RuntimeOperation::StoreSavePreset
            }
            Self::StoreDeletePreset { .. } => RuntimeOperation::StoreDeletePreset,
            Self::StoreLoadDefault => RuntimeOperation::StoreLoadDefault,
            Self::StoreSaveDefault { .. } => RuntimeOperation::StoreSaveDefault,
            Self::StoreLoadSystem | Self::StoreResetSystem => RuntimeOperation::StoreLoadSystem,
            Self::StoreSaveSystem { .. } => RuntimeOperation::StoreSaveSystem,
            Self::StoreSaveBackup { .. } => RuntimeOperation::StoreSaveBackup,
            Self::StoreSaveRecovery { .. } => RuntimeOperation::StoreSaveRecovery,
            Self::MidiListOutputsRequest => RuntimeOperation::MidiListOutputs,
            Self::MidiListInputsRequest => RuntimeOperation::MidiListInputs,
            Self::MidiSelectOutput { .. } | Self::MidiSelectInput { .. } | Self::MidiPanic => {
                RuntimeOperation::MidiStatus
            }
            Self::SampleListRequest { .. } => RuntimeOperation::SampleList,
            Self::AudioCommand { .. } => RuntimeOperation::AudioCommand,
            Self::RecordingStartAudio { .. }
            | Self::RecordingStartAudioOled { .. }
            | Self::RecordingStop => RuntimeOperation::Recording,
            Self::UpdateCheck | Self::UpdateApply | Self::Rollback => {
                RuntimeOperation::DeviceUpdate
            }
            Self::ApplyDeviceConfig { .. }
            | Self::UsbSdTransferStart
            | Self::UsbSdTransferStop
            | Self::MaintenanceHold { .. }
            | Self::BluetoothScan { .. }
            | Self::BluetoothDevice { .. }
            | Self::AudioOutputsRequest
            | Self::AudioSelectOutput { .. }
            | Self::Reboot
            | Self::Shutdown
            | Self::RestartApp => RuntimeOperation::RuntimeDispatch,
            Self::SystemInfoRequest => RuntimeOperation::SystemInfo,
            Self::SetupPortalOpen | Self::SetupPortalClose => RuntimeOperation::SetupPortal,
            Self::UserDataTransferOpen | Self::UserDataTransferClose => {
                RuntimeOperation::UserDataTransfer
            }
        }
    }

    pub fn failure_facts(&self, message: String) -> RuntimeErrorFacts {
        self.error_facts(RuntimeErrorCode::OperationFailed, message)
    }

    pub fn unsupported_facts(&self, message: String) -> RuntimeErrorFacts {
        self.error_facts(RuntimeErrorCode::Unsupported, message)
    }

    fn error_facts(&self, code: RuntimeErrorCode, message: String) -> RuntimeErrorFacts {
        RuntimeErrorFacts::new(self.error_domain(), code, self.operation(), Some(message))
            .with_preset_name(self.preset_name())
    }

    pub fn preset_name(&self) -> Option<String> {
        match self {
            Self::StoreSavePreset { name, .. }
            | Self::StoreRenamePreset { name, .. }
            | Self::StoreLoadPreset { name }
            | Self::StoreLoadSavedCopy { name }
            | Self::StoreDeletePreset { name } => Some(name.clone()),
            _ => None,
        }
    }

    pub fn error_domain(&self) -> RuntimeErrorDomain {
        match self {
            Self::MidiListOutputsRequest
            | Self::MidiListInputsRequest
            | Self::MidiSelectOutput { .. }
            | Self::MidiSelectInput { .. }
            | Self::MidiPanic => RuntimeErrorDomain::Midi,
            Self::SampleListRequest { .. } => RuntimeErrorDomain::Sample,
            Self::AudioCommand { .. }
            | Self::AudioOutputsRequest
            | Self::AudioSelectOutput { .. } => RuntimeErrorDomain::Audio,
            Self::RecordingStartAudio { .. }
            | Self::RecordingStartAudioOled { .. }
            | Self::RecordingStop => RuntimeErrorDomain::Recording,
            Self::StoreListPresets
            | Self::StoreListSavedCopies
            | Self::StoreLoadPreset { .. }
            | Self::StoreLoadSavedCopy { .. }
            | Self::StoreSavePreset { .. }
            | Self::StoreRenamePreset { .. }
            | Self::StoreDeletePreset { .. }
            | Self::StoreLoadDefault
            | Self::StoreSaveDefault { .. }
            | Self::StoreLoadSystem
            | Self::StoreResetSystem
            | Self::StoreSaveSystem { .. }
            | Self::StoreSaveBackup { .. }
            | Self::StoreSaveRecovery { .. } => RuntimeErrorDomain::Storage,
            Self::ApplyDeviceConfig { .. }
            | Self::UsbSdTransferStart
            | Self::UsbSdTransferStop
            | Self::MaintenanceHold { .. }
            | Self::BluetoothScan { .. }
            | Self::BluetoothDevice { .. }
            | Self::Reboot
            | Self::Shutdown
            | Self::RestartApp
            | Self::UpdateCheck
            | Self::UpdateApply
            | Self::Rollback
            | Self::SystemInfoRequest
            | Self::SetupPortalOpen
            | Self::SetupPortalClose
            | Self::UserDataTransferOpen
            | Self::UserDataTransferClose => RuntimeErrorDomain::Runtime,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuntimePlatformRequest {
    pub effect: RuntimePlatformEffect,
    #[serde(rename = "requestId")]
    pub request_id: String,
    #[serde(default)]
    pub revision: Option<u64>,
}

impl RuntimePlatformRequest {
    pub fn new(effect: RuntimePlatformEffect, request_id: String, revision: Option<u64>) -> Self {
        Self {
            effect,
            request_id,
            revision,
        }
    }

    pub fn operation(&self) -> RuntimeOperation {
        self.effect.operation()
    }

    pub fn error_domain(&self) -> RuntimeErrorDomain {
        self.effect.error_domain()
    }

    pub fn failure_facts(&self, message: String) -> RuntimeErrorFacts {
        self.identified_facts(RuntimeErrorCode::OperationFailed, message)
    }

    pub fn unsupported_facts(&self, message: String) -> RuntimeErrorFacts {
        self.identified_facts(RuntimeErrorCode::Unsupported, message)
    }

    /// A refusal before the request did anything, such as a busy or missing service.
    pub fn unavailable_facts(&self, message: String) -> RuntimeErrorFacts {
        self.identified_facts(RuntimeErrorCode::Unavailable, message)
    }

    pub fn failure_result(&self, message: String) -> RuntimeStoreResult {
        RuntimeStoreResult::RuntimeFailure {
            error: self.failure_facts(message),
        }
    }

    /// A patch refused by the System check before it was written.
    pub fn invalid_payload_result(&self, message: String) -> RuntimeStoreResult {
        RuntimeStoreResult::RuntimeFailure {
            error: self.identified_facts(RuntimeErrorCode::InvalidPayload, message),
        }
    }

    pub fn unsupported_result(&self, message: String) -> RuntimeStoreResult {
        RuntimeStoreResult::RuntimeFailure {
            error: self.unsupported_facts(message),
        }
    }

    /// The host's answer to this request carrying its id and revision; a store error becomes
    /// this request's failure.
    pub fn identified_answer(&self, result: RuntimeStoreResult) -> RuntimeStoreResult {
        let result = match result {
            RuntimeStoreResult::StoreError { message } => self.failure_result(message),
            result => result,
        };
        result.with_identity(self.request_id.clone(), self.revision)
    }

    fn identified_facts(&self, code: RuntimeErrorCode, message: String) -> RuntimeErrorFacts {
        self.effect
            .error_facts(code, message)
            .with_identity(Some(self.request_id.clone()), self.revision)
    }
}
