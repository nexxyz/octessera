use crate::protocol::RunnerMessage;
use crate::timing_units::BAR_PULSES;

use super::{NativeRunner, RoutedMusicalEvents, RuntimeTransportState, SyncSource, TransportFlash};

impl NativeRunner {
    pub(super) fn send_transport_pulse_step(
        &mut self,
        pulses: u32,
        request_snapshot: Option<bool>,
    ) -> Result<Vec<RunnerMessage>, String> {
        self.transport.current_ppqn_pulse = self
            .transport
            .current_ppqn_pulse
            .saturating_add(pulses as u64);
        let mut out = Vec::new();
        if pulses == 0 {
            self.advance_lfo_sub_pulse()?;
        }
        let mut events = self.advance_algorithm(pulses)?;
        events.extend(self.play_stopped_arp_turns());
        self.append_music_first_audio_commands(&mut out);
        // A drain during the step (a binding changing a scan setting) ends its notes before the
        // step's own notes start.
        self.append_pending_transpose_note_offs(&mut out);
        self.push_routed_events(&mut out, events);
        if self.outbox.has_platform_effects() {
            out.push(RunnerMessage::PlatformEffects {
                effects: self.outbox.drain_platform_effects(),
            });
        }
        if self.outbox.has_audio_commands() {
            out.push(RunnerMessage::AudioCommands {
                commands: self.outbox.drain_audio_commands(),
            });
        }
        self.append_snapshot_and_status(&mut out, request_snapshot.unwrap_or(false))?;
        Ok(out)
    }

    pub(super) fn send_midi_realtime_start(&mut self) -> Result<Vec<RunnerMessage>, String> {
        if self.should_ignore_external_start_stop() {
            return self.messages_with_snapshot();
        }
        if self.transport.transport == RuntimeTransportState::Stopped {
            self.rewind_keeping_live_keys();
        } else {
            self.reset_transport_position();
        }
        self.transport.transport = RuntimeTransportState::Playing;
        self.prime_layer_origins();
        let now = self.display.transients.now();
        self.display
            .transients
            .trigger_transport_flash(TransportFlash::Measure, now);
        self.start_on_the_downbeat()
    }

    pub(super) fn send_midi_realtime_continue(&mut self) -> Result<Vec<RunnerMessage>, String> {
        if self.should_ignore_external_start_stop() {
            return self.messages_with_snapshot();
        }
        let was_stopped = self.transport.transport == RuntimeTransportState::Stopped;
        self.transport.transport = RuntimeTransportState::Playing;
        if was_stopped {
            self.prime_layer_origins();
            return self.start_on_the_downbeat();
        }
        self.messages_with_snapshot()
    }

    /// The downbeat is pulse 0: on the internal clock it is now; on an external clock it is the
    /// first clock after Start.
    pub(super) fn start_on_the_downbeat(&mut self) -> Result<Vec<RunnerMessage>, String> {
        if self.transport.sync_source == SyncSource::External {
            self.transport.awaiting_external_downbeat = true;
            return self.messages_with_snapshot();
        }
        self.play_origin_steps_now()
    }

    /// Play from stop is pulse 0: the primed sequencer steps sound now, not on the first tick,
    /// after the notes the rewind ended.
    fn play_origin_steps_now(&mut self) -> Result<Vec<RunnerMessage>, String> {
        let events = self.advance_due_layer_ticks(1)?;
        let mut out = Vec::new();
        self.append_music_first_audio_commands(&mut out);
        self.append_pending_transpose_note_offs(&mut out);
        self.push_routed_events(&mut out, events);
        out.extend(self.messages_with_snapshot()?);
        Ok(out)
    }

    pub(super) fn send_midi_realtime_stop(&mut self) -> Result<Vec<RunnerMessage>, String> {
        if self.should_ignore_external_start_stop() {
            return self.messages_with_snapshot();
        }
        self.transport.transport = RuntimeTransportState::Stopped;
        self.rewind_keeping_live_keys();
        self.queue_all_notes_off_for_sounded_midi_channels();
        self.messages_with_snapshot()
    }

    pub(super) fn send_transport_stop(&mut self) -> Result<Vec<RunnerMessage>, String> {
        self.transport.transport = RuntimeTransportState::Stopped;
        self.rewind_keeping_live_keys();
        self.queue_all_notes_off_for_sounded_midi_channels();
        self.messages_with_snapshot()
    }

    pub(super) fn send_midi_realtime_clock(
        &mut self,
        pulses: u32,
    ) -> Result<Vec<RunnerMessage>, String> {
        if !self.midi.enabled
            || self.transport.sync_source != SyncSource::External
            || !self.midi.clock_in_enabled
        {
            return self.clock_status_messages();
        }
        self.observe_external_clock_tempo(pulses);
        if self.transport.transport != RuntimeTransportState::Playing {
            return self.clock_status_messages();
        }
        self.send_external_clock_pulses(pulses)
    }

    fn send_external_clock_pulses(&mut self, pulses: u32) -> Result<Vec<RunnerMessage>, String> {
        if pulses == 0 {
            return self.clock_status_messages();
        }
        let mut remaining = pulses;
        let mut out = Vec::new();
        if self.transport.awaiting_external_downbeat {
            self.transport.awaiting_external_downbeat = false;
            remaining -= 1;
            // A Step Rate or Scan Unit set while Start waited sets the length of the first step.
            self.prime_layer_origins();
            let events = self.advance_due_layer_ticks(1)?;
            self.append_music_first_audio_commands(&mut out);
            self.append_pending_transpose_note_offs(&mut out);
            self.push_routed_events(&mut out, events);
            out.extend(self.clock_status_messages()?);
        }
        while remaining > 0 {
            if self.transport.pending_resync {
                let until_boundary = BAR_PULSES - (self.transport.current_ppqn_pulse % BAR_PULSES);
                let before_boundary = remaining.min(
                    u32::try_from(until_boundary.saturating_sub(1))
                        .expect("PPQN boundary fits u32"),
                );
                if before_boundary > 0 {
                    self.transport.current_ppqn_pulse = self
                        .transport
                        .current_ppqn_pulse
                        .saturating_add(u64::from(before_boundary));
                    let events = self.advance_algorithm(before_boundary)?;
                    self.append_music_first_audio_commands(&mut out);
                    self.append_pending_transpose_note_offs(&mut out);
                    self.push_routed_events(&mut out, events);
                    out.extend(self.clock_status_messages()?);
                    remaining -= before_boundary;
                    continue;
                }

                remaining -= 1;
                self.reset_transport_position();
                self.prime_layer_origins();
                self.append_pending_transpose_note_offs(&mut out);
                let events = self.advance_due_layer_ticks(1)?;
                self.append_music_first_audio_commands(&mut out);
                self.push_routed_events(&mut out, events);
                out.extend(self.clock_status_messages()?);
                continue;
            }

            let chunk = remaining;
            self.transport.current_ppqn_pulse = self
                .transport
                .current_ppqn_pulse
                .saturating_add(u64::from(chunk));
            let events = self.advance_algorithm(chunk)?;
            self.append_music_first_audio_commands(&mut out);
            self.append_pending_transpose_note_offs(&mut out);
            self.push_routed_events(&mut out, events);
            out.extend(self.clock_status_messages()?);
            remaining -= chunk;
        }
        Ok(out)
    }

    pub(super) fn send_runtime_result(
        &mut self,
        result: crate::protocol::RuntimeStoreResult,
    ) -> Result<Vec<RunnerMessage>, String> {
        let had_runtime_error = self.display.runtime_error_presentation.is_some();
        let save_flash_serial = self.display.auto_save_flash_serial;
        let operation = result.operation();
        let succeeded = result.error_facts().is_none();
        self.apply_store_result(result)?;
        self.continue_patch_load_after_save(&operation, succeeded);
        if self.pending.presentation_deferred {
            if !had_runtime_error && self.display.runtime_error_presentation.is_some() {
                self.require_synchronous_action_presentation();
                self.messages_with_snapshot()
            } else {
                if self.display.auto_save_flash_serial != save_flash_serial {
                    self.display.transients.mark_presentation_due();
                }
                self.messages_without_presentation()
            }
        } else {
            self.messages_with_snapshot()
        }
    }

    fn should_ignore_external_start_stop(&self) -> bool {
        !self.midi.enabled
            || (self.transport.sync_source == SyncSource::External
                && (!self.midi.clock_in_enabled || !self.midi.respond_to_start_stop))
    }
}

impl NativeRunner {
    /// Pushes this pulse step's events, then each swung group after an offset marker.
    fn push_routed_events(
        &mut self,
        out: &mut Vec<RunnerMessage>,
        mut events: RoutedMusicalEvents,
    ) {
        self.sound_keys(&mut events);
        push_event_messages(out, events);
        let swung = std::mem::take(&mut self.transport.swung_events);
        if swung.is_empty() {
            return;
        }
        for (nanos, mut events) in swung {
            self.sound_keys(&mut events);
            out.push(RunnerMessage::SequencedOffset { nanos });
            push_event_messages(out, events);
        }
        out.push(RunnerMessage::SequencedOffset { nanos: 0 });
    }
}

pub(super) fn push_event_messages(out: &mut Vec<RunnerMessage>, events: RoutedMusicalEvents) {
    if !events.audio.is_empty() {
        out.push(RunnerMessage::MusicalEvents {
            events: events.audio,
        });
    }
    if !events.midi.is_empty() {
        out.push(RunnerMessage::MidiEvents {
            events: events.midi,
        });
    }
    if !events.tiles.is_empty() {
        out.push(RunnerMessage::TileHits { hits: events.tiles });
    }
}
