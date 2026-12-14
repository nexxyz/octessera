use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeErrorDomain {
    Runtime,
    Storage,
    Midi,
    Sample,
    Audio,
    Serialization,
    Recording,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeErrorCode {
    OperationFailed,
    Unavailable,
    InvalidPayload,
    NotFound,
    Unsupported,
    SerializationFailed,
    AudioThreadFailed,
}

const SAMPLE_NOT_FOUND: &str = "sample not found: ";
const SAMPLE_DECODE_FAILED: &str = "sample decode failed: ";
const SAMPLE_TOO_LONG: &str = "sample too long: ";

/// A sample a host could not load: its path did not resolve, the file would not decode, or it
/// is longer than the decoder takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SampleLoadError {
    Unresolved(String),
    Undecodable(String),
    TooLong(String),
}

impl SampleLoadError {
    pub fn code(&self) -> RuntimeErrorCode {
        match self {
            Self::Unresolved(_) => RuntimeErrorCode::NotFound,
            Self::Undecodable(_) => RuntimeErrorCode::OperationFailed,
            Self::TooLong(_) => RuntimeErrorCode::Unsupported,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Unresolved(path) => format!("{SAMPLE_NOT_FOUND}{path}"),
            Self::Undecodable(path) => format!("{SAMPLE_DECODE_FAILED}{path}"),
            Self::TooLong(path) => format!("{SAMPLE_TOO_LONG}{path}"),
        }
    }

    pub fn path_in_message(message: &str) -> Option<&str> {
        message
            .strip_prefix(SAMPLE_NOT_FOUND)
            .or_else(|| message.strip_prefix(SAMPLE_DECODE_FAILED))
            .or_else(|| message.strip_prefix(SAMPLE_TOO_LONG))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeOperation {
    RuntimeDispatch,
    DeviceInput,
    Transport,
    MusicalEvent,
    MidiEvent,
    MidiMessage,
    AudioCommand,
    AudioThread,
    Snapshot,
    TransportStop,
    Store,
    StoreListPresets,
    StoreListSavedCopies,
    StoreLoadPreset,
    StoreSavePreset,
    StoreDeletePreset,
    StoreLoadDefault,
    StoreSaveDefault,
    StoreLoadSystem,
    StoreSaveSystem,
    StoreSaveBackup,
    StoreSaveRecovery,
    RuntimeEmission,
    Persistence,
    MidiListOutputs,
    MidiListInputs,
    MidiStatus,
    SampleList,
    SamplePreview,
    DeviceUpdate,
    Recording,
    SystemInfo,
    SetupPortal,
    UserDataTransfer,
}

impl RuntimeOperation {
    /// Saves the runtime retries on its own while the patch or settings stay unsaved, so a
    /// failure of one is shown once rather than on every retry.
    pub fn is_retried_save(&self) -> bool {
        matches!(
            self,
            Self::StoreSaveDefault
                | Self::StoreSaveBackup
                | Self::StoreSaveRecovery
                | Self::StoreSaveSystem
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeRecovery {
    Retry,
    RetainLastGood,
    StopAndSilence,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeErrorMetadata {
    pub domain: RuntimeErrorDomain,
    pub code: RuntimeErrorCode,
    pub operation: RuntimeOperation,
    pub recovery: RuntimeRecovery,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "requestId")]
    pub request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "presetName"
    )]
    pub preset_name: Option<String>,
}

impl RuntimeErrorMetadata {
    pub fn new(
        domain: RuntimeErrorDomain,
        code: RuntimeErrorCode,
        operation: RuntimeOperation,
        recovery: RuntimeRecovery,
        message: Option<String>,
    ) -> Self {
        Self {
            domain,
            code,
            operation,
            recovery,
            request_id: None,
            revision: None,
            message,
            preset_name: None,
        }
    }

    pub fn operation_failed(
        domain: RuntimeErrorDomain,
        operation: RuntimeOperation,
        recovery: RuntimeRecovery,
        message: String,
    ) -> Self {
        Self::new(
            domain,
            RuntimeErrorCode::OperationFailed,
            operation,
            recovery,
            Some(message),
        )
    }

    pub fn log_line(&self) -> String {
        format!(
            "runtime error: domain={} code={} operation={} message={}",
            enum_text(&self.domain),
            enum_text(&self.code),
            enum_text(&self.operation),
            self.message.as_deref().unwrap_or("-"),
        )
    }

    pub fn with_identity(mut self, request_id: Option<String>, revision: Option<u64>) -> Self {
        self.request_id = request_id;
        self.revision = revision;
        self
    }

    pub fn with_context(
        mut self,
        domain: RuntimeErrorDomain,
        operation: RuntimeOperation,
        recovery: RuntimeRecovery,
        request_id: Option<String>,
        revision: Option<u64>,
    ) -> Self {
        self.domain = domain;
        self.operation = operation;
        self.recovery = recovery;
        if request_id.is_some() {
            self.request_id = request_id;
        }
        if revision.is_some() {
            self.revision = revision;
        }
        self
    }
}

pub(crate) const MIDI_INPUTS_ERROR_TITLE: &str = "MIDI INPUTS";
pub(crate) const MIDI_INPUTS_ERROR_LINE: &str = "MIDI unavailable";

pub(crate) fn enum_text<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .expect("runtime error enum serialization")
        .as_str()
        .expect("runtime error enum string")
        .to_owned()
}

pub(crate) fn is_midi_input_list_failure(
    domain: &RuntimeErrorDomain,
    code: &RuntimeErrorCode,
    operation: &RuntimeOperation,
) -> bool {
    *domain == RuntimeErrorDomain::Midi
        && *code == RuntimeErrorCode::OperationFailed
        && *operation == RuntimeOperation::MidiListInputs
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeErrorFacts {
    pub domain: RuntimeErrorDomain,
    pub code: RuntimeErrorCode,
    pub operation: RuntimeOperation,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "requestId")]
    pub request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "presetName"
    )]
    pub preset_name: Option<String>,
}

impl RuntimeErrorFacts {
    pub fn new(
        domain: RuntimeErrorDomain,
        code: RuntimeErrorCode,
        operation: RuntimeOperation,
        message: Option<String>,
    ) -> Self {
        Self {
            domain,
            code,
            operation,
            request_id: None,
            revision: None,
            message,
            preset_name: None,
        }
    }

    /// Journals an error the runner creates itself; errors latched by the runtime are journaled there.
    pub fn logged(self) -> Self {
        eprintln!(
            "runtime error: domain={} code={} operation={} message={}",
            enum_text(&self.domain),
            enum_text(&self.code),
            enum_text(&self.operation),
            self.message.as_deref().unwrap_or("-"),
        );
        self
    }

    pub fn with_identity(mut self, request_id: Option<String>, revision: Option<u64>) -> Self {
        self.request_id = request_id;
        self.revision = revision;
        self
    }

    pub fn with_context(
        mut self,
        domain: RuntimeErrorDomain,
        operation: RuntimeOperation,
        request_id: Option<String>,
        revision: Option<u64>,
    ) -> Self {
        self.domain = domain;
        self.operation = operation;
        if request_id.is_some() {
            self.request_id = request_id;
        }
        if revision.is_some() {
            self.revision = revision;
        }
        self
    }

    /// The preset a failed save, load or delete was about, so the error screen can name it.
    pub fn with_preset_name(mut self, preset_name: Option<String>) -> Self {
        self.preset_name = preset_name;
        self
    }

    pub fn into_metadata(self, recovery: RuntimeRecovery) -> RuntimeErrorMetadata {
        RuntimeErrorMetadata {
            domain: self.domain,
            code: self.code,
            operation: self.operation,
            recovery,
            request_id: self.request_id,
            revision: self.revision,
            message: self.message,
            preset_name: self.preset_name,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeAdapterError {
    pub facts: RuntimeErrorFacts,
}

impl RuntimeAdapterError {
    pub fn operation_failed(message: String) -> Self {
        Self {
            facts: RuntimeErrorFacts::new(
                RuntimeErrorDomain::Runtime,
                RuntimeErrorCode::OperationFailed,
                RuntimeOperation::RuntimeDispatch,
                Some(message),
            ),
        }
    }

    pub fn from_facts(facts: RuntimeErrorFacts) -> Self {
        Self { facts }
    }

    /// A full audio queue fails only this send; the audio thread is still running.
    pub fn audio_queue_full(operation: RuntimeOperation, message: String) -> Self {
        Self::audio_queue(RuntimeErrorCode::OperationFailed, operation, message)
    }

    /// A disconnected audio queue means the audio thread stopped.
    pub fn audio_thread_stopped(operation: RuntimeOperation, message: String) -> Self {
        Self::audio_queue(RuntimeErrorCode::AudioThreadFailed, operation, message)
    }

    pub fn audio_preparation_queue_full(what: &str) -> Self {
        Self::audio_queue_full(
            RuntimeOperation::AudioCommand,
            format!("{what} preparation queue is full"),
        )
    }

    pub fn audio_preparation_queue_disconnected(what: &str) -> Self {
        Self::audio_thread_stopped(
            RuntimeOperation::AudioCommand,
            format!("{what} preparation queue disconnected"),
        )
    }

    fn audio_queue(code: RuntimeErrorCode, operation: RuntimeOperation, message: String) -> Self {
        Self::from_facts(RuntimeErrorFacts::new(
            RuntimeErrorDomain::Audio,
            code,
            operation,
            Some(message),
        ))
    }

    pub fn into_metadata(
        self,
        domain: RuntimeErrorDomain,
        operation: RuntimeOperation,
        recovery: RuntimeRecovery,
        request_id: Option<String>,
        revision: Option<u64>,
    ) -> RuntimeErrorMetadata {
        self.facts
            .with_context(domain, operation, request_id, revision)
            .into_metadata(recovery)
    }
}

impl Display for RuntimeAdapterError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(
            self.facts
                .message
                .as_deref()
                .unwrap_or("runtime adapter failure"),
        )
    }
}

impl std::error::Error for RuntimeAdapterError {}

impl From<String> for RuntimeAdapterError {
    fn from(message: String) -> Self {
        Self::operation_failed(message)
    }
}

impl From<&str> for RuntimeAdapterError {
    fn from(message: &str) -> Self {
        Self::operation_failed(message.into())
    }
}

impl From<RuntimeAdapterError> for String {
    fn from(error: RuntimeAdapterError) -> Self {
        error.to_string()
    }
}
