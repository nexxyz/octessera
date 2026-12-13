use super::platform_service_store::{delete_preset_payload, list_presets, save_backup, save_json};
use crate::device_update;
use crate::sample_browser::sample_entries;
use playback_runtime::{RuntimeStoreResult, RuntimeSystemInfoError};
#[cfg(all(board_orange, unix))]
use std::io::{Read, Write};
#[cfg(all(board_orange, unix))]
use std::os::unix::net::UnixStream;
use std::path::Path;
#[cfg(all(board_orange, unix))]
use std::time::Duration;

use super::{system_info, PlatformJob, PlatformJobKind};

pub(super) fn handle_job(
    store_dir: &Path,
    samples_dir: &Path,
    job: PlatformJob,
    update_executor: &dyn device_update::UpdateExecutor,
) -> RuntimeStoreResult {
    let request = job.request;
    let result = match job.kind {
        PlatformJobKind::ListPresets => match list_presets(store_dir) {
            Ok(names) => RuntimeStoreResult::ListPresetsResult { names },
            Err(message) => store_error(format!("Preset list failed: {message}")),
        },
        PlatformJobKind::SavePreset {
            name,
            payload,
            overwrite,
        } => match store_files::preset_exists(store_dir, &name) {
            Ok(true) if !overwrite => {
                store_error(format!("Save {name} failed: preset already exists"))
            }
            Ok(existed) => {
                match super::platform_service_store::check_patch_before_write(store_dir, &payload) {
                    Err(refusal) => refused_write(&request, refusal, &format!("Save {name}")),
                    Ok(()) => match store_files::save_preset(store_dir, &name, &payload) {
                        Ok(_) => RuntimeStoreResult::SavePresetResult {
                            name,
                            outcome: if existed { "overwritten" } else { "created" }.into(),
                        },
                        Err(message) => store_error(format!("Save {name} failed: {message}")),
                    },
                }
            }
            Err(message) => store_error(format!("Save {name} failed: {message}")),
        },
        PlatformJobKind::DeletePreset { name } => match delete_preset_payload(store_dir, &name) {
            Ok(ok) => RuntimeStoreResult::DeletePresetResult { ok, name },
            Err(message) => store_error(format!("Delete {name} failed: {message}")),
        },
        PlatformJobKind::SaveDefault { payload, is_auto } => {
            match super::platform_service_store::check_patch_before_write(store_dir, &payload) {
                Err(refusal) => refused_write(&request, refusal, "Save default"),
                Ok(()) => match save_json(
                    &super::platform_service_store::default_patch_path(store_dir),
                    &payload,
                ) {
                    Ok(()) => RuntimeStoreResult::SaveDefaultResult { ok: true, is_auto },
                    Err(message) => store_error(format!("Save default failed: {message}")),
                },
            }
        }
        PlatformJobKind::SaveSystem { payload } => {
            match super::platform_service_document_store::save_system_document(store_dir, &payload)
            {
                Ok(()) => RuntimeStoreResult::SaveSystemResult { ok: true },
                Err(message) => store_error(format!("Save system failed: {message}")),
            }
        }
        PlatformJobKind::ApplyDeviceConfig { .. } => {
            unreachable!("device apply jobs are completed by the platform worker")
        }
        PlatformJobKind::SaveBackup { payload } => {
            match super::platform_service_store::check_patch_before_write(store_dir, &payload) {
                Err(refusal) => refused_write(&request, refusal, "Save backup"),
                Ok(()) => match save_backup(store_dir, &payload) {
                    Ok(()) => RuntimeStoreResult::SaveBackupResult { ok: true },
                    Err(message) => store_error(format!("Save backup failed: {message}")),
                },
            }
        }
        PlatformJobKind::ListSamples {
            instrument_slot,
            sample_slot,
            dir,
        } => match sample_entries(samples_dir, &dir) {
            Ok(entries) => RuntimeStoreResult::SampleListResult {
                instrument_slot,
                sample_slot,
                dir,
                entries,
            },
            Err(message) => RuntimeStoreResult::SampleListError {
                instrument_slot,
                sample_slot,
                dir,
                message,
            },
        },
        PlatformJobKind::UsbSdTransferStart => run_usb_storage_command("storage-start"),
        PlatformJobKind::UsbSdTransferStop => run_usb_storage_command("storage-stop"),
        PlatformJobKind::UpdateCheck => device_update::run("check", update_executor),
        PlatformJobKind::UpdateApply => device_update::run("apply", update_executor),
        PlatformJobKind::Rollback => device_update::run("rollback", update_executor),
        PlatformJobKind::SystemInfo => match system_info::collect() {
            Ok(info) => RuntimeStoreResult::SystemInfoResult {
                info: info.sanitized(),
            },
            Err(message) => RuntimeStoreResult::SystemInfoError {
                error: RuntimeSystemInfoError::unavailable(message),
            },
        },
        PlatformJobKind::QueueBarrier { .. } => {
            unreachable!("queue barrier is handled by worker")
        }
        #[cfg(test)]
        PlatformJobKind::TestGate { .. } => {
            unreachable!("test synchronization job is handled by worker")
        }
    };
    request.identified_answer(result)
}

fn run_usb_storage_command(action: &str) -> RuntimeStoreResult {
    #[cfg(board_orange)]
    {
        run_orange_storage_command(action)
    }
    #[cfg(board_not_orange)]
    {
        match crate::device_apply::run_unit("start", &usb_storage_unit(action)) {
            Ok(()) => RuntimeStoreResult::UsbSdTransferStatus {
                message: usb_storage_message(action, Path::new("/sys/class/udc")),
            },
            Err(error) => store_error(format!("USB SD2 transfer {action} failed: {error}")),
        }
    }
}

#[cfg(board_not_orange)]
pub(crate) fn usb_storage_unit(action: &str) -> String {
    format!(
        "octessera-usb-storage@{}.service",
        action.trim_start_matches("storage-")
    )
}

#[cfg(any(test, board_orange))]
pub(crate) const USB_STORAGE_ACTIONS: [&str; 2] = ["storage-start", "storage-stop"];

#[cfg(all(board_orange, unix))]
pub(crate) const ORANGE_STORAGE_SOCKET: &str = "/run/octessera-orange-storage-control/storage.sock";

#[cfg(board_orange)]
fn run_orange_storage_command(action: &str) -> RuntimeStoreResult {
    if !USB_STORAGE_ACTIONS.contains(&action) {
        return store_error("USB SD2 transfer requested an invalid fixed action".into());
    }
    #[cfg(unix)]
    {
        let mut stream = match UnixStream::connect(ORANGE_STORAGE_SOCKET) {
            Ok(stream) => stream,
            Err(error) => return store_error(format!("USB SD2 transfer socket failed: {error}")),
        };
        let timeout = Duration::from_secs(13);
        if let Err(error) = stream
            .set_read_timeout(Some(timeout))
            .and_then(|_| stream.set_write_timeout(Some(timeout)))
        {
            return store_error(format!(
                "USB SD2 transfer socket timeout setup failed: {error}"
            ));
        }
        if let Err(error) = stream.write_all(format!("{action}\n").as_bytes()) {
            return store_error(format!("USB SD2 transfer request failed: {error}"));
        }
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let mut response = Vec::new();
        if let Err(error) = stream.take(513).read_to_end(&mut response) {
            return store_error(format!("USB SD2 transfer response failed: {error}"));
        }
        if response.len() > 512 {
            return store_error("USB SD2 transfer response exceeded the fixed limit".into());
        }
        parse_orange_storage_response(action, &response)
    }
    #[cfg(not(unix))]
    store_error("Orange SD2 transfer requires the fixed Unix storage socket".into())
}

#[cfg(all(board_orange, unix))]
fn parse_orange_storage_response(action: &str, response: &[u8]) -> RuntimeStoreResult {
    let Ok(response) = std::str::from_utf8(response) else {
        return store_error("USB SD2 transfer response was not UTF-8".into());
    };
    let mut lines = response.lines();
    let status = lines.next().unwrap_or_default();
    let host_state = lines
        .find_map(|line| line.strip_prefix("HOST_STATE="))
        .unwrap_or_default();
    if !matches!(host_state, "configured" | "not attached" | "unknown") {
        return store_error("USB SD2 transfer response had an invalid host state".into());
    }
    if status == "accepted" {
        let message = if action == "storage-start" && host_state == "configured" {
            "USB SD2 transfer active"
        } else if action == "storage-start" {
            "USB SD2 transfer waiting for host"
        } else {
            "USB SD2 transfer stopped"
        };
        return RuntimeStoreResult::UsbSdTransferStatus {
            message: message.into(),
        };
    }
    if status != "rejected" {
        return store_error("USB SD2 transfer response had an invalid status".into());
    }
    let error = lines
        .find_map(|line| line.strip_prefix("ERROR="))
        .filter(|message| !message.is_empty())
        .unwrap_or("storage action rejected");
    store_error(format!("USB SD2 transfer {action} rejected: {error}"))
}

#[cfg(board_not_orange)]
pub(super) fn usb_storage_message(action: &str, udc_root: &Path) -> String {
    if action != "storage-start" {
        return "USB SD2 transfer stopped".into();
    }
    if std::fs::read_dir(udc_root)
        .ok()
        .and_then(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .min()
        })
        .and_then(|udc| std::fs::read_to_string(udc.join("state")).ok())
        .is_some_and(|state| state.trim() == "configured")
    {
        "USB SD2 transfer active".into()
    } else {
        "USB SD2 transfer waiting for host".into()
    }
}

/// A patch the System check refused reads as invalid data; an unreadable System as a store error.
fn refused_write(
    request: &playback_runtime::RuntimePlatformRequest,
    (code, message): (playback_runtime::RuntimeErrorCode, String),
    what: &str,
) -> RuntimeStoreResult {
    let message = format!("{what} failed: {message}");
    if code == playback_runtime::RuntimeErrorCode::InvalidPayload {
        request.invalid_payload_result(message)
    } else {
        store_error(message)
    }
}

fn store_error(message: String) -> RuntimeStoreResult {
    RuntimeStoreResult::StoreError { message }
}
