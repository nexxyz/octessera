//! The screen shown when the saved settings won't load: the user picks the last patch backup that
//! still loads (when the patch is the broken file), Restore factory settings (only the broken file
//! is replaced, and kept beside it) or Shut down.

pub(crate) mod recovery;
#[cfg(test)]
mod tests;

use crate::hardware_fault::{switch_fault_screen, HardwareFault, FAULT_SCREEN_AWAKE};
use crate::render::{fault_oled_frame_into, OLED_FRAME_BYTES};
use crate::usb_config::UsbRuntimeConfig;
use octessera_hal::encoder_gpio::HardwareEvent;
use playback_runtime::AudioOptimization;
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::thread;
use std::time::{Duration, Instant};

const HEADER: &str = "CAN'T START";
const RESTART_PAUSE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Choice {
    LastBackup,
    Factory,
    ShutDown,
}

pub(crate) fn read_boot_runtime_config_or_restore(
    store_dir: &Path,
) -> (UsbRuntimeConfig, AudioOptimization) {
    match crate::usb_config::read_boot_runtime_config(store_dir) {
        Ok(config) => config,
        Err(error) => run_store_fault_mode(&error.to_string(), store_dir),
    }
}

fn run_store_fault_mode(error: &str, store_dir: &Path) -> ! {
    eprintln!("saved settings won't load ({error}); showing the restore screen");
    #[cfg(board_orange)]
    crate::shutdown_signal::restore_default_handlers();
    let mut devices = HardwareFault::new();
    devices.adopt_boot_handoff_oled();
    devices.open_wake_encoders();
    let choices = available_choices(store_dir);
    let mut choice = choices[0];
    let mut lines = choice_lines(&choices, choice, None);
    let mut awake_until = Instant::now() + FAULT_SCREEN_AWAKE;
    let mut input_lost = devices.wake_events().is_none();
    let mut shown = None;
    let mut drawn = false;
    loop {
        let screen_on = input_lost || Instant::now() < awake_until;
        show(&mut devices, &lines, screen_on, &mut shown, &mut drawn);
        let event = devices
            .wake_events()
            .map(|events| events.recv_timeout(Duration::from_millis(500)));
        let event = match event {
            Some(Ok(event)) => event,
            Some(Err(RecvTimeoutError::Timeout)) => continue,
            Some(Err(RecvTimeoutError::Disconnected)) | None => {
                input_lost = true;
                thread::sleep(Duration::from_secs(1));
                continue;
            }
        };
        awake_until = Instant::now() + FAULT_SCREEN_AWAKE;
        if !screen_on {
            continue;
        }
        drawn = false;
        match event {
            HardwareEvent::EncoderTurn { delta, .. } if delta != 0 => {
                choice = step(&choices, choice, delta);
                lines = choice_lines(&choices, choice, None);
            }
            HardwareEvent::EncoderPress { .. } if choice != Choice::ShutDown => {
                match restore(store_dir, choice) {
                    Ok([first, second, third]) => {
                        lines = message_lines(&[first, second, third, "", "Starting again..."]);
                        show(&mut devices, &lines, true, &mut shown, &mut drawn);
                        thread::sleep(RESTART_PAUSE);
                        std::process::exit(1);
                    }
                    Err((error, note)) => {
                        eprintln!("restore failed: {error}");
                        lines = choice_lines(&choices, choice, Some(note));
                    }
                }
            }
            HardwareEvent::EncoderPress { .. } => {
                lines = message_lines(&[
                    "Shutting down...",
                    "",
                    "Unplug power once",
                    "the screen is dark.",
                ]);
                show(&mut devices, &lines, true, &mut shown, &mut drawn);
                if let Err(error) = shut_down() {
                    eprintln!("shutdown from the restore screen failed: {error}");
                    lines = message_lines(&[
                        "Shut down failed.",
                        "",
                        "Unplug power to",
                        "turn it off.",
                    ]);
                    drawn = false;
                }
            }
            _ => {}
        }
    }
}

fn show(
    devices: &mut HardwareFault,
    lines: &[String],
    screen_on: bool,
    shown: &mut Option<bool>,
    drawn: &mut bool,
) {
    let Some(oled) = devices.oled_mut() else {
        return;
    };
    if switch_fault_screen(oled, screen_on, shown) {
        *drawn = false;
    }
    if screen_on && !*drawn {
        let mut frame = vec![0_u8; OLED_FRAME_BYTES];
        fault_oled_frame_into(HEADER, lines, &mut frame, true);
        let _ = oled.write_frame(&frame);
        *drawn = true;
    }
}

fn available_choices(store_dir: &Path) -> Vec<Choice> {
    let backup = recovery::factory_documents()
        .ok()
        .and_then(|factory| recovery::loadable_patch_backup(store_dir, &factory));
    let mut choices = Vec::new();
    if backup.is_some() {
        choices.push(Choice::LastBackup);
    }
    choices.extend([Choice::Factory, Choice::ShutDown]);
    choices
}

fn step(choices: &[Choice], choice: Choice, delta: i8) -> Choice {
    let count = choices.len() as isize;
    let index = choices.iter().position(|item| *item == choice).unwrap_or(0) as isize;
    choices[(index + isize::from(delta.signum())).rem_euclid(count) as usize]
}

fn choice_lines(choices: &[Choice], choice: Choice, note: Option<[&str; 2]>) -> Vec<String> {
    let [first, second] = note.unwrap_or(["My saved settings", "won't load."]);
    let mut lines = vec![
        first.to_string(),
        second.to_string(),
        "Presets are safe.".to_string(),
    ];
    if choices.len() < 3 {
        lines.push(String::new());
    }
    lines.extend(choices.iter().map(|item| {
        let mark = if *item == choice { "> " } else { "  " };
        let label = match item {
            Choice::LastBackup => "Last backup",
            Choice::Factory => "Restore factory",
            Choice::ShutDown => "Shut down",
        };
        format!("{mark}{label}")
    }));
    lines.push("Turn, then press.".to_string());
    lines
}

fn message_lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

/// The lines saying what came back, or the error and the note for the choice screen: a write
/// that failed points at the SD card, anything else that leaves the store unloadable at the other
/// choices. The check after a restore is the one boot runs.
fn restore(
    store_dir: &Path,
    choice: Choice,
) -> Result<[&'static str; 3], (String, [&'static str; 2])> {
    const WRITE_FAILED: [&str; 2] = ["Restore failed.", "Check the SD card."];
    const STILL_BROKEN: [&str; 2] = ["Still won't load.", "Try another choice."];
    let factory = recovery::factory_documents().map_err(|error| (error, STILL_BROKEN))?;
    let stamp = playback_runtime::fresh_preset_name();
    let restored = if choice == Choice::LastBackup {
        let backup = recovery::loadable_patch_backup(store_dir, &factory)
            .ok_or_else(|| ("no patch backup loads any more".to_string(), STILL_BROKEN))?;
        recovery::restore_patch_backup(store_dir, &backup, &stamp)
            .map_err(|error| (error, WRITE_FAILED))?;
        eprintln!("restored the last patch backup that loads");
        ["The last backup", "is back; the old", "file was kept."]
    } else {
        let all_present = recovery::broken_files(store_dir, &factory)
            .iter()
            .all(|name| store_dir.join(name).exists());
        let replaced = recovery::restore_factory_files(store_dir, &factory, &stamp)
            .map_err(|error| (error, WRITE_FAILED))?;
        eprintln!("restored factory {}", replaced.join(" and "));
        factory_restored_lines(&replaced, all_present)
    };
    crate::usb_config::read_boot_runtime_config(store_dir)
        .map(|_| restored)
        .map_err(|error| (format!("settings still won't load: {error}"), STILL_BROKEN))
}

/// What a factory restore put back, and whether the files it replaced were kept or missing.
fn factory_restored_lines(replaced: &[&str], all_present: bool) -> [&'static str; 3] {
    match (replaced, all_present) {
        ([], _) => ["Nothing to replace.", "", ""],
        ([recovery::PATCH_FILE], true) => {
            ["The factory patch", "is back; the old", "file was kept."]
        }
        ([recovery::PATCH_FILE], false) => [
            "The factory patch",
            "is back in place",
            "of a missing file.",
        ],
        ([recovery::SYSTEM_FILE], true) => {
            ["Factory settings", "are back; the old", "file was kept."]
        }
        ([recovery::SYSTEM_FILE], false) => [
            "Factory settings",
            "are back in place",
            "of a missing file.",
        ],
        (_, true) => ["Factory patch and", "settings are back;", "old files kept."],
        (_, false) => ["Factory patch and", "settings are back.", ""],
    }
}

fn shut_down() -> Result<(), String> {
    #[cfg(board_orange)]
    {
        match crate::orange_reboot::request_shutdown() {
            crate::orange_reboot::OrangePowerRequestOutcome::Accepted => Ok(()),
            outcome => Err(format!("power request {outcome:?}")),
        }
    }
    #[cfg(board_not_orange)]
    {
        crate::raspberry_power::power_off()
    }
}
