use super::*;
use crate::tests::support::FakeHost;
use crate::{
    HostAdapter, MusicalEvent, PlaybackRuntime, RuntimeAdapterError, RuntimeAudioCommand,
    RuntimePlatformRequest,
};

/// Answers a preset save as the desktop store does: a plain result the runtime identifies.
#[derive(Default)]
struct DesktopStoreHost {
    inner: FakeHost,
    hold_preset_save: bool,
    held_preset_save: Option<RuntimePlatformRequest>,
}

impl HostAdapter for DesktopStoreHost {
    fn handle_tempo_anchor(
        &mut self,
        _anchor: &crate::protocol::TempoAnchor,
        _at: Option<std::time::Instant>,
    ) -> Result<(), crate::protocol::RuntimeAdapterError> {
        Ok(())
    }

    fn handle_musical_event(
        &mut self,
        event: &MusicalEvent,
        at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.inner.handle_musical_event(event, at)
    }

    fn handle_platform_effect(
        &mut self,
        request: &RuntimePlatformRequest,
    ) -> Result<Vec<HostMessage>, RuntimeAdapterError> {
        let RuntimePlatformEffect::StoreSavePreset { name, .. } = &request.effect else {
            return self.inner.handle_platform_effect(request);
        };
        if self.hold_preset_save {
            self.held_preset_save = Some(request.clone());
            return Ok(vec![]);
        }
        Ok(vec![HostMessage::RuntimeResult {
            result: saved(name),
        }])
    }

    fn handle_audio_command(
        &mut self,
        command: &RuntimeAudioCommand,
    ) -> Result<(), RuntimeAdapterError> {
        self.inner.handle_audio_command(command)
    }

    fn handle_midi_message(
        &mut self,
        bytes: &[u8],
        at: Option<std::time::Instant>,
    ) -> Result<(), RuntimeAdapterError> {
        self.inner.handle_midi_message(bytes, at)
    }

    fn silence_internal_audio(&mut self) -> Result<(), RuntimeAdapterError> {
        self.inner.silence_internal_audio()
    }

    fn panic_external_midi(&mut self) -> Result<(), RuntimeAdapterError> {
        self.inner.panic_external_midi()
    }
}

fn saved(name: &str) -> RuntimeStoreResult {
    RuntimeStoreResult::SavePresetResult {
        name: name.into(),
        outcome: "created".into(),
    }
}

fn desktop_runner() -> (PlaybackRuntime, NativeRunner) {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::desktop_default_config())
        .unwrap();
    runner.skip_startup_splash();
    assert!(!runner.auto_save_default);
    (
        PlaybackRuntime::new(crate::RuntimeConfig::default()),
        runner,
    )
}

fn press_main(
    runtime: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    host: &mut DesktopStoreHost,
) {
    runtime
        .dispatch_host_message(
            HostMessage::DeviceInput {
                input: json!({ "type": "encoder_press", "id": "main" }),
                request_snapshot: Some(false),
            },
            runner,
            host,
        )
        .unwrap();
}

fn save_as(runtime: &mut PlaybackRuntime, runner: &mut NativeRunner, host: &mut DesktopStoreHost) {
    runner.patch_store.preset_draft_name = "Jam A".into();
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("preset.saveAs.save"));
    press_main(runtime, runner, host);
    runner.display.confirm_dialog.as_mut().unwrap().cursor = 1;
    press_main(runtime, runner, host);
}

#[test]
fn desktop_save_as_with_auto_save_off_marks_the_patch_saved() {
    let (mut runtime, mut runner) = desktop_runner();
    let mut host = DesktopStoreHost::default();
    runner.mark_config_dirty();

    save_as(&mut runtime, &mut runner, &mut host);

    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Saved Jam A")
    );
    assert!(!runner.config_dirty);
}

#[test]
fn desktop_save_as_keeps_a_patch_edit_made_after_the_request_unsaved() {
    let (mut runtime, mut runner) = desktop_runner();
    let mut host = DesktopStoreHost {
        hold_preset_save: true,
        ..DesktopStoreHost::default()
    };
    runner.mark_config_dirty();

    save_as(&mut runtime, &mut runner, &mut host);
    let request = host.held_preset_save.take().expect("preset save request");
    runner.mark_config_dirty();
    runtime
        .dispatch_host_message(
            HostMessage::RuntimeResult {
                result: saved("Jam A").with_identity(request.request_id, request.revision),
            },
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Saved Jam A")
    );
    assert!(runner.config_dirty);
}
