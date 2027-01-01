use super::{NativeOledMode, NativeRunner};

impl NativeRunner {
    pub fn is_canonical_menu_presentation(&self) -> bool {
        self.shown_full_screen_signal().is_none()
            && !self.shows_performance_view()
            && self.is_unobstructed_presentation()
    }

    /// The first board frame: the canonical menu, which a help popup may already cover because
    /// the audio prep lane can report a patch's missing samples before that frame.
    pub fn is_startup_menu_presentation(&self) -> bool {
        self.shown_full_screen_signal().is_none()
            && !self.shows_performance_view()
            && self.is_unobstructed_but_for_help()
    }

    /// Nothing covers a full-screen picture: no modal, overlay, transfer card or pairing.
    pub(super) fn presents_full_screen(&self) -> bool {
        self.is_unobstructed_presentation()
            && self.display.user_data_restore.is_none()
            && self
                .display
                .user_data_transfer
                .as_ref()
                .is_none_or(|transfer| !transfer.visible)
            && self.bluetooth.pairing().is_none()
    }

    /// No splash, dark screen, modal, overlay or runtime error covers the menu or an open
    /// Shape signal view.
    pub(super) fn is_unobstructed_presentation(&self) -> bool {
        self.display.help_popup.is_none() && self.is_unobstructed_but_for_help()
    }

    fn is_unobstructed_but_for_help(&self) -> bool {
        self.display.oled_mode == NativeOledMode::Normal
            && self.display.oled_splash_until.is_none()
            && self.display.confirm_dialog.is_none()
            && self
                .display
                .setup_portal
                .as_ref()
                .is_none_or(|setup| !setup.visible)
            && self.display.usb_sd_transfer_modal.is_none()
            && self.display.system_info_modal.is_none()
            && self.display.hardware_test.is_none()
            && !self.display.aux_mapping_peek_visible
            && self.display.runtime_error_presentation.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::native_menu::NativeMenuAction;

    fn canonical_runner() -> NativeRunner {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.skip_startup_splash();
        runner
    }

    #[test]
    fn canonical_menu_presentation_requires_normal_unobstructed_display() {
        let mut runner = canonical_runner();
        assert!(runner.is_canonical_menu_presentation());

        runner.display.oled_mode = NativeOledMode::Splash;
        assert!(!runner.is_canonical_menu_presentation());
        runner.display.oled_mode = NativeOledMode::Off;
        assert!(!runner.is_canonical_menu_presentation());

        let modal_factories: [fn(&mut NativeRunner); 9] = [
            |runner| {
                runner.display.confirm_dialog = Some(NativeConfirmDialog {
                    title: "Confirm".into(),
                    lines: Vec::new(),
                    options: vec!["Back".into()],
                    cursor: 0,
                    action: NativeMenuAction::NavigateBack,
                    cancel_toast: None,
                    confirm_before_execute: false,
                });
            },
            |runner| {
                runner.display.help_popup = Some(NativeHelpPopup {
                    title: "Help".into(),
                    lines: vec!["Help".into()],
                    caps: Vec::new(),
                    scroll: 0,
                });
            },
            |runner| {
                runner.display.usb_sd_transfer_modal = Some(NativeUsbSdTransferModal {
                    title: "Transfer".into(),
                    lines: vec!["Transfer".into()],
                    start_request: None,
                });
            },
            |runner| {
                runner.display.system_info_modal = Some(NativeSystemInfoModal::loading());
            },
            |runner| {
                runner.display.setup_portal = Some(NativeSetupPortalState {
                    status: RuntimeSetupPortalStatus {
                        phase: RuntimeSetupPortalPhase::Starting,
                        disposition: None,
                        portal_suffix: None,
                        portal_passphrase: None,
                        reboot_required: false,
                        error_code: None,
                    },
                    request_id: None,
                    revision: None,
                    visible: true,
                });
            },
            |runner| {
                runner.display.runtime_error_presentation = Some(NativeRuntimeErrorPresentation {
                    title: "Error".into(),
                    lines: vec!["Error".into()],
                });
            },
            |runner| {
                runner.display.oled_splash_until = Some(runner.display.transients.now());
            },
            |runner| runner.open_hardware_test(),
            |runner| {
                runner.display.ui.fn_held = true;
                runner.display.aux_mapping_peek_visible = true;
            },
        ];
        for (index, install_modal) in modal_factories.into_iter().enumerate() {
            let mut runner = canonical_runner();
            install_modal(&mut runner);
            assert!(!runner.is_canonical_menu_presentation());
            assert_eq!(runner.is_startup_menu_presentation(), index == 1);
        }
    }
}
