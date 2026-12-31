use super::{
    save_error, save_failure, NativeDefaultCompletion, NativePresetCompletion, NativePresetSaved,
    NativeSaveError, PlatformResult,
};
use playback_runtime::{HostMessage, NativeRunner, NativeStoreRequest, RuntimeStoreResult};

/// The message for the runtime, none for a save that is no longer the pending one.
pub(crate) fn finish_platform_result(
    service: &super::super::PiPlatformService,
    runner: &mut NativeRunner,
    result: PlatformResult,
) -> Option<HostMessage> {
    match result {
        PlatformResult::Legacy(message) => Some(message),
        PlatformResult::NativeDefaultCompletion(completion) => {
            let NativeDefaultCompletion {
                request,
                is_auto,
                saved,
            } = completion;
            if !service.finish_native_default_write(&request) {
                return None;
            }
            let (request_id, revision) = (request.request_id(), request.revision());
            let attached = saved.and_then(|header| {
                runner
                    .attach_native_default_write_payload(request_id, revision, header)
                    .then_some(RuntimeStoreResult::SaveDefaultResult { ok: true, is_auto })
                    .ok_or_else(|| {
                        save_error(
                            "native default result no longer matches the pending save".into(),
                        )
                    })
            });
            Some(finished(&request, attached))
        }
        PlatformResult::NativePresetCompletion(NativePresetCompletion { request, saved }) => {
            if !service.finish_native_preset_write(&request) {
                return None;
            }
            let (request_id, revision) = (request.request_id(), request.revision());
            let attached = saved.and_then(|NativePresetSaved { result, names }| {
                runner
                    .attach_native_preset_catalog(request_id, revision, names)
                    .then_some(result)
                    .ok_or_else(|| {
                        save_error(
                            "native preset result does not match its pending save or catalog"
                                .into(),
                        )
                    })
            });
            Some(finished(&request, attached))
        }
    }
}

fn finished(
    request: &NativeStoreRequest,
    saved: Result<RuntimeStoreResult, NativeSaveError>,
) -> HostMessage {
    match saved {
        Ok(result) => HostMessage::RuntimeResult {
            result: result.with_identity(request.request_id().into(), Some(request.revision())),
        },
        Err((code, message)) => save_failure(request, code, message),
    }
}
