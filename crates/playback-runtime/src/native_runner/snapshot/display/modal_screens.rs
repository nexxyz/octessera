use super::super::super::{
    NativeConfirmDialog, NativeHelpPopup, NativeSetupPortalState, NativeSystemInfoModal,
    NativeUsbSdTransferModal, NativeUserDataRestoreState, NativeUserDataTransferState,
    RuntimeSetupPortalPhase, RuntimeUserDataRestorePhase, RuntimeUserDataTransferPhase,
    OLED_BODY_ROWS,
};
use super::{DisplayScrollMetadata, DisplaySnapshot};
use crate::oled_frame::{OledDisplayLayout, OledMenuRowInput, OledMenuRowKind};
use crate::RuntimeSetupPortalErrorCode;

pub(super) fn user_data_restore_display(state: &NativeUserDataRestoreState) -> DisplaySnapshot {
    let (title, lines, selected_row) = match state.status.phase {
        RuntimeUserDataRestorePhase::Restoring => {
            ("Restoring...", vec!["Please wait".into()], None)
        }
        RuntimeUserDataRestorePhase::Succeeded => (
            "Restore complete",
            vec!["Data restored".into(), "Close".into()],
            Some(1),
        ),
        RuntimeUserDataRestorePhase::Failed => (
            "Restore failed",
            vec![
                "Data may have".into(),
                "changed. Old data".into(),
                "kept as a backup.".into(),
                "Close".into(),
            ],
            Some(3),
        ),
        RuntimeUserDataRestorePhase::FailedUnchanged => (
            "Restore failed",
            vec!["Nothing was".into(), "changed.".into(), "Close".into()],
            Some(2),
        ),
        RuntimeUserDataRestorePhase::EarlierRestoreUnfinished => (
            "Restore blocked",
            vec![
                "Earlier restore".into(),
                "unfinished.".into(),
                "Restart, then".into(),
                "try again.".into(),
                "Close".into(),
            ],
            Some(4),
        ),
    };
    DisplaySnapshot::text(title, lines, selected_row)
}

pub(super) fn confirm_dialog_display(confirm: &NativeConfirmDialog) -> DisplaySnapshot {
    let detail_rows = OLED_BODY_ROWS.saturating_sub(confirm.options.len());
    let mut lines: Vec<String> = confirm.lines.iter().take(detail_rows).cloned().collect();
    if confirm.lines.len() > detail_rows {
        if let Some(last) = lines.last_mut() {
            let kept = last.chars().count().saturating_sub(2);
            *last = last.chars().take(kept).chain("..".chars()).collect();
        }
    }
    let shown_detail = lines.len();
    lines.extend(confirm.options.iter().cloned());
    lines.truncate(OLED_BODY_ROWS);
    DisplaySnapshot::text(
        confirm.title.clone(),
        lines,
        Some(
            shown_detail
                .saturating_add(confirm.cursor)
                .min(OLED_BODY_ROWS.saturating_sub(1)),
        ),
    )
}

pub(super) fn setup_portal_display(state: &NativeSetupPortalState) -> DisplaySnapshot {
    let (mut lines, action) = match state.status.phase {
        RuntimeSetupPortalPhase::Starting => (vec!["Starting hotspot...".into()], "Stop hotspot"),
        RuntimeSetupPortalPhase::PortalReady => (
            [
                Some("Join this Wi-Fi:".into()),
                Some(format!(
                    "Octessera Setup {}",
                    state.status.portal_suffix.as_deref().unwrap_or("----")
                )),
                state
                    .status
                    .portal_passphrase
                    .as_deref()
                    .map(|passphrase| format!("Pass: {passphrase}")),
                Some("Open 192.168.42.1".into()),
                Some("Portal: 10 minutes".into()),
            ]
            .into_iter()
            .flatten()
            .collect(),
            "Stop hotspot",
        ),
        RuntimeSetupPortalPhase::Finalizing => (vec!["Applying settings...".into()], "Close"),
        RuntimeSetupPortalPhase::Succeeded => (
            vec![
                "Setup complete".into(),
                "IP in Maintenance > Sys. Info".into(),
                "No reboot needed".into(),
            ],
            "Close",
        ),
        RuntimeSetupPortalPhase::Stopped => (vec!["Hotspot stopped".into()], "Close"),
        RuntimeSetupPortalPhase::Failed
            if state.status.error_code
                == Some(RuntimeSetupPortalErrorCode::RadioRestartRequired) =>
        {
            (
                vec!["Wi-Fi chip stopped".into(), "Restart the device".into()],
                "Close",
            )
        }
        RuntimeSetupPortalPhase::Failed => (
            vec!["Setup failed".into(), "Close, then try again.".into()],
            "Close",
        ),
        RuntimeSetupPortalPhase::TimedOut => (
            vec!["Setup timed out".into(), "Portal closed".into()],
            "Close",
        ),
        RuntimeSetupPortalPhase::Unsupported => {
            (vec!["Not available on".into(), "desktop".into()], "Close")
        }
    };
    lines.push(action.to_string());
    let line_count = lines.len();
    DisplaySnapshot {
        body_layout: OledDisplayLayout::Card,
        ..DisplaySnapshot::text("Wi-Fi Setup", lines, Some(line_count - 1))
    }
}

pub(super) fn user_data_transfer_display(
    state: &NativeUserDataTransferState,
    playing: bool,
) -> DisplaySnapshot {
    let (title, lines) = match state.status.phase {
        RuntimeUserDataTransferPhase::Ready => {
            let url = state.status.url.as_deref().unwrap_or_default();
            let (host, port) = transfer_url_host_port(url);
            let expires = state
                .status
                .expires_in_seconds
                .map(|seconds| u32::from(seconds).div_ceil(60))
                .unwrap_or_default();
            (
                "Backup / Restore",
                vec![
                    "From your computer:".into(),
                    format!("IP {host}"),
                    format!("PORT {port}"),
                    format!("CODE {}", state.status.code.as_deref().unwrap_or_default()),
                    format!("Ends in {expires} min"),
                    "Stop service".into(),
                ],
            )
        }
        RuntimeUserDataTransferPhase::ConfirmRestore => (
            "Restore backup?",
            if playing {
                vec![
                    "Stop playback".into(),
                    "and restore?".into(),
                    "Replaces the music".into(),
                    "on here.".into(),
                    "Main: Confirm".into(),
                    "Back: Cancel".into(),
                ]
            } else {
                vec![
                    "Replaces the".into(),
                    "music on here.".into(),
                    "Main: Restore".into(),
                    "Back: Cancel".into(),
                ]
            },
        ),
        RuntimeUserDataTransferPhase::ConfirmExport => (
            "Export backup?",
            vec![
                "Stop playback".into(),
                "and export?".into(),
                "Main: Confirm".into(),
                "Back: Cancel".into(),
            ],
        ),
        RuntimeUserDataTransferPhase::ConfirmStop => (
            "Stop service?",
            vec![
                "A transfer is".into(),
                "still running.".into(),
                "Main: Stop it".into(),
                "Back: Keep".into(),
            ],
        ),
        RuntimeUserDataTransferPhase::Unsupported => (
            "Backup / Restore",
            vec![
                "Not supported here".into(),
                "Use a Pi device".into(),
                "Close".into(),
            ],
        ),
        RuntimeUserDataTransferPhase::Closed => unreachable!("closed transfer is cleared"),
    };
    let line_count = lines.len();
    DisplaySnapshot {
        body_layout: OledDisplayLayout::Card,
        ..DisplaySnapshot::text(
            title,
            lines,
            (!state.status.phase.is_confirmation()).then(|| line_count.saturating_sub(1)),
        )
    }
}

fn transfer_url_host_port(url: &str) -> (&str, &str) {
    let authority = url
        .strip_prefix("http://")
        .unwrap_or_default()
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    if let Some((host, port)) = authority.rsplit_once(':') {
        (host.trim_start_matches('[').trim_end_matches(']'), port)
    } else {
        (authority, "80")
    }
}

pub(super) fn usb_sd_transfer_modal_display(modal: &NativeUsbSdTransferModal) -> DisplaySnapshot {
    let mut lines = modal.lines.clone();
    lines.push("Stop Transfer".into());
    lines.truncate(OLED_BODY_ROWS);
    let line_count = lines.len();
    DisplaySnapshot::text(
        modal.title.clone(),
        lines,
        Some(line_count.saturating_sub(1)),
    )
}

pub(super) fn system_info_modal_display(modal: &NativeSystemInfoModal) -> DisplaySnapshot {
    let mut lines = modal.lines();
    lines.push("Back".into());
    let line_count = lines.len();
    DisplaySnapshot {
        scroll: Some(DisplayScrollMetadata {
            scroll_offset: modal.scroll,
            total_rows: modal.total_lines() + 1,
            visible_rows: line_count,
        }),
        ..DisplaySnapshot::text("Sys. Info", lines, Some(line_count.saturating_sub(1)))
    }
}

pub(super) fn help_popup_display(help: &NativeHelpPopup) -> DisplaySnapshot {
    let shown = help
        .lines
        .iter()
        .enumerate()
        .skip(help.scroll)
        .take(OLED_BODY_ROWS - 1)
        .map(|(index, line)| (line, help.caps.get(index).copied().flatten()));
    let (mut lines, mut rows): (Vec<_>, Vec<_>) = shown
        .map(|(line, cap)| {
            let Some(cap) = cap else {
                return (line.clone(), None);
            };
            let bank = if cap.shift { "S" } else { "" };
            let row = OledMenuRowInput {
                kind: OledMenuRowKind::Entry,
                label: line.clone(),
                value: String::new(),
                text_cursor: None,
                aux_cap: Some(cap),
                preview: false,
                active: false,
            };
            (format!("{bank}{}-{line}", cap.encoder), Some(row))
        })
        .unzip();
    lines.push("Close".into());
    rows.push(None);
    let line_count = lines.len();
    DisplaySnapshot {
        rows,
        scroll: Some(DisplayScrollMetadata {
            scroll_offset: help.scroll,
            total_rows: help.lines.len() + 1,
            visible_rows: line_count,
        }),
        ..DisplaySnapshot::text(
            help.title.clone(),
            lines,
            Some(
                help.lines
                    .len()
                    .saturating_sub(help.scroll)
                    .min(OLED_BODY_ROWS - 1),
            ),
        )
    }
}
