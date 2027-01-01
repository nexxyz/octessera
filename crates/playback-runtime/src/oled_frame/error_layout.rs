use super::model::OledRuntimeErrorMetadata;
use super::text_layout::{
    fit_line_ellipsis, force_line_ellipsis, wrap_text, RUNTIME_ERROR_BODY_RECT,
};
use crate::protocol::{
    RuntimeErrorCode, RuntimeErrorDomain, RuntimeOperation, RECORDING_LEFT_UNFINISHED,
};

pub const ERROR_ROW_COUNT: usize = RUNTIME_ERROR_BODY_RECT.rows();
pub const ERROR_ROW_WIDTH: usize = RUNTIME_ERROR_BODY_RECT.columns();
pub const ERROR_TEXT_ROWS: usize = 4;
pub const ERROR_OPERATION_ROW: usize = ERROR_TEXT_ROWS + 1;
pub const PRESET_NAME_FALLBACK: &str = "That preset";
pub const PRESET_CATALOG_UNAVAILABLE: &str = "native preset catalog unavailable";
pub const PRESET_ALREADY_EXISTS: &str = "preset already exists";
pub const PRESET_CATALOG_REFRESH_FAILED: &str = "Preset catalog refresh failed";
pub const SYSTEM_RESET_FAILED: &str = "System reset failed: ";
const PRESET_NAME_COLUMNS: usize = 14;
const SD_RETRY: &str = "Check the SD card, then try again.";

pub struct ErrorScreen {
    pub title: &'static str,
    pub text: String,
}

pub fn runtime_error_screen(error: &OledRuntimeErrorMetadata) -> ErrorScreen {
    let code = error.code.as_ref();
    let message = error.message.as_deref().unwrap_or_default();
    let (title, text) = match error.operation.as_ref() {
        Some(RuntimeOperation::StoreSavePreset) => {
            preset_save_failure(message, code, error.preset_name.as_deref())
        }
        Some(RuntimeOperation::StoreLoadPreset) => (
            "CAN'T LOAD",
            format!(
                "{} didn't load. The patch in use hasn't changed.",
                preset_label(error.preset_name.as_deref())
            ),
        ),
        Some(RuntimeOperation::StoreDeletePreset) => (
            "CAN'T DELETE",
            format!(
                "{} wasn't deleted. {SD_RETRY}",
                preset_label(error.preset_name.as_deref())
            ),
        ),
        Some(RuntimeOperation::StoreSaveDefault | RuntimeOperation::StoreSaveRecovery) => (
            "CAN'T SAVE",
            save_failure("Your patch was not saved.", code),
        ),
        Some(RuntimeOperation::StoreSaveBackup) => (
            "CAN'T SAVE",
            save_failure("A backup copy was not saved.", code),
        ),
        Some(RuntimeOperation::StoreSaveSystem) => {
            ("CAN'T SAVE", save_failure("Settings were not saved.", code))
        }
        Some(RuntimeOperation::StoreLoadDefault) => (
            "CAN'T LOAD",
            "Your saved patch didn't load. The patch in use hasn't changed.".into(),
        ),
        Some(RuntimeOperation::StoreLoadSystem) if message.starts_with(SYSTEM_RESET_FAILED) => {
            ("CAN'T RESET", format!("Settings weren't reset. {SD_RETRY}"))
        }
        Some(RuntimeOperation::StoreLoadSystem) => (
            "CAN'T LOAD",
            "Settings didn't load. The settings in use haven't changed.".into(),
        ),
        Some(RuntimeOperation::StoreListPresets) => (
            "PRESET LIST",
            "Couldn't list the presets. Check the SD card.".into(),
        ),
        Some(RuntimeOperation::StoreListSavedCopies) => (
            "SAVED COPIES",
            "Couldn't list the saved copies. Check the SD card.".into(),
        ),
        Some(RuntimeOperation::MidiMessage) => (
            "MIDI TROUBLE",
            "Couldn't send to the MIDI device. Check the cable.".into(),
        ),
        Some(RuntimeOperation::MidiListOutputs) => (
            "MIDI TROUBLE",
            "Couldn't list the MIDI outputs. Try again.".into(),
        ),
        Some(RuntimeOperation::AudioThread) => (
            "AUDIO TROUBLE",
            "Sound stopped. Check the audio output, then press Play.".into(),
        ),
        Some(RuntimeOperation::AudioCommand)
            if error.domain != Some(RuntimeErrorDomain::Sample) =>
        {
            (
                "AUDIO TROUBLE",
                "An audio command failed. Check the audio output.".into(),
            )
        }
        Some(RuntimeOperation::Recording) if message.starts_with(RECORDING_LEFT_UNFINISHED) => (
            "RECORDING",
            "Couldn't finish the recording. Going ahead anyway.".into(),
        ),
        Some(RuntimeOperation::Recording) => (
            "CAN'T RECORD",
            "Recording failed. Is the SD card full?".into(),
        ),
        Some(RuntimeOperation::SetupPortal) => (
            "SETUP PORTAL",
            "The setup portal hit a problem. Try again.".into(),
        ),
        Some(RuntimeOperation::DeviceUpdate) => {
            ("UPDATE", "The update didn't go through. Try again.".into())
        }
        Some(RuntimeOperation::UserDataTransfer) => (
            "DATA TRANSFER",
            "The data transfer failed. Try again.".into(),
        ),
        _ if error.domain == Some(RuntimeErrorDomain::Sample) => sample_trouble(error),
        _ => ("OOPS", "Something went wrong. Try again.".into()),
    };
    ErrorScreen { title, text }
}

fn save_failure(first: &str, code: Option<&RuntimeErrorCode>) -> String {
    if code == Some(&RuntimeErrorCode::InvalidPayload) {
        format!("{first} Its data wasn't valid.")
    } else {
        format!("{first} {SD_RETRY}")
    }
}

fn preset_label(preset_name: Option<&str>) -> String {
    preset_name.map_or_else(
        || PRESET_NAME_FALLBACK.to_owned(),
        |name| {
            if name.chars().count() > PRESET_NAME_COLUMNS {
                let kept: String = name.chars().take(PRESET_NAME_COLUMNS - 2).collect();
                format!("{}..", kept.trim_end())
            } else {
                name.to_owned()
            }
        },
    )
}

fn preset_save_failure(
    message: &str,
    code: Option<&RuntimeErrorCode>,
    preset_name: Option<&str>,
) -> (&'static str, String) {
    let name = preset_label(preset_name);
    if message.starts_with("Rename ") {
        let reason = if message.contains(PRESET_ALREADY_EXISTS) {
            "A preset with that name exists."
        } else {
            SD_RETRY
        };
        (
            "CAN'T RENAME",
            format!("Couldn't rename to {name}. {reason}"),
        )
    } else if message.contains(PRESET_CATALOG_UNAVAILABLE)
        || message.contains(PRESET_CATALOG_REFRESH_FAILED)
    {
        (
            "PRESET LIST",
            format!("{name} was saved, but the preset list didn't refresh."),
        )
    } else if message.contains(PRESET_ALREADY_EXISTS) {
        (
            "CAN'T SAVE",
            format!("{name} was not saved. A preset with that name exists."),
        )
    } else {
        (
            "CAN'T SAVE",
            save_failure(&format!("{name} was not saved."), code),
        )
    }
}

fn sample_trouble(error: &OledRuntimeErrorMetadata) -> (&'static str, String) {
    let text = match (&error.operation, &error.code) {
        (Some(RuntimeOperation::SampleList), _) => "Couldn't list the samples. Check the SD card.",
        (_, Some(RuntimeErrorCode::NotFound)) => "That sample wasn't found. Check the SD card.",
        (_, Some(RuntimeErrorCode::Unsupported)) => "That sample is too long to play.",
        _ => "That sample couldn't be read. Check the SD card.",
    };
    ("SAMPLE TROUBLE", text.into())
}

pub fn runtime_error_rows(text: &str, operation: Option<&str>) -> [String; ERROR_ROW_COUNT] {
    let mut rows = std::array::from_fn(|_| String::new());
    let wrapped = wrap_text(text, ERROR_ROW_WIDTH);
    let overflow = wrapped.len() > ERROR_TEXT_ROWS;
    for (index, row) in wrapped.into_iter().take(ERROR_TEXT_ROWS).enumerate() {
        rows[index] = if overflow && index + 1 == ERROR_TEXT_ROWS {
            force_line_ellipsis(&row, ERROR_ROW_WIDTH)
        } else {
            row
        };
    }
    rows[ERROR_OPERATION_ROW] = fit_line_ellipsis(operation.unwrap_or_default(), ERROR_ROW_WIDTH);
    rows
}
