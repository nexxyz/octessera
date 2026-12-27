use super::{
    RuntimeBluetoothStatus, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts,
    RuntimeOperation, RuntimeSetupPortalPhase, RuntimeSetupPortalStatus, RuntimeSystemInfo,
    RuntimeSystemInfoError, RuntimeUserDataRestoreStatus, RuntimeUserDataTransferPhase,
    RuntimeUserDataTransferStatus,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[serde(deny_unknown_fields)]
pub enum RuntimeStoreResult {
    ListPresetsResult {
        names: Vec<String>,
    },
    LoadPresetResult {
        name: String,
        payload: Option<Value>,
    },
    /// Saved copies as (id, label); the id names the copy for `StoreLoadSavedCopy`.
    ListSavedCopiesResult {
        copies: Vec<(String, String)>,
    },
    LoadSavedCopyResult {
        name: String,
        payload: Option<Value>,
    },
    SavePresetResult {
        name: String,
        outcome: String,
    },
    RenamePresetResult {
        from: String,
        name: String,
    },
    DeletePresetResult {
        name: String,
        ok: bool,
    },
    LoadDefaultResult {
        payload: Option<Value>,
    },
    SaveDefaultResult {
        ok: bool,
        #[serde(default, rename = "isAuto")]
        is_auto: Option<bool>,
    },
    LoadSystemResult {
        payload: Option<Value>,
    },
    SaveSystemResult {
        ok: bool,
    },
    SaveBackupResult {
        ok: bool,
    },
    SaveRecoveryResult {
        ok: bool,
    },
    StoreError {
        message: String,
    },
    RuntimeFailure {
        error: RuntimeErrorFacts,
    },
    Identified {
        result: Box<RuntimeStoreResult>,
        #[serde(rename = "requestId")]
        request_id: String,
        #[serde(default)]
        revision: Option<u64>,
    },
    OperationSucceeded {
        operation: RuntimeOperation,
        #[serde(default, rename = "requestId")]
        request_id: Option<String>,
        #[serde(default)]
        revision: Option<u64>,
    },
    MidiListOutputsResult {
        outputs: Vec<MidiPort>,
    },
    MidiListInputsResult {
        inputs: Vec<MidiPort>,
    },
    MidiStatus {
        ok: bool,
        #[serde(default)]
        message: Option<String>,
        #[serde(default, rename = "selectedOutId")]
        selected_out_id: Option<String>,
        #[serde(default, rename = "selectedInId")]
        selected_in_id: Option<String>,
        /// The port the status answers for, picked or reconnected; none for a Panic.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<MidiPortDirection>,
        /// Whether the host answers a pick: a selection, or the gadget's one report after MIDI To
        /// switches to Computer; a reconnect does not.
        #[serde(
            default,
            rename = "answersPick",
            skip_serializing_if = "std::ops::Not::not"
        )]
        answers_pick: bool,
    },
    /// The desktop's audio outputs by name, the one picked and the one the sound plays on (`None`
    /// is the system default), and what to toast about it.
    AudioOutputStatus {
        outputs: Vec<String>,
        picked: Option<String>,
        playing: Option<String>,
        #[serde(default)]
        message: Option<String>,
    },
    SampleListResult {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        #[serde(rename = "sampleSlot")]
        sample_slot: usize,
        dir: String,
        entries: Vec<SampleEntry>,
    },
    SampleListError {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        #[serde(rename = "sampleSlot")]
        sample_slot: usize,
        dir: String,
        message: String,
    },
    SamplePreviewError {
        message: String,
    },
    /// The host handed a preview of `path` to the engine; it sounds for `duration_ms`.
    SamplePreviewStarted {
        path: String,
        #[serde(rename = "durationMs")]
        duration_ms: u64,
    },
    /// Sample paths that did not load: into `instrument_slot`, or anywhere in the patch when the
    /// whole patch was resolved.
    SamplesMissing {
        #[serde(default, rename = "instrumentSlot")]
        instrument_slot: Option<usize>,
        paths: Vec<String>,
    },
    /// Sample paths that loaded into `instrument_slot`'s sample slots.
    SamplesLoaded {
        #[serde(rename = "instrumentSlot")]
        instrument_slot: usize,
        paths: Vec<String>,
    },
    /// An OLED board SD card (SD2) was mounted.
    SdCardMounted,
    /// The pre-mount check of the OLED board SD card (SD2) repaired it.
    SdCardRepaired,
    /// CPU Guard cut voices for an underrun or a missed render block.
    AudioOverload,
    DeviceUpdateStatus {
        ok: bool,
        message: String,
    },
    DeviceConfigStatus {
        ok: bool,
        message: String,
    },
    RecordingStatus {
        #[serde(default)]
        ok: bool,
        #[serde(default)]
        message: String,
        /// Whether a System recording is still running after this status.
        #[serde(default)]
        active: bool,
    },
    SystemInfoResult {
        info: RuntimeSystemInfo,
    },
    SystemInfoError {
        error: RuntimeSystemInfoError,
    },
    SetupPortalStatus {
        #[serde(flatten)]
        status: RuntimeSetupPortalStatus,
    },
    UserDataRestoreStatus {
        #[serde(flatten)]
        status: RuntimeUserDataRestoreStatus,
    },
    UserDataTransferStatus {
        #[serde(flatten)]
        status: RuntimeUserDataTransferStatus,
    },
    UserDataExportStatus {
        message: String,
    },
    UsbSdTransferStatus {
        message: String,
    },
    BluetoothStatus {
        status: RuntimeBluetoothStatus,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MidiPortDirection {
    Out,
    In,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiPort {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleEntry {
    pub name: String,
    pub path: String,
    #[serde(rename = "isDir")]
    pub is_dir: bool,
}

impl RuntimeStoreResult {
    pub fn with_identity(self, request_id: String, revision: Option<u64>) -> Self {
        Self::Identified {
            result: Box::new(self),
            request_id,
            revision,
        }
    }

    pub fn with_optional_identity(self, request_id: Option<String>, revision: Option<u64>) -> Self {
        match request_id {
            Some(request_id) => self.with_identity(request_id, revision),
            None => self,
        }
    }

    pub fn operation(&self) -> RuntimeOperation {
        match self {
            Self::ListPresetsResult { .. } => RuntimeOperation::StoreListPresets,
            Self::ListSavedCopiesResult { .. } => RuntimeOperation::StoreListSavedCopies,
            Self::LoadPresetResult { .. } | Self::LoadSavedCopyResult { .. } => {
                RuntimeOperation::StoreLoadPreset
            }
            Self::SavePresetResult { .. } | Self::RenamePresetResult { .. } => {
                RuntimeOperation::StoreSavePreset
            }
            Self::DeletePresetResult { .. } => RuntimeOperation::StoreDeletePreset,
            Self::LoadDefaultResult { .. } => RuntimeOperation::StoreLoadDefault,
            Self::SaveDefaultResult { .. } => RuntimeOperation::StoreSaveDefault,
            Self::LoadSystemResult { .. } => RuntimeOperation::StoreLoadSystem,
            Self::SaveSystemResult { .. } => RuntimeOperation::StoreSaveSystem,
            Self::SaveBackupResult { .. } => RuntimeOperation::StoreSaveBackup,
            Self::SaveRecoveryResult { .. } => RuntimeOperation::StoreSaveRecovery,
            Self::StoreError { .. } => RuntimeOperation::Store,
            Self::RuntimeFailure { error } => error.operation.clone(),
            Self::Identified { result, .. } => result.operation(),
            Self::OperationSucceeded { operation, .. } => operation.clone(),
            Self::MidiListOutputsResult { .. } => RuntimeOperation::MidiListOutputs,
            Self::MidiListInputsResult { .. } => RuntimeOperation::MidiListInputs,
            Self::MidiStatus { .. } => RuntimeOperation::MidiStatus,
            Self::SampleListResult { .. } | Self::SampleListError { .. } => {
                RuntimeOperation::SampleList
            }
            Self::SamplePreviewError { .. } | Self::SamplePreviewStarted { .. } => {
                RuntimeOperation::SamplePreview
            }
            Self::SamplesMissing { .. }
            | Self::SamplesLoaded { .. }
            | Self::SdCardMounted
            | Self::SdCardRepaired
            | Self::AudioOverload => RuntimeOperation::AudioCommand,
            Self::DeviceUpdateStatus { .. } => RuntimeOperation::DeviceUpdate,
            Self::RecordingStatus { .. } => RuntimeOperation::Recording,
            Self::SystemInfoResult { .. } | Self::SystemInfoError { .. } => {
                RuntimeOperation::SystemInfo
            }
            Self::SetupPortalStatus { .. } => RuntimeOperation::SetupPortal,
            Self::UserDataRestoreStatus { .. } => RuntimeOperation::Persistence,
            Self::UserDataTransferStatus { .. } | Self::UserDataExportStatus { .. } => {
                RuntimeOperation::UserDataTransfer
            }
            Self::UsbSdTransferStatus { .. }
            | Self::BluetoothStatus { .. }
            | Self::AudioOutputStatus { .. }
            | Self::DeviceConfigStatus { .. } => RuntimeOperation::RuntimeDispatch,
        }
    }

    /// A status that reports a failure by its own toast: it is no error to latch, and no success
    /// to clear errors with.
    pub fn is_failed_status(&self) -> bool {
        match self {
            Self::Identified { result, .. } => result.is_failed_status(),
            _ => matches!(
                self,
                Self::DeviceUpdateStatus { ok: false, .. }
                    | Self::DeviceConfigStatus { ok: false, .. }
                    | Self::RecordingStatus { ok: false, .. }
            ),
        }
    }

    pub fn error_facts(&self) -> Option<RuntimeErrorFacts> {
        let (domain, message) = match self {
            Self::RuntimeFailure { error } => return Some(error.clone()),
            Self::Identified {
                result,
                request_id,
                revision,
            } => {
                return result
                    .error_facts()
                    .map(|facts| facts.with_identity(Some(request_id.clone()), *revision))
            }
            Self::StoreError { message } => (RuntimeErrorDomain::Storage, message.clone()),
            Self::SaveDefaultResult { ok: false, .. }
            | Self::SaveSystemResult { ok: false }
            | Self::SaveBackupResult { ok: false }
            | Self::SaveRecoveryResult { ok: false } => {
                (RuntimeErrorDomain::Storage, "operation failed".into())
            }
            Self::MidiStatus {
                ok: false, message, ..
            } => (
                RuntimeErrorDomain::Midi,
                message
                    .clone()
                    .unwrap_or_else(|| "MIDI operation failed".into()),
            ),
            Self::SampleListError { message, .. } => (RuntimeErrorDomain::Sample, message.clone()),
            Self::SamplePreviewError { message } => (RuntimeErrorDomain::Sample, message.clone()),
            Self::SystemInfoError { error } => {
                return Some(RuntimeErrorFacts::new(
                    RuntimeErrorDomain::Runtime,
                    error.code.clone(),
                    RuntimeOperation::SystemInfo,
                    Some(error.message.clone()),
                ));
            }
            Self::SetupPortalStatus { status } => {
                let code = match status.phase {
                    RuntimeSetupPortalPhase::Failed => status
                        .error_code
                        .clone()
                        .map(Into::into)
                        .unwrap_or(RuntimeErrorCode::OperationFailed),
                    RuntimeSetupPortalPhase::TimedOut => status
                        .error_code
                        .clone()
                        .map(Into::into)
                        .unwrap_or(RuntimeErrorCode::Unavailable),
                    RuntimeSetupPortalPhase::Unsupported => status
                        .error_code
                        .clone()
                        .map(Into::into)
                        .unwrap_or(RuntimeErrorCode::Unsupported),
                    RuntimeSetupPortalPhase::Starting
                    | RuntimeSetupPortalPhase::PortalReady
                    | RuntimeSetupPortalPhase::Finalizing
                    | RuntimeSetupPortalPhase::Succeeded
                    | RuntimeSetupPortalPhase::Stopped => return None,
                };
                return Some(RuntimeErrorFacts::new(
                    RuntimeErrorDomain::Runtime,
                    code,
                    RuntimeOperation::SetupPortal,
                    None,
                ));
            }
            Self::UserDataRestoreStatus { .. } => return None,
            Self::UserDataTransferStatus { status } => {
                if status.phase != RuntimeUserDataTransferPhase::Unsupported {
                    return None;
                }
                return Some(RuntimeErrorFacts::new(
                    RuntimeErrorDomain::Runtime,
                    RuntimeErrorCode::Unsupported,
                    RuntimeOperation::UserDataTransfer,
                    None,
                ));
            }
            Self::ListPresetsResult { .. }
            | Self::LoadPresetResult { .. }
            | Self::ListSavedCopiesResult { .. }
            | Self::LoadSavedCopyResult { .. }
            | Self::SavePresetResult { .. }
            | Self::RenamePresetResult { .. }
            | Self::DeletePresetResult { .. }
            | Self::LoadDefaultResult { .. }
            | Self::SaveDefaultResult { .. }
            | Self::LoadSystemResult { .. }
            | Self::SaveSystemResult { .. }
            | Self::SaveBackupResult { .. }
            | Self::SaveRecoveryResult { .. }
            | Self::OperationSucceeded { .. }
            | Self::MidiListOutputsResult { .. }
            | Self::MidiListInputsResult { .. }
            | Self::MidiStatus { .. }
            | Self::SampleListResult { .. }
            | Self::SamplePreviewStarted { .. }
            | Self::SamplesMissing { .. }
            | Self::SamplesLoaded { .. }
            | Self::SdCardMounted
            | Self::SdCardRepaired
            | Self::AudioOverload
            | Self::DeviceUpdateStatus { .. }
            | Self::DeviceConfigStatus { .. }
            | Self::RecordingStatus { .. }
            | Self::SystemInfoResult { .. }
            | Self::UserDataExportStatus { .. }
            | Self::UsbSdTransferStatus { .. }
            | Self::BluetoothStatus { .. }
            | Self::AudioOutputStatus { .. } => return None,
        };
        Some(RuntimeErrorFacts::new(
            domain,
            RuntimeErrorCode::OperationFailed,
            self.operation(),
            Some(message),
        ))
    }

    pub fn success_identity(&self) -> Option<(RuntimeOperation, Option<String>, Option<u64>)> {
        match self {
            Self::Identified {
                result,
                request_id,
                revision,
            } if result.error_facts().is_none() => {
                Some((result.operation(), Some(request_id.clone()), *revision))
            }
            Self::OperationSucceeded {
                operation,
                request_id,
                revision,
            } => Some((operation.clone(), request_id.clone(), *revision)),
            _ => None,
        }
    }
}
