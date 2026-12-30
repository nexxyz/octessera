use crate::protocol::{RunnerMessage, RuntimePlatformEffect, RuntimeStatus, RuntimeStatusState};

use super::super::restart_settings::DefaultSaveScope;
use super::super::{NativeOledMode, NativeRunner, RoutedMusicalEvents};

impl NativeRunner {
    pub(in crate::native_runner) fn append_music_first_audio_commands(
        &mut self,
        messages: &mut Vec<RunnerMessage>,
    ) {
        if !self.pending.presentation_deferred {
            return;
        }
        self.queue_audio_config_if_changed();
        if self.outbox.has_audio_commands() {
            messages.push(RunnerMessage::AudioCommands {
                commands: self.outbox.drain_audio_commands(),
            });
        }
    }

    pub(in crate::native_runner) fn status(&self) -> RuntimeStatus {
        RuntimeStatus {
            state: RuntimeStatusState::Running,
            transport: self.transport.transport.clone(),
            current_ppqn_pulse: self.transport.current_ppqn_pulse,
            pending_resync: self.transport.pending_resync,
            sync_source: self.transport.sync_source.clone(),
            message: None,
            error: None,
        }
    }

    pub fn messages_with_snapshot(&mut self) -> Result<Vec<RunnerMessage>, String> {
        let now = self.display.transients.now();
        self.display.transients.advance(now);
        if self.pending.presentation_deferred
            && self.transport.transport == super::super::RuntimeTransportState::Playing
        {
            if !self.pending.suppress_snapshot_response {
                self.display.transients.mark_presentation_due();
            }
            return self.messages_without_presentation();
        }
        if self.pending.suppress_snapshot_response {
            return self.messages_without_snapshot();
        }
        self.messages_with_snapshot_response()
    }

    pub(in crate::native_runner) fn clock_status_messages(
        &mut self,
    ) -> Result<Vec<RunnerMessage>, String> {
        if self.pending.presentation_deferred
            && self.transport.transport == super::super::RuntimeTransportState::Playing
        {
            self.display
                .transients
                .advance(self.display.transients.now());
            return self.messages_without_presentation();
        }
        self.messages_with_snapshot()
    }

    pub(in crate::native_runner) fn messages_with_forced_snapshot(
        &mut self,
    ) -> Result<Vec<RunnerMessage>, String> {
        let suppress_snapshot_response = self.pending.suppress_snapshot_response;
        self.pending.suppress_snapshot_response = false;
        let result = self.messages_with_snapshot_response();
        self.pending.suppress_snapshot_response = suppress_snapshot_response;
        result
    }

    fn messages_with_snapshot_response(&mut self) -> Result<Vec<RunnerMessage>, String> {
        if self.pending.presentation_deferred
            && self.transport.transport == super::super::RuntimeTransportState::Playing
        {
            self.display.transients.mark_presentation_due();
            return self.messages_without_presentation();
        }
        let now = self.display.transients.now();
        self.display.transients.advance(now);
        self.advance_presentation_state();
        if self.display.oled_mode == NativeOledMode::Splash
            && self.display.oled_splash_text == super::super::OLED_STARTUP_SPLASH_KEY
        {
            self.display.startup_splash_presented = true;
        }
        let snapshot = self.next_snapshot()?;
        self.display.transients.acknowledge_snapshot_pending();
        let (persistence_effects, _) = self.pending_persistence_effects();
        let mut messages = Vec::with_capacity(5);
        self.append_pending_silence(&mut messages);
        self.append_pending_transpose_note_offs(&mut messages);
        self.append_pending_pad_events(&mut messages);
        self.append_pending_tempo_anchor(&mut messages);
        for effect in persistence_effects {
            messages.push(RunnerMessage::PlatformEffects {
                effects: vec![effect],
            });
        }
        if std::mem::take(&mut self.pending.send_waiting_midi_note_offs) {
            messages.push(RunnerMessage::SendWaitingMidiNoteOffs);
        }
        if self.outbox.has_platform_effects() {
            messages.push(RunnerMessage::PlatformEffects {
                effects: self.outbox.drain_platform_effects(),
            });
        }
        if self.outbox.has_audio_commands() {
            messages.push(RunnerMessage::AudioCommands {
                commands: self.outbox.drain_audio_commands(),
            });
        }
        messages.extend([
            RunnerMessage::Snapshot { snapshot },
            RunnerMessage::RuntimeStatus {
                status: self.status(),
            },
        ]);
        Ok(messages)
    }

    pub(in crate::native_runner) fn pending_persistence_effects(
        &mut self,
    ) -> (Vec<RuntimePlatformEffect>, bool) {
        if self.pending.external_autosave_deferred {
            return (Vec::new(), false);
        }
        let restore_blocks_config_writes = self.restore_blocks_config_writes();
        let autosave_pending = self.pending.pending_autosave_payload_due_at.is_some();
        let backup_due = !restore_blocks_config_writes
            && self.config_dirty
            && self.rolling_backups
            && !autosave_pending
            && self
                .patch_store
                .last_backup_save_at
                .map(|last| last.elapsed() >= std::time::Duration::from_secs(300))
                .unwrap_or(true);
        let save_pending = self.restart_settings.has_pending_write()
            || self
                .pending
                .pending_save_revision
                .zip(self.dirty_revision)
                .is_some_and(|(pending, dirty)| pending == dirty);
        let autosave_due = self.auto_save_default
            && !restore_blocks_config_writes
            && self.config_dirty
            && !autosave_pending
            && !save_pending
            && !self.restart_settings.is_editing();
        let payload = if autosave_due || backup_due {
            match super::super::system_persistence::SystemPersistenceState::patch_document(self) {
                Ok(payload) => Some(payload),
                Err(error) => {
                    let operation = if autosave_due {
                        crate::RuntimeOperation::StoreSaveDefault
                    } else {
                        crate::RuntimeOperation::StoreSaveBackup
                    };
                    let _ = self.present_patch_persistence_error(operation, error);
                    return (Vec::new(), true);
                }
            }
        } else {
            None
        };
        let mut effects = Vec::with_capacity(2);
        if autosave_due {
            let autosave_payload = payload.clone().expect("autosave payload");
            if self.register_default_write(autosave_payload, DefaultSaveScope::Autosave) {
                self.pending.pending_save_revision = Some(self.config_revision);
                effects.push(RuntimePlatformEffect::StoreSaveDefault {
                    payload: payload.clone().expect("autosave payload"),
                    mode: Some(crate::DefaultSaveMode::Deferred),
                });
            }
        }
        if backup_due {
            self.patch_store.last_backup_save_at = Some(std::time::Instant::now());
            effects.push(RuntimePlatformEffect::StoreSaveBackup {
                payload: payload.expect("backup payload"),
            });
        }
        (effects, false)
    }

    pub(in crate::native_runner) fn messages_without_snapshot(
        &mut self,
    ) -> Result<Vec<RunnerMessage>, String> {
        if self.pending.presentation_deferred
            && self.transport.transport == super::super::RuntimeTransportState::Playing
        {
            return self.messages_without_presentation();
        }
        self.queue_audio_config_if_changed();
        let mut messages = self.drain_pending_output();
        self.append_snapshot_and_status(&mut messages, false)?;
        Ok(messages)
    }

    pub(in crate::native_runner) fn append_snapshot_and_status(
        &mut self,
        messages: &mut Vec<RunnerMessage>,
        requested: bool,
    ) -> Result<(), String> {
        let now = self.display.transients.now();
        self.display.transients.advance(now);
        if self.pending.presentation_deferred
            && self.transport.transport == super::super::RuntimeTransportState::Playing
        {
            if requested {
                self.display.transients.mark_presentation_due();
            }
            messages.push(RunnerMessage::RuntimeStatus {
                status: self.status(),
            });
            return Ok(());
        }
        let pending = self.display.transients.snapshot_pending();
        if requested || pending {
            self.advance_presentation_state();
            let snapshot = self.capture_scene_with_changed_audio()?.into_snapshot();
            self.display.transients.acknowledge_snapshot_pending();
            messages.push(RunnerMessage::Snapshot { snapshot });
        }
        messages.push(RunnerMessage::RuntimeStatus {
            status: self.status(),
        });
        Ok(())
    }

    pub(in crate::native_runner) fn messages_without_presentation(
        &mut self,
    ) -> Result<Vec<RunnerMessage>, String> {
        self.queue_audio_config_if_changed();
        let mut messages = self.drain_pending_output();
        messages.push(RunnerMessage::RuntimeStatus {
            status: self.status(),
        });
        Ok(messages)
    }

    fn drain_pending_output(&mut self) -> Vec<RunnerMessage> {
        let mut messages = Vec::with_capacity(4);
        self.append_pending_silence(&mut messages);
        self.append_pending_transpose_note_offs(&mut messages);
        self.append_pending_pad_events(&mut messages);
        self.append_pending_tempo_anchor(&mut messages);
        if std::mem::take(&mut self.pending.send_waiting_midi_note_offs) {
            messages.push(RunnerMessage::SendWaitingMidiNoteOffs);
        }
        if self.outbox.has_platform_effects() {
            messages.push(RunnerMessage::PlatformEffects {
                effects: self.outbox.drain_platform_effects(),
            });
        }
        if self.outbox.has_audio_commands() {
            messages.push(RunnerMessage::AudioCommands {
                commands: self.outbox.drain_audio_commands(),
            });
        }
        messages
    }

    /// Stop's silence goes first, and a waiting Panic, as a patch load or Wi-Fi Setup sends,
    /// right after: the host's Panic silences the internal audio too, and a silence drops every
    /// engine event queued before it, such as the bends the Panic puts back at center.
    pub(in crate::native_runner) fn append_pending_silence(
        &mut self,
        messages: &mut Vec<RunnerMessage>,
    ) {
        if std::mem::take(&mut self.pending.silence_internal_audio) {
            messages.push(RunnerMessage::SilenceInternalAudio);
        }
        if let Some(panic) = self.outbox.take_midi_panic() {
            messages.push(RunnerMessage::PlatformEffects {
                effects: vec![panic],
            });
        }
    }

    pub(in crate::native_runner) fn append_pending_transpose_note_offs(
        &mut self,
        messages: &mut Vec<RunnerMessage>,
    ) {
        let events = std::mem::take(&mut self.pending_note_offs);
        self.push_event_messages(messages, events);
    }

    fn append_pending_pad_events(&mut self, messages: &mut Vec<RunnerMessage>) {
        if !self.pending.pad_events.is_empty() {
            messages.push(RunnerMessage::PadEvents {
                events: std::mem::take(&mut self.pending.pad_events),
            });
        }
    }

    /// A retime's tempo anchor sent outside a pulse.
    fn append_pending_tempo_anchor(&mut self, messages: &mut Vec<RunnerMessage>) {
        if let Some(anchor) = self.pending.tempo_anchor.take() {
            messages.push(RunnerMessage::TempoAnchor { anchor });
        }
    }

    pub(in crate::native_runner) fn messages_with_effects(
        &mut self,
        effects: Vec<RuntimePlatformEffect>,
    ) -> Result<Vec<RunnerMessage>, String> {
        let effects = effects
            .into_iter()
            .map(|effect| self.outbox.stamp_platform_effect(effect))
            .collect::<Vec<_>>();
        if effects
            .iter()
            .any(|effect| matches!(effect, RuntimePlatformEffect::AudioCommand { .. }))
        {
            let mut messages = self.messages_with_snapshot()?;
            messages.push(RunnerMessage::PlatformEffects { effects });
            return Ok(messages);
        }
        let mut messages = vec![RunnerMessage::PlatformEffects { effects }];
        messages.extend(self.messages_with_snapshot()?);
        Ok(messages)
    }

    pub(in crate::native_runner) fn messages_with_input_result(
        &mut self,
        result: platform_core::NativeInputResult,
    ) -> Result<Vec<RunnerMessage>, String> {
        self.messages_with_layer_input_result(self.active_layer_index, result)
    }

    /// Routes an input result of `layer_index` through that layer's Link, active or not.
    pub(in crate::native_runner) fn messages_with_layer_input_result(
        &mut self,
        layer_index: usize,
        result: platform_core::NativeInputResult,
    ) -> Result<Vec<RunnerMessage>, String> {
        let mut messages = self.layer_input_result_messages(layer_index, result)?;
        messages.extend(self.messages_with_snapshot()?);
        Ok(messages)
    }

    /// The sound of an input result of `layer_index`, routed through that layer's Link, without
    /// a snapshot.
    pub(in crate::native_runner) fn layer_input_result_messages(
        &mut self,
        layer_index: usize,
        result: platform_core::NativeInputResult,
    ) -> Result<Vec<RunnerMessage>, String> {
        let events = self.input_result_events(layer_index, result)?;
        Ok(self.input_event_messages(events))
    }

    /// What an input result of `layer_index` plays through that layer's Link.
    pub(in crate::native_runner) fn input_result_events(
        &mut self,
        layer_index: usize,
        result: platform_core::NativeInputResult,
    ) -> Result<RoutedMusicalEvents, String> {
        // The drain's releases end what sounds and leave the pools to the keys it moved, as at a step.
        let mut events = self.take_layer_drain(layer_index);
        events.extend(self.play_through_arp(layer_index, Vec::new(), self.arp_now()));
        events.extend(self.end_waiting_link_offs(layer_index, result.waiting_offs)?);
        let span = self.layer_rest_of_step(layer_index);
        // A press modulates only where it plays a note, by the event that note took.
        let (played, pressed) = self.play_live_tiles(layer_index, &result.live_tiles, span);
        events.extend(played);
        // As at a step, the press's modulation lands after its notes, so a drain it reaches waits
        // for the layer's next step or press and ends the press's notes too.
        self.apply_step_modulation(vec![(layer_index, pressed)]);
        self.sound_keys(&mut events);
        Ok(events)
    }

    /// Sends what an input played, as `input_result_events` gave it.
    pub(in crate::native_runner) fn input_event_messages(
        &mut self,
        events: RoutedMusicalEvents,
    ) -> Vec<RunnerMessage> {
        let mut messages = Vec::new();
        self.append_music_first_audio_commands(&mut messages);
        // Note-offs an edit or drain queued earlier go out before the press's notes.
        self.append_pending_transpose_note_offs(&mut messages);
        if !events.is_empty() {
            let now = self.display.transients.now();
            self.display.transients.trigger_event_dot(now);
            self.push_event_messages(&mut messages, events);
        }
        messages
    }

    pub(in crate::native_runner) fn messages_with_routed_events(
        &mut self,
        mut events: RoutedMusicalEvents,
    ) -> Result<Vec<RunnerMessage>, String> {
        self.sound_keys(&mut events);
        let mut messages = Vec::new();
        self.append_music_first_audio_commands(&mut messages);
        if !events.is_empty() {
            let now = self.display.transients.now();
            self.display.transients.trigger_event_dot(now);
            self.push_event_messages(&mut messages, events);
        }
        Ok(messages)
    }
}
