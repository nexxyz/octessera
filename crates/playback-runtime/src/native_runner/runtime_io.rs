use crate::protocol::{ClockArrival, RunnerMessage, TempoAnchor};
use crate::pulse_stage_profile::PulseStage;
use crate::timing_units::{BAR_PULSES, BEAT_PULSES};

use super::held_keys::KeyEvent;
use super::tick_keys::drop_presses;
use super::{NativeRunner, RoutedMusicalEvents, RuntimeTransportState, SyncSource, TransportFlash};

impl NativeRunner {
    pub(super) fn send_transport_pulse_step(
        &mut self,
        pulses: u32,
        request_snapshot: Option<bool>,
    ) -> Result<Vec<RunnerMessage>, String> {
        crate::pulse_stage_profile::lap(PulseStage::Other);
        let mut out = Vec::new();
        self.append_pending_silence(&mut out);
        if pulses == 0 {
            self.advance_lfo_sub_pulse()?;
            crate::pulse_stage_profile::lap(PulseStage::Modulation);
            let events = self.play_stopped_arp_turns();
            crate::pulse_stage_profile::lap(PulseStage::Arp);
            let retime = self.pending.tempo_anchor.take();
            self.push_pulse_output(&mut out, events, 0, retime);
        }
        self.play_clock_pulses(pulses, &mut out)?;
        if std::mem::take(&mut self.pending.send_waiting_midi_note_offs) {
            out.push(RunnerMessage::SendWaitingMidiNoteOffs);
        }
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
        crate::pulse_stage_profile::lap(PulseStage::Emit);
        self.append_snapshot_and_status(&mut out, request_snapshot.unwrap_or(false))?;
        crate::pulse_stage_profile::lap(PulseStage::Status);
        Ok(out)
    }

    pub(super) fn send_midi_realtime_start(&mut self) -> Result<Vec<RunnerMessage>, String> {
        if self.should_ignore_external_start_stop() || self.playback_start_refused() {
            return self.messages_with_snapshot();
        }
        self.rewind_keeping_live_keys()?;
        self.transport.transport = RuntimeTransportState::Playing;
        self.reach_the_downbeat();
        let now = self.display.transients.now();
        self.display
            .transients
            .trigger_transport_flash(TransportFlash::Measure, now);
        self.start_on_the_downbeat()
    }

    pub(super) fn send_midi_realtime_continue(&mut self) -> Result<Vec<RunnerMessage>, String> {
        if self.should_ignore_external_start_stop()
            || (self.transport.transport != RuntimeTransportState::Playing
                && self.playback_start_refused())
        {
            return self.messages_with_snapshot();
        }
        let was_stopped = self.transport.transport == RuntimeTransportState::Stopped;
        if was_stopped {
            self.rewind_keeping_live_keys()?;
        }
        self.transport.transport = RuntimeTransportState::Playing;
        if was_stopped {
            self.reach_the_downbeat();
            return self.start_on_the_downbeat();
        }
        self.transport.tempo_snap_due = true;
        self.resume_arp_clocks();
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

    /// Play under external Sync waits for the first clock; a toast says when none can come. With
    /// a MIDI In picked, it asks for the port list, whose answer says whether it is plugged in.
    pub(super) fn warn_when_no_clock_can_arrive(&mut self) {
        if self.transport.sync_source != SyncSource::External {
            return;
        }
        if !self.midi.enabled {
            self.show_toast("No clock: MIDI is off");
        } else if !self.audio_io.midi_to_computer {
            match self.midi.input_id {
                None => self.show_toast("No clock: no MIDI In"),
                Some(_) => self
                    .outbox
                    .push_platform_effect(crate::RuntimePlatformEffect::MidiListInputsRequest),
            }
        }
    }

    /// While Play under external Sync still waits for its first clock, a MIDI In port list says
    /// the picked MIDI In is unplugged or failed when the host's last status for it says so.
    pub(super) fn warn_when_the_midi_in_is_down(&mut self) {
        let waiting = self.transport.sync_source == SyncSource::External
            && self.transport.transport == RuntimeTransportState::Playing
            && self.transport.awaiting_external_downbeat
            && self.midi.enabled
            && !self.audio_io.midi_to_computer;
        let picked = self.midi.input_id.is_some();
        if let Some(down) = self.midi_port_reports.in_down.filter(|_| waiting && picked) {
            self.show_toast(down);
        }
    }

    /// Play from stop is pulse 0: every layer plays its first step now, not on the first clock,
    /// after the notes the rewind ended.
    fn play_origin_steps_now(&mut self) -> Result<Vec<RunnerMessage>, String> {
        let events = self.advance_due_layer_ticks()?;
        let mut out = Vec::new();
        self.append_pending_silence(&mut out);
        let anchor = self.pulse_tempo_anchor();
        self.push_pulse_output(&mut out, events, 0, anchor);
        out.extend(self.messages_with_snapshot()?);
        Ok(out)
    }

    pub(super) fn send_midi_realtime_stop(&mut self) -> Result<Vec<RunnerMessage>, String> {
        if self.should_ignore_external_start_stop() {
            return self.messages_with_snapshot();
        }
        self.send_transport_stop()
    }

    /// Stop cuts: every key goes, live ones too, the internal audio and a sample preview are
    /// silenced, and each external MIDI channel that sounded since the last Stop gets All Notes Off.
    pub(super) fn send_transport_stop(&mut self) -> Result<Vec<RunnerMessage>, String> {
        self.stop_cutting_every_sound();
        self.messages_with_snapshot()
    }

    /// Stop's cut, which the next messages carry out: the internal audio goes silent first, and a
    /// drum preview still waiting is dropped, so no hit sounds after the silence or a Panic.
    pub(super) fn stop_cutting_every_sound(&mut self) {
        self.pending.pad_events.clear();
        self.transport.transport = RuntimeTransportState::Stopped;
        self.reset_transport_position();
        self.queue_all_notes_off_for_sounded_midi_channels();
        self.rest_internal_lane_bends();
        self.display.transients.end_sample_preview();
        self.pending.silence_internal_audio = true;
    }

    /// Each clock of the read is measured at its arrival as it plays, as if it came alone; a
    /// read with no arrival arrived now.
    pub(super) fn send_midi_realtime_clock(
        &mut self,
        pulses: u32,
        arrival: Option<ClockArrival>,
    ) -> Result<Vec<RunnerMessage>, String> {
        if !self.midi.enabled || self.transport.sync_source != SyncSource::External {
            return self.clock_status_messages();
        }
        let arrival = arrival.unwrap_or(ClockArrival {
            at: self.display.transients.now(),
            apart: std::time::Duration::ZERO,
        });
        self.play_live.external_clock.start_read(pulses, arrival);
        if self.transport.transport != RuntimeTransportState::Playing {
            while self.observe_next_external_clock().is_some() {}
            return self.clock_status_messages();
        }
        let out = self.send_external_clock_pulses(pulses);
        while self.observe_next_external_clock().is_some() {}
        out
    }

    fn send_external_clock_pulses(&mut self, pulses: u32) -> Result<Vec<RunnerMessage>, String> {
        if pulses == 0 {
            return self.clock_status_messages();
        }
        let mut remaining = pulses;
        let mut out = Vec::new();
        self.append_pending_silence(&mut out);
        if self.transport.awaiting_external_downbeat {
            self.transport.awaiting_external_downbeat = false;
            // A resync armed while the downbeat waited lands on it, which already starts the bar.
            self.transport.pending_resync = false;
            remaining -= 1;
            self.observe_next_external_clock();
            // A swing set while Start waited comes in with the first beat, and a Step Rate or Scan Unit
            // sets the length of the first step.
            self.transport.applied_swing = self.swing();
            self.transport.swing_before = (0, self.transport.applied_swing);
            self.reach_the_downbeat();
            let events = self.advance_due_layer_ticks()?;
            let anchor = self.pulse_tempo_anchor();
            self.push_pulse_output(&mut out, events, 0, anchor);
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
                    self.play_clock_pulses(before_boundary, &mut out)?;
                    out.extend(self.clock_status_messages()?);
                    remaining -= before_boundary;
                    continue;
                }

                remaining -= 1;
                let at = self.observe_next_external_clock().unwrap_or(0);
                self.rewind_keeping_live_keys()?;
                self.reach_the_downbeat();
                let events = self.advance_due_layer_ticks()?;
                let anchor = self.pulse_tempo_anchor();
                self.push_pulse_output(&mut out, events, at, anchor);
                out.extend(self.clock_status_messages()?);
                continue;
            }

            self.play_clock_pulses(remaining, &mut out)?;
            out.extend(self.clock_status_messages()?);
            remaining = 0;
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
        !self.midi.enabled || !self.midi.respond_to_start_stop
    }
}

impl NativeRunner {
    /// Plays a clock read of `pulses` one pulse at a time, as that many reads of one pulse would,
    /// each pulse's output placed at its own time after the read's stamp, its first pulse's: on
    /// the internal clock one pulse apart; on an external clock at its clock's arrival.
    /// An internal read that catches up more than a beat, as a long stall leaves it, resumes in
    /// time: each pulse before its last is past, so it moves everything on and plays its
    /// releases, but strikes nothing. An external clock counts from its own arrival, so only one
    /// that arrived more than a beat ago is past the same way, and a backlog's last beat strikes.
    fn play_clock_pulses(
        &mut self,
        pulses: u32,
        out: &mut Vec<RunnerMessage>,
    ) -> Result<(), String> {
        if pulses > 0 && self.transport.transport == RuntimeTransportState::Playing {
            self.advance_transport_indicators(pulses);
        }
        let pulse_nanos = match self.transport.sync_source {
            SyncSource::External => 0.0,
            SyncSource::Internal => 60e9 / (BEAT_PULSES as f64 * self.clock_bpm()),
        };
        let missed = self.transport.sync_source == SyncSource::Internal
            && u64::from(pulses.saturating_sub(1)) > BEAT_PULSES;
        for pulse in 0..pulses {
            let arrived = self.observe_next_external_clock();
            self.transport.current_ppqn_pulse = self.transport.current_ppqn_pulse.saturating_add(1);
            let mut events = self.advance_algorithm()?;
            events.extend(self.play_stopped_arp_turns());
            crate::pulse_stage_profile::lap(PulseStage::Arp);
            if missed && pulse + 1 < pulses || self.external_clock_a_beat_behind() {
                let strike_nothing = |events: &mut RoutedMusicalEvents| {
                    drop_presses(&mut events.keys, KeyEvent::is_control, |key| {
                        matches!(key, KeyEvent::Press(..))
                    })
                };
                strike_nothing(&mut events);
                let swung = &mut self.transport.swung_events;
                swung
                    .iter_mut()
                    .for_each(|(_, events)| strike_nothing(events));
            }
            let at = arrived.unwrap_or((f64::from(pulse) * pulse_nanos).round() as u64);
            let anchor = self.pulse_tempo_anchor();
            self.push_pulse_output(out, events, at, anchor);
        }
        Ok(())
    }

    /// Pushes a pulse's output `at` nanos after the stamp, with its tempo anchor. A drain during
    /// the step (a binding changing a scan setting) ends its notes before the step's own notes
    /// start.
    fn push_pulse_output(
        &mut self,
        out: &mut Vec<RunnerMessage>,
        events: RoutedMusicalEvents,
        at: u64,
        anchor: Option<TempoAnchor>,
    ) {
        if at != 0 {
            out.push(RunnerMessage::SequencedOffset { nanos: at });
        }
        if let Some(anchor) = anchor {
            out.push(RunnerMessage::TempoAnchor { anchor });
        }
        self.append_music_first_audio_commands(out);
        self.append_pending_transpose_note_offs(out);
        self.push_routed_events(out, events, at);
        crate::pulse_stage_profile::lap(PulseStage::Emit);
    }

    /// Pushes a pulse's events, whose keys have landed, `at` nanos after the stamp, then each swung
    /// group after an offset marker.
    fn push_routed_events(
        &mut self,
        out: &mut Vec<RunnerMessage>,
        mut events: RoutedMusicalEvents,
        at: u64,
    ) {
        self.play_landed_keys(&mut events);
        #[cfg(feature = "profiling")]
        let mut sounded = events.audio.len() + events.midi.len();
        self.push_event_messages(out, events);
        let swung = std::mem::take(&mut self.transport.swung_events);
        if swung.is_empty() && at == 0 {
            #[cfg(feature = "profiling")]
            crate::pulse_stage_profile::note_pulse_events(sounded);
            return;
        }
        for (nanos, mut events) in swung {
            self.play_landed_keys(&mut events);
            #[cfg(feature = "profiling")]
            {
                sounded += events.audio.len() + events.midi.len();
            }
            out.push(RunnerMessage::SequencedOffset { nanos: at + nanos });
            self.push_event_messages(out, events);
        }
        out.push(RunnerMessage::SequencedOffset { nanos: 0 });
        #[cfg(feature = "profiling")]
        crate::pulse_stage_profile::note_pulse_events(sounded);
    }

    /// Every event leaves through here, so a waiting silence or Panic always goes out before it.
    pub(super) fn push_event_messages(
        &mut self,
        out: &mut Vec<RunnerMessage>,
        events: RoutedMusicalEvents,
    ) {
        if events.is_empty() {
            return;
        }
        self.append_pending_silence(out);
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
        if !events.pads.is_empty() {
            out.push(RunnerMessage::PadEvents {
                events: events.pads,
            });
        }
    }
}
