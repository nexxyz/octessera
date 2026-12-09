//! The menu's root work (Update, Reboot, SD2 transfer, USB role) crosses into
//! units, sockets, request words and sudo rules the board images ship. These
//! tests read the image files, so a rename on either side fails here instead of
//! on a board.

use std::fs;
use std::path::PathBuf;

fn repository_file(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[cfg(board_not_orange)]
mod raspberry {
    use super::*;
    use crate::device_apply::{unit_command, usb_unit, UsbChange};
    use playback_runtime::UsbDataRole;
    use std::process::Command;

    /// What pi-gen installs at `path`, read from its source; None when the
    /// install manifest does not list it.
    fn shipped(path: &str) -> Option<String> {
        repository_file("tools/pi-image/stage4-octessera/files/install-manifest")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(|line| line.split_whitespace().collect::<Vec<_>>())
            .find(|fields| fields.get(3) == Some(&path))
            .map(|fields| match fields[2] {
                "image" => repository_file(&format!(
                    "tools/pi-image/stage4-octessera/files/root/{path}"
                )),
                "shared" => repository_file(&format!("userpatches/overlay/{path}")),
                source => panic!("{path} comes from {source}, not an image tree"),
            })
    }

    fn sudo_rules() -> Vec<String> {
        let service = shipped("etc/systemd/system/octessera.service").unwrap();
        let user = service
            .lines()
            .find_map(|line| line.strip_prefix("User="))
            .expect("octessera.service names its User");
        let prefix = format!("{user} ALL=(root) NOPASSWD:");
        repository_file("tools/pi-image/stage4-octessera/files/install-manifest")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_whitespace().nth(3))
            .filter(|path| path.starts_with("etc/sudoers.d/"))
            .flat_map(|path| {
                shipped(path)
                    .unwrap()
                    .lines()
                    .filter_map(|line| line.strip_prefix(prefix.as_str()))
                    .flat_map(|commands| commands.split(','))
                    .map(|command| command.trim().to_string())
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    pub(super) fn assert_sudo_allows(program: &str, args: &[String]) {
        assert_eq!(program, "sudo");
        assert_eq!(args.first().map(String::as_str), Some("-n"));
        let command = args[1..].join(" ");
        assert!(
            sudo_rules().contains(&command),
            "no Raspberry sudo rule for `{command}`"
        );
    }

    fn assert_command_allowed(command: &Command) {
        let args = command
            .get_args()
            .map(|value| value.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_sudo_allows(&command.get_program().to_string_lossy(), &args);
    }

    fn assert_unit_shipped(unit: &str) {
        let file = match unit.split_once('@') {
            Some((template, instance)) => {
                let suffix = &instance[instance.rfind('.').unwrap()..];
                format!("{template}@{suffix}")
            }
            None => unit.to_string(),
        };
        assert!(
            shipped(&format!("etc/systemd/system/{file}")).is_some(),
            "the Raspberry image ships no {file} for {unit}"
        );
    }

    #[test]
    fn every_update_action_has_a_sudo_rule() {
        for action in crate::device_update::UPDATE_ACTIONS {
            assert_command_allowed(&crate::device_update::update_command(action));
        }
    }

    #[test]
    fn every_usb_and_sd2_unit_ships_with_a_sudo_rule() {
        let usb = [
            UsbChange::Gadget,
            UsbChange::Role(UsbDataRole::Gadget),
            UsbChange::Role(UsbDataRole::Host),
        ]
        .map(usb_unit);
        let storage = crate::platform_service::USB_STORAGE_ACTIONS
            .map(|action| ("start", crate::platform_service::usb_storage_unit(action)));
        for (verb, unit) in usb.iter().chain(&storage) {
            assert_unit_shipped(unit);
            assert_command_allowed(&unit_command(verb, unit));
        }
    }
}

#[cfg(board_raspberry)]
#[test]
fn every_raspberry_power_sudo_attempt_has_a_sudo_rule() {
    use crate::power_lifecycle::PowerAction;
    for action in [PowerAction::Reboot, PowerAction::Shutdown] {
        for (program, args) in crate::raspberry_power::power_command_attempts(action) {
            if *program == "sudo" {
                let args = args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
                raspberry::assert_sudo_allows(program, &args);
            }
        }
    }
}

#[cfg(all(board_orange, unix))]
#[test]
fn every_orange_root_socket_is_a_shipped_socket_unit() {
    let units = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../userpatches/overlay/etc/systemd/system");
    let listeners = fs::read_dir(&units)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "socket")
        })
        .flat_map(|path| {
            fs::read_to_string(path)
                .unwrap()
                .lines()
                .filter_map(|line| line.strip_prefix("ListenStream="))
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    for socket in [
        crate::device_update::ORANGE_UPDATE_SOCKET,
        crate::orange_reboot::REBOOT_SOCKET,
        crate::platform_service::ORANGE_STORAGE_SOCKET,
    ] {
        assert!(
            listeners.iter().any(|listener| listener == socket),
            "the Orange image ships no socket unit listening on {socket}"
        );
    }
}

#[cfg(all(board_orange, unix))]
#[test]
fn every_orange_request_word_is_one_its_handler_takes() {
    let line = |request: &[u8]| std::str::from_utf8(request).unwrap().trim_end().to_string();
    let request_line: fn(&str) -> String = |word| format!("b\"{word}\\n\"");
    let case_label: fn(&str) -> String = |word| format!("{word})");
    let action_key: fn(&str) -> String = |word| format!("\"{word}\":");
    let handlers = [
        (
            "userpatches/overlay/usr/local/sbin/octessera-device-apply-reboot",
            [
                crate::orange_reboot::USB_GADGET_REQUEST,
                crate::orange_reboot::REBOOT_REQUEST,
                crate::orange_reboot::POWEROFF_REQUEST,
            ]
            .map(line)
            .to_vec(),
            request_line,
        ),
        (
            "userpatches/overlay/usr/local/sbin/octessera-orange-storage-control",
            crate::platform_service::USB_STORAGE_ACTIONS
                .map(str::to_string)
                .to_vec(),
            request_line,
        ),
        (
            "userpatches/overlay/usr/local/sbin/octessera-orange-storage",
            crate::platform_service::USB_STORAGE_ACTIONS
                .map(str::to_string)
                .to_vec(),
            case_label,
        ),
        (
            "tools/device-update/octessera-update",
            crate::device_update::UPDATE_ACTIONS
                .map(str::to_string)
                .to_vec(),
            action_key,
        ),
    ];
    for (handler, words, parsed_form) in handlers {
        let script = repository_file(handler);
        for word in words {
            let literal = parsed_form(&word);
            assert!(
                script.contains(literal.as_str()),
                "{handler} takes no `{literal}` request"
            );
        }
    }
}
