use playback_runtime::{
    NativeConfigSnapshot, NativeManualSaveRequest, NativeRunner, NativeStoreRequest,
    PlaybackRuntime, RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts, RuntimeOperation,
    RuntimeStoreResult,
};
use serde_json::Value;
use std::sync::{Arc, PoisonError};

mod completion;

pub(crate) use completion::finish_platform_result;

pub(crate) enum PlatformWorkItem {
    Legacy(super::PlatformJob),
    NativeDefault {
        request: NativeStoreRequest,
        snapshot: Box<NativeConfigSnapshot>,
        generation: u64,
    },
    NativePreset {
        write: NativePresetWrite,
        snapshot: Box<NativeConfigSnapshot>,
        generation: u64,
    },
    NativeAutosave {
        write: NativeAutosaveWrite,
    },
}

pub(crate) enum PlatformResult {
    Legacy(playback_runtime::HostMessage),
    NativeDefaultCompletion(NativeDefaultCompletion),
    NativePresetCompletion(NativePresetCompletion),
}

pub(crate) type NativeSaveError = (RuntimeErrorCode, String);

pub(super) fn save_error(message: String) -> NativeSaveError {
    (RuntimeErrorCode::OperationFailed, message)
}

pub(crate) struct NativeDefaultCompletion {
    pub(crate) request: NativeStoreRequest,
    pub(crate) is_auto: Option<bool>,
    /// The header of the patch that was written.
    pub(crate) saved: Result<Arc<Value>, NativeSaveError>,
}

#[derive(Clone)]
pub(crate) struct NativePresetWrite {
    pub(crate) request: NativeStoreRequest,
    pub(crate) manual: NativeManualSaveRequest,
}

pub(crate) struct NativeAutosaveWrite {
    pub(crate) default: Option<NativeStoreRequest>,
    pub(crate) backup: Option<NativeStoreRequest>,
    pub(crate) snapshot: Box<NativeConfigSnapshot>,
    pub(crate) generation: u64,
}

pub(crate) struct NativePresetCompletion {
    pub(crate) request: NativeStoreRequest,
    pub(crate) saved: Result<NativePresetSaved, NativeSaveError>,
}

pub(crate) struct NativePresetSaved {
    pub(crate) result: RuntimeStoreResult,
    pub(crate) names: Vec<String>,
}

impl super::PiPlatformService {
    pub(crate) fn enqueue_native_default(
        &self,
        request: NativeStoreRequest,
        snapshot: NativeConfigSnapshot,
    ) -> Result<(), String> {
        if self.store_write_barrier.is_blocked() {
            return Err("restore is awaiting restored-state acknowledgement".into());
        }
        let mut current = self
            .native_default_write
            .lock()
            .map_err(|_| "native default save state is unavailable".to_string())?;
        if current.is_some() {
            return Err("native default save is already pending".into());
        }
        *current = Some(request.clone());
        self.send_work(PlatformWorkItem::NativeDefault {
            request,
            snapshot: Box::new(snapshot),
            generation: self.store_write_barrier.current_generation(),
        })
        .inspect_err(|_| *current = None)
    }

    pub(crate) fn native_default_write(&self) -> Option<NativeStoreRequest> {
        self.native_default_write
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn enqueue_native_preset(
        &self,
        write: NativePresetWrite,
        snapshot: NativeConfigSnapshot,
    ) -> Result<(), String> {
        if self.store_write_barrier.is_blocked() {
            return Err("restore is awaiting restored-state acknowledgement".into());
        }
        let mut current = self
            .native_preset_write
            .lock()
            .map_err(|_| "native preset save state is unavailable".to_string())?;
        if current.is_some() {
            return Err("native preset save is already pending".into());
        }
        *current = Some(write.clone());
        self.send_work(PlatformWorkItem::NativePreset {
            write,
            snapshot: Box::new(snapshot),
            generation: self.store_write_barrier.current_generation(),
        })
        .inspect_err(|_| *current = None)
    }

    pub(crate) fn native_preset_write(&self) -> Option<NativePresetWrite> {
        self.native_preset_write
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether `request` was the pending preset save, which it no longer is.
    pub(crate) fn finish_native_preset_write(&self, request: &NativeStoreRequest) -> bool {
        self.native_preset_write
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take_if(|write| write.request == *request)
            .is_some()
    }

    /// Whether `request` was the pending default save, which it no longer is.
    pub(crate) fn finish_native_default_write(&self, request: &NativeStoreRequest) -> bool {
        self.native_default_write
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take_if(|pending| pending == request)
            .is_some()
    }
}

pub(crate) fn submit_manual_save(
    service: &super::PiPlatformService,
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    manual: NativeManualSaveRequest,
) -> Option<playback_runtime::HostMessage> {
    match manual {
        NativeManualSaveRequest::Default => {
            playback.forget_shown_save_failure(&RuntimeOperation::StoreSaveDefault);
            let snapshot = runner.capture_config_snapshot();
            let revision = snapshot.revision();
            let request =
                playback.next_native_store_request(RuntimeOperation::StoreSaveDefault, revision);
            submit_native_default(service, runner, request, snapshot)
        }
        manual @ NativeManualSaveRequest::Preset { .. } => {
            let snapshot = runner.capture_config_snapshot();
            let mut request = playback
                .next_native_store_request(RuntimeOperation::StoreSavePreset, snapshot.revision());
            if let NativeManualSaveRequest::Preset { name, .. } = &manual {
                request = request.with_preset_name(name.clone());
            }
            submit_native_preset(service, runner, request, snapshot, manual)
        }
    }
}

pub(crate) fn submit_native_preset(
    service: &super::PiPlatformService,
    runner: &mut NativeRunner,
    request: NativeStoreRequest,
    snapshot: NativeConfigSnapshot,
    manual: NativeManualSaveRequest,
) -> Option<playback_runtime::HostMessage> {
    if !runner.register_native_preset_write(
        request.request_id(),
        request.revision(),
        manual.clone(),
    ) {
        return Some(failure(
            &request,
            "native preset save registration failed".into(),
        ));
    }
    service
        .enqueue_native_preset(
            NativePresetWrite {
                request: request.clone(),
                manual,
            },
            snapshot,
        )
        .err()
        .map(|message| failure(&request, message))
}

pub(crate) fn submit_native_default(
    service: &super::PiPlatformService,
    runner: &mut NativeRunner,
    request: NativeStoreRequest,
    snapshot: NativeConfigSnapshot,
) -> Option<playback_runtime::HostMessage> {
    if !runner.register_native_default_write(request.request_id(), request.revision(), false) {
        return Some(failure(
            &request,
            "native default save registration failed".into(),
        ));
    }
    service
        .enqueue_native_default(request.clone(), snapshot)
        .err()
        .map(|message| failure(&request, message))
}

#[cfg(test)]
mod preset_tests;
#[cfg(test)]
mod tests;

pub(crate) fn failure(
    request: &NativeStoreRequest,
    message: String,
) -> playback_runtime::HostMessage {
    save_failure(request, RuntimeErrorCode::OperationFailed, message)
}

pub(super) fn save_failure(
    request: &NativeStoreRequest,
    code: RuntimeErrorCode,
    message: String,
) -> playback_runtime::HostMessage {
    playback_runtime::HostMessage::RuntimeResult {
        result: RuntimeStoreResult::RuntimeFailure {
            error: RuntimeErrorFacts::new(
                RuntimeErrorDomain::Storage,
                code,
                request.operation().clone(),
                Some(message),
            )
            .with_preset_name(request.preset_name().map(str::to_owned))
            .with_identity(Some(request.request_id().into()), Some(request.revision())),
        }
        .with_identity(request.request_id().into(), Some(request.revision())),
    }
}
