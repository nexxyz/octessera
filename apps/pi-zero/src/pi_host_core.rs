use crate::bluetooth::BluetoothHandle;
use crate::keyboard_capture::KeyboardCaptureControl;
use crate::midi_host::MidiHost;
use crate::platform_service::{
    enqueue_job, PendingPiPersistence, PiPlatformService, PlatformJobKind,
};
use playback_runtime::{
    HostMessage, NativeHdmiMode, NativeRunner, PlaybackRuntime, RuntimeAdapterError,
    RuntimePlatformEffect, RuntimePlatformRequest, RuntimeStoreResult,
};
use serde_json::Value;
use std::time::Instant;

const RECOVERY_SAVE_MISSING: &str = "recovery save did not complete";

pub(crate) struct PiHostCore {
    pub(crate) platform_service: PiPlatformService,
    pub(crate) pending_default_save: PendingPiPersistence,
    pub(crate) midi: MidiHost,
    pub(crate) recovery_save_status: Option<Result<(), String>>,
    keyboard_control: Option<KeyboardCaptureControl>,
    bluetooth: Option<BluetoothHandle>,
    bluetooth_enabled: Option<bool>,
    wifi_enabled: Option<bool>,
    wifi_switch: bool,
}

impl PiHostCore {
    pub(crate) fn new(platform_service: PiPlatformService, midi: MidiHost) -> Self {
        Self {
            platform_service,
            pending_default_save: PendingPiPersistence::default(),
            midi,
            recovery_save_status: None,
            keyboard_control: None,
            bluetooth: None,
            bluetooth_enabled: None,
            wifi_enabled: None,
            wifi_switch: false,
        }
    }

    pub(crate) fn attach_system_services(&mut self) {
        self.bluetooth = BluetoothHandle::spawn_system();
        self.wifi_switch = true;
    }

    pub(crate) fn set_keyboard_capture_control(&mut self, control: KeyboardCaptureControl) {
        control.observe_bluetooth(self.bluetooth_enabled.unwrap_or(false));
        self.keyboard_control = Some(control);
    }

    pub(crate) fn observe_usb_host_role(&self, host: bool) {
        if let Some(control) = &self.keyboard_control {
            control.observe_usb_host(host);
        }
    }

    pub(crate) fn observe_keyboard_capture_snapshot(&self, snapshot: &Value) {
        if let Some(control) = &self.keyboard_control {
            control.observe_snapshot(snapshot);
        }
    }

    /// Follows the System setting; only a change reaches the worker and keyboard capture.
    pub(crate) fn observe_bluetooth_enabled(&mut self, enabled: bool) {
        if self.bluetooth_enabled.replace(enabled) == Some(enabled) {
            return;
        }
        if let Some(control) = &self.keyboard_control {
            control.observe_bluetooth(enabled);
        }
        if let Some(bluetooth) = &self.bluetooth {
            bluetooth.set_enabled(enabled);
        }
    }

    /// Mirrors the System Wi-Fi setting into the board switch file once per change, including
    /// the first observation after startup so the file always matches the saved setting.
    pub(crate) fn observe_wifi_enabled(&mut self, enabled: bool) {
        if self.wifi_enabled.replace(enabled) == Some(enabled) || !self.wifi_switch {
            return;
        }
        if let Err(error) = crate::show_hold::set_wifi_enabled(enabled) {
            eprintln!("Wi-Fi switch unavailable: {error}");
        }
    }

    pub(crate) fn observe_keyboard_capture_mode(&self, mode: NativeHdmiMode) {
        if let Some(control) = &self.keyboard_control {
            control.observe_hdmi_mode(mode);
        }
    }

    pub(crate) fn handle_transfer_input(&self, message: &HostMessage) -> bool {
        if let HostMessage::DeviceInput { input, .. } = message {
            return self.platform_service.handle_transfer_input(input);
        }
        true
    }

    pub(crate) fn observe_transport_playing(&self, playing: bool) {
        self.platform_service.observe_transport_playing(playing);
    }

    pub(crate) fn playback_hold_flag(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        self.platform_service.playback_hold_flag()
    }

    pub(crate) fn transport_stop_requested(
        &self,
    ) -> Option<crate::user_data_transfer::TransportStop> {
        self.platform_service.transport_stop_requested()
    }

    pub(crate) fn transport_stopped(&self, served: crate::user_data_transfer::TransportStop) {
        self.platform_service.transport_stopped(served);
    }

    pub(crate) fn take_transfer_status(&mut self) -> Option<HostMessage> {
        self.pending_default_save.cancel_if_invalid(
            self.platform_service.store_write_generation(),
            self.platform_service.store_writes_blocked(),
        );
        self.platform_service.take_transfer_status()
    }

    pub(crate) fn finished_platform_results(
        &mut self,
        runner: &mut NativeRunner,
        max_results: usize,
    ) -> Vec<HostMessage> {
        let bluetooth = self
            .bluetooth
            .iter()
            .flat_map(BluetoothHandle::drain_status);
        self.platform_service
            .drain_platform_results(max_results)
            .into_iter()
            .filter_map(|result| {
                crate::platform_service::platform_native_persistence::finish_platform_result(
                    &self.platform_service,
                    runner,
                    result,
                )
            })
            .chain(bluetooth)
            .chain(self.midi.drain_results())
            .collect()
    }

    pub(crate) fn take_manual_save(
        &mut self,
        playback: &mut PlaybackRuntime,
        runner: &mut NativeRunner,
    ) -> Option<HostMessage> {
        crate::platform_service::platform_native_autosave::take_manual_save(
            &mut self.pending_default_save,
            &self.platform_service,
            playback,
            runner,
        )
    }

    pub(crate) fn flush_native_persistence_at(
        &mut self,
        playback: &mut PlaybackRuntime,
        runner: &mut NativeRunner,
        now: Instant,
        skip_coalescing: bool,
    ) -> Vec<HostMessage> {
        crate::platform_service::platform_native_autosave::flush_due_native_persistence(
            &mut self.pending_default_save,
            &self.platform_service,
            playback,
            runner,
            now,
            skip_coalescing,
        )
    }

    pub(crate) fn recovery_save_ready(&self) -> Result<(), String> {
        self.recovery_save_status
            .as_ref()
            .cloned()
            .unwrap_or_else(|| Err(RECOVERY_SAVE_MISSING.into()))
    }

    pub(crate) fn take_recovery_save_status(&mut self) -> Result<(), String> {
        self.recovery_save_status
            .take()
            .unwrap_or_else(|| Err(RECOVERY_SAVE_MISSING.into()))
    }

    pub(crate) fn send_midi(
        &mut self,
        bytes: &[u8],
        at: Option<Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.midi
            .send(at, bytes)
            .map_err(RuntimeAdapterError::operation_failed)
    }

    pub(crate) fn flush_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        self.midi
            .flush()
            .map_err(RuntimeAdapterError::operation_failed)
    }

    pub(crate) fn panic_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        self.midi
            .panic()
            .map_err(RuntimeAdapterError::operation_failed)
    }

    pub(crate) fn midi_panic_status(&mut self) -> RuntimeStoreResult {
        let result = self.midi.panic();
        RuntimeStoreResult::MidiStatus {
            ok: result.is_ok(),
            message: Some(result.err().unwrap_or_else(|| "Panic sent".into())),
            selected_out_id: self.midi.selected_output_id(),
            selected_in_id: self.midi.selected_input_id(),
            port: None,
            answers_pick: false,
        }
    }

    pub(crate) fn handle_store_effect(
        &mut self,
        request: &RuntimePlatformRequest,
    ) -> Option<Vec<HostMessage>> {
        if self
            .bluetooth
            .as_ref()
            .is_some_and(|bluetooth| bluetooth.handle_effect(&request.effect))
        {
            return Some(Vec::new());
        }
        let result = match &request.effect {
            RuntimePlatformEffect::StoreLoadDefault => {
                if self.pending_default_save.has_default_pending()
                    && !self.platform_service.store_writes_blocked()
                {
                    request.failure_result("Save pending, try again".into())
                } else {
                    store_result(
                        request,
                        self.platform_service.load_default_now(),
                        |payload| RuntimeStoreResult::LoadDefaultResult { payload },
                    )
                }
            }
            RuntimePlatformEffect::StoreLoadPreset { name } => {
                if self.pending_default_save.has_default_pending() {
                    request.failure_result("Save pending, try again".into())
                } else {
                    store_result(
                        request,
                        self.platform_service.load_preset_now(name),
                        |payload| RuntimeStoreResult::LoadPresetResult {
                            payload,
                            name: name.clone(),
                        },
                    )
                }
            }
            RuntimePlatformEffect::StoreListSavedCopies => store_result(
                request,
                self.platform_service.list_saved_copies_now(),
                |copies| RuntimeStoreResult::ListSavedCopiesResult { copies },
            ),
            RuntimePlatformEffect::StoreLoadSavedCopy { name } => {
                if self.pending_default_save.has_default_pending() {
                    request.failure_result("Save pending, try again".into())
                } else {
                    store_result(
                        request,
                        self.platform_service.load_saved_copy_now(name),
                        |payload| RuntimeStoreResult::LoadSavedCopyResult {
                            payload,
                            name: name.clone(),
                        },
                    )
                }
            }
            RuntimePlatformEffect::StoreLoadSystem => store_result(
                request,
                self.platform_service.load_system_now(),
                |payload| RuntimeStoreResult::LoadSystemResult { payload },
            ),
            RuntimePlatformEffect::StoreResetSystem => store_result(
                request,
                self.platform_service
                    .reset_system_now()
                    .map_err(|error| format!("System reset failed: {error}")),
                |system| RuntimeStoreResult::LoadSystemResult {
                    payload: Some(system),
                },
            ),
            RuntimePlatformEffect::StoreSaveSystem { payload } => {
                return Some(enqueue_job(
                    &self.platform_service,
                    request,
                    PlatformJobKind::SaveSystem {
                        payload: payload.clone(),
                    },
                    "Save system".into(),
                ));
            }
            RuntimePlatformEffect::StoreSaveDefault { payload, .. } => {
                if self.platform_service.store_writes_blocked() {
                    return Some(vec![failure_message(
                        request,
                        "Save default blocked while restore awaits restored-state acknowledgement"
                            .into(),
                    )]);
                }
                self.pending_default_save.cancel();
                return Some(enqueue_job(
                    &self.platform_service,
                    request,
                    PlatformJobKind::SaveDefault {
                        payload: payload.clone(),
                        is_auto: None,
                    },
                    "Save default".into(),
                ));
            }
            RuntimePlatformEffect::StoreSaveRecovery { payload } => {
                let result = self
                    .platform_service
                    .save_recovery_now(payload)
                    .map_err(|error| format!("Save recovery failed: {error}"));
                self.recovery_save_status = Some(result.clone());
                match result {
                    Ok(()) => RuntimeStoreResult::SaveRecoveryResult { ok: true },
                    Err(error) => {
                        eprintln!("recovery save failed: {error}");
                        return Some(vec![failure_message(request, error)]);
                    }
                }
            }
            RuntimePlatformEffect::MaintenanceHold { active } => {
                if let Err(error) = crate::show_hold::set_hold(*active) {
                    return Some(vec![failure_message(
                        request,
                        format!("Live Show Mode unavailable: {error}"),
                    )]);
                }
                RuntimeStoreResult::OperationSucceeded {
                    operation: request.effect.operation(),
                    request_id: Some(request.request_id.clone()),
                    revision: request.revision,
                }
            }
            RuntimePlatformEffect::UsbSdTransferStop => {
                return Some(enqueue_job(
                    &self.platform_service,
                    request,
                    PlatformJobKind::UsbSdTransferStop,
                    "USB SD2 transfer stop".into(),
                ));
            }
            _ => return None,
        };
        Some(vec![HostMessage::RuntimeResult { result }])
    }
}

pub(crate) fn shutdown_pending_messages(request: &RuntimePlatformRequest) -> Vec<HostMessage> {
    match &request.effect {
        RuntimePlatformEffect::Reboot
        | RuntimePlatformEffect::Shutdown
        | RuntimePlatformEffect::RestartApp
        | RuntimePlatformEffect::StoreSaveDefault { .. }
        | RuntimePlatformEffect::ApplyDeviceConfig { .. } => vec![failure_message(
            request,
            "shutdown request is already pending".into(),
        )],
        RuntimePlatformEffect::UsbSdTransferStart => vec![usb_sd_transfer_refused(
            request,
            "shutdown request is already pending",
        )],
        _ => Vec::new(),
    }
}

pub(crate) fn power_save_result(
    recovery: Result<(), String>,
    recording: Result<(), String>,
) -> Result<(), String> {
    match (recovery, recording) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(recovery), Ok(())) => Err(recovery),
        (Ok(()), Err(recording)) => Err(format!("recording stop failed: {recording}")),
        (Err(recovery), Err(recording)) => {
            Err(format!("{recovery}; recording stop failed: {recording}"))
        }
    }
}

/// A USB SD2 transfer start refused before the silence: unavailable, so the runner keeps a
/// sample preview's mark, where a failure after the silence ends it.
pub(crate) fn usb_sd_transfer_refused(
    request: &RuntimePlatformRequest,
    message: &str,
) -> HostMessage {
    HostMessage::RuntimeResult {
        result: RuntimeStoreResult::RuntimeFailure {
            error: request.unavailable_facts(message.into()),
        },
    }
}

pub(crate) fn failure_message(request: &RuntimePlatformRequest, message: String) -> HostMessage {
    HostMessage::RuntimeResult {
        result: request.failure_result(message),
    }
}

pub(crate) fn unsupported_messages(request: &RuntimePlatformRequest) -> Vec<HostMessage> {
    vec![HostMessage::RuntimeResult {
        result: request.unsupported_result("unsupported on this board".into()),
    }]
}

fn store_result<T>(
    request: &RuntimePlatformRequest,
    loaded: Result<T, String>,
    success: impl FnOnce(T) -> RuntimeStoreResult,
) -> RuntimeStoreResult {
    match loaded {
        Ok(value) => success(value),
        Err(message) => request.failure_result(message),
    }
}
