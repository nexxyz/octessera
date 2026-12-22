//! Refilling the output block the audio output pulls from, and the load status each block
//! reports.
use super::persistent_output::RefillResult;
use super::*;

impl EngineSource {
    pub(super) fn refill(&mut self) {
        self.refill_at(Instant::now());
    }

    pub(super) fn refill_at(&mut self, refill_time: Instant) {
        #[cfg(test)]
        {
            self.refill_generation = self.refill_generation.saturating_add(1);
        }
        let t0 = Instant::now();
        self.timed.clock.observe(refill_time);
        let had_pending = self.pending_load_status_after_fresh;
        let result = match self.worker_state.mode {
            EngineSourceMode::Inline => {
                self.timed.open_window(0, self.block_frames);
                let drained = self.drain_control_events();
                self.refill_inline();
                RefillResult {
                    drained,
                    force_status: false,
                    fresh: true,
                    defer_status: false,
                }
            }
            #[cfg(feature = "routing-tree-executor")]
            EngineSourceMode::RoutingTree => self.refill_routing_tree(),
        };
        self.output_clipped |= self.engine.take_output_clipped();
        self.publish_mirrors();
        self.signal_tap
            .publish_master(&self.buf, self.block_frames, self.sample_rate);
        self.timed.clock.advance(self.block_frames);
        if !self.engine.pending_render_retired_is_empty()
            && self.retirement_storage_can_accept_item()
        {
            let retired = self.engine.take_pending_render_retired();
            self.retire_state(retired);
        }
        let deferred_status_pending = had_pending || result.defer_status;
        let deferred_status_ready = had_pending && result.fresh;
        let force_status = result.force_status;
        if deferred_status_pending {
            self.pending_load_status_after_fresh = true;
        }
        self.idx = 0;
        let elapsed = t0.elapsed().as_secs_f32();
        let block_seconds = (self.block_frames as f32) / (self.sample_rate as f32);
        let ratio = if block_seconds > 0.0 {
            elapsed / block_seconds
        } else {
            0.0
        };
        let engine = &self.engine;
        self.telemetry.observe_block(
            ratio,
            result.drained.control_events,
            result.drained.config_events,
            || {
                let voices = engine.profile_snapshot();
                (voices.active_synth_voices, voices.active_sample_voices)
            },
        );
        if !self.renders_offline {
            self.engine.set_runtime_load_ratio(ratio);
        }
        let status_queued = if deferred_status_pending && !deferred_status_ready && !force_status {
            false
        } else {
            self.report_load_status(force_status || deferred_status_ready, deferred_status_ready)
        };
        if deferred_status_ready && status_queued {
            self.pending_load_status_after_fresh = result.defer_status;
        }
    }

    fn refill_inline(&mut self) {
        if self.engine.is_idle() {
            self.engine.skip_idle_block(self.block_frames);
            self.buf.resize(self.block_frames * OUTPUT_CHANNELS, 0.0);
            self.buf.fill(0.0);
            self.left_buf.clear();
            self.right_buf.clear();
        } else {
            self.engine.render_interleaved_block(
                self.block_frames,
                &mut self.left_buf,
                &mut self.right_buf,
                &mut self.buf,
            );
        }
    }

    fn publish_mirrors(&self) {
        for producer in self.mirror_producers.iter().flatten() {
            producer.publish(&self.buf, self.block_frames);
        }
    }

    fn report_load_status(&mut self, force: bool, acknowledge_send: bool) -> bool {
        let Some(load_tx) = self.load_tx.as_ref() else {
            return false;
        };
        if !force && self.last_load_report.elapsed() < LOAD_REPORT_INTERVAL {
            return false;
        }
        let mut status = self.engine.audio_load_status();
        self.telemetry.apply_to_status(&mut status);
        self.persistent_output.apply_to_status(&mut status);
        status.output_clipped = self.output_clipped;
        let status_queued = load_tx.try_send(status);
        if status_queued {
            self.telemetry.reset_peak();
            self.output_clipped = false;
        }
        if status_queued || !acknowledge_send {
            self.last_load_report = Instant::now();
        }
        status_queued
    }

    pub(super) fn drain_control_events(&mut self) -> DrainedControlEvents {
        let mut controls = control_drain::ControlDrain::new(
            &mut self.control_rx,
            &self.retired_tx,
            self.retired_backlog.as_mut().expect("retired backlog"),
            &mut self.retirement_disconnected,
            &mut self.owner_generations,
            &mut self.emergency_retirement,
            #[cfg(test)]
            self.retired_drop_probe.clone(),
        );
        controls.drain(&mut self.engine, &mut self.timed)
    }
}

impl Iterator for EngineSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.idx >= self.buf.len() {
            self.refill();
        }
        debug_assert_eq!(self.buf.len() % OUTPUT_CHANNELS, 0);
        let v = self.buf.get(self.idx).copied().unwrap_or(0.0);
        self.idx += 1;
        if self.idx.is_multiple_of(OUTPUT_CHANNELS)
            && self.persistent_output.consume_frame()
            && !self.pending_load_status_after_fresh
        {
            self.report_load_status(true, false);
        }
        Some(v)
    }
}
