//! Landing what waits for Launch At, before any step on the pulse it waits for plays: the presses on the
//! Launch and Rate pages, then a picked page, which so plays whatever they do.

use super::super::algorithm::{LandingRounds, LayerClock, LayerTick, LayerTicks, TickPhase};
use super::super::link_step_span::POSITIONS_PER_PULSE;
use super::super::{NativeRunner, ScanDirection, SyncSource};
use super::{Landed, LaunchAction, PartAction};
use crate::timing_units::note_unit_from_pulses;
use serde_json::Value;

impl NativeRunner {
    /// The pulses all that waits lands on.
    pub(super) fn waited_pulses(&self) -> impl Iterator<Item = u64> + '_ {
        let presses = self.play_live.waiting_presses.iter().flatten().flatten();
        let pages = self.layers.iter().filter_map(|layer| layer.waiting_page);
        presses
            .map(|press| press.pulse)
            .chain(pages.map(|(_, pulse)| pulse))
    }

    /// The earliest pulse something waits for, if the pulse step has reached it.
    pub(in crate::native_runner) fn waited_pulse_reached(&self) -> Option<u64> {
        let reached = |pulse: &u64| *pulse <= self.transport.swung_ppqn_pulse;
        self.waited_pulses().min().filter(reached)
    }

    /// Lands what waits for `pulse` on every layer, before any step there plays: the presses,
    /// then a picked page. The notes that ends stop on `pulse`, after what the layer still had to play before
    /// it; `earlier` is the round of the last step time.
    pub(in crate::native_runner) fn land_what_waits(
        &mut self,
        pulse: u64,
        earlier: Option<u64>,
        layer_ticks: &mut [LayerTicks],
    ) -> Result<(), String> {
        let round = (2 * pulse * POSITIONS_PER_PULSE).max(earlier.map_or(0, |e| e + 2));
        let rest = (self.transport.swung_ppqn_pulse - pulse) as u32;
        self.transport.unplayed_pulse = pulse;
        let mut landed = Landed::default();
        for (index, ticks) in layer_ticks.iter_mut().enumerate() {
            let page = self.layers[index]
                .waiting_page
                .is_some_and(|(_, at)| at == pulse);
            let due = self.play_live.waiting_presses[index]
                .map(|press| press.is_some_and(|press| press.pulse == pulse));
            if !page && due == [false; 2] {
                continue;
            }
            if self.transport.sync_source != SyncSource::External {
                let landing = LandingRounds::Between {
                    after: earlier,
                    before: round,
                };
                self.land_link_events(index, Self::step_landing_limit(pulse), landing, ticks);
            }
            self.transport.step_modulation = true;
            let presses = self.land_presses(index, due, &mut landed);
            if page {
                self.take_up_waiting_page(index);
            }
            self.transport.step_modulation = false;
            presses?;
            ticks.push(LayerTick {
                offset: self.swing_offset_nanos(rest),
                round,
                phase: TickPhase::Drain,
                events: self.take_pending_layer_drain(index),
            });
        }
        if let Some(toast) = landed.toast() {
            self.show_toast(toast);
        }
        Ok(())
    }

    /// Before the transport rewinds while it plays, as an external Start or a resync makes it, all that
    /// waits lands: a new start is a bar.
    pub(in crate::native_runner) fn land_all_before_rewind(&mut self) -> Result<(), String> {
        let mut landed = Landed::default();
        for index in 0..self.layers.len() {
            self.land_presses(index, [true; 2], &mut landed)?;
            self.take_up_waiting_page(index);
        }
        if let Some(toast) = landed.toast() {
            self.show_toast(toast);
        }
        Ok(())
    }

    /// Stop drops the presses that wait, but the settings among them, a page, a rate or a Scan Dir,
    /// come in, as they do while stopped.
    pub(in crate::native_runner) fn settle_what_waits(&mut self) {
        for index in 0..self.layers.len() {
            self.take_up_waiting_page(index);
            let waiting = std::mem::take(&mut self.play_live.waiting_presses[index]);
            for (clock, press) in LayerClock::ALL.into_iter().zip(waiting) {
                match press.map(|press| press.action) {
                    Some(PartAction::Rate(pulses)) => self.land_rate(index, clock, pulses),
                    Some(PartAction::Turn(way)) => self.land_scan_direction(index, way),
                    _ => {}
                }
            }
        }
    }

    /// Lands the `due` presses the parts of layer `index` wait with, the behavior's first. Where both
    /// start over the layer starts like Play, with none of its notes sounding.
    fn land_presses(
        &mut self,
        index: usize,
        due: [bool; 2],
        landed: &mut Landed,
    ) -> Result<(), String> {
        let restarts = |clock: &LayerClock| {
            due[*clock as usize] && self.waiting_action(index, *clock) == Some(PartAction::Restart)
        };
        let parts = self.parts_shown(LaunchAction::RestartLayer, index);
        if parts.iter().all(restarts) {
            self.drain_layer_for_pause(index);
        }
        for clock in LayerClock::ALL {
            let waiting = &mut self.play_live.waiting_presses[index][clock as usize];
            if let Some(press) = waiting.take_if(|_| due[clock as usize]) {
                self.land_press(index, clock, press.action, landed)?;
            }
        }
        self.keep_missing_part_along(index);
        Ok(())
    }

    /// Part `clock` of layer `index` does `action` now.
    pub(super) fn land_press(
        &mut self,
        index: usize,
        clock: LayerClock,
        action: PartAction,
        landed: &mut Landed,
    ) -> Result<(), String> {
        if self.layer_is_empty(index) {
            return Ok(());
        }
        match action {
            PartAction::Pause => {
                // Its notes end but for the live keys, as every layer's do when the transport pauses.
                if self.set_clock_paused(index, clock, true) && clock == self.note_clock(index) {
                    self.drain_layer_for_pause(index);
                }
            }
            PartAction::GoOn => {
                self.set_clock_paused(index, clock, false);
            }
            PartAction::Restart => {
                self.set_clock_paused(index, clock, false);
                match clock {
                    LayerClock::Behavior => self.restart_behavior(index)?,
                    LayerClock::Line => self.start_clock_over(index, clock),
                }
                // Link's dice start over with the part that plays its notes.
                if clock == self.note_clock(index) {
                    self.restart_link_random_stream(index);
                }
            }
            PartAction::Sync => {
                self.set_clock_paused(index, clock, false);
                self.count_from_the_song(index, clock);
            }
            PartAction::Rate(pulses) => self.land_rate(index, clock, pulses),
            PartAction::Turn(direction) => self.land_scan_direction(index, direction),
        }
        let its_own = matches!(action, PartAction::Rate(_) | PartAction::Turn(_));
        let is_the_whole_layer =
            !its_own && self.parts_shown(LaunchAction::PauseLayer, index) == [clock];
        let parts: &[LayerClock] = match is_the_whole_layer {
            true => &LayerClock::ALL,
            false => &[clock],
        };
        landed.note(action, parts, index);
        Ok(())
    }

    fn land_rate(&mut self, index: usize, clock: LayerClock, pulses: u32) {
        let unit = note_unit_from_pulses(pulses);
        match clock {
            LayerClock::Behavior => {
                self.set_layer_step_rate_pulses(index, pulses);
                if index == self.active_layer_index {
                    self.show_value("algorithmStep", &Value::from(unit));
                }
                self.show_launched_setting(&format!("layers.{index}.algorithmStep"), unit);
            }
            LayerClock::Line => {
                self.layers[index].link.scan_unit = unit.into();
                self.count_in_time(index, clock);
                self.show_launched_setting(&format!("layers.{index}.link.scanUnit"), unit);
            }
        }
    }

    /// The line of layer `index` goes on in `direction` from where it is, and where that turns it round
    /// it reads the line it is on again.
    fn land_scan_direction(&mut self, index: usize, direction: ScanDirection) {
        let layer = &mut self.layers[index];
        let before = layer.link.scan_line_strategy();
        layer.link.scan_direction = direction;
        let after = layer.link.scan_line_strategy();
        layer.engine.turn_scan_line_round(&before, &after);
        self.count_on_from_the_line(index);
        self.refresh_layer_link(index);
        let key = format!("layers.{index}.link.scanDirection");
        self.show_launched_setting(&key, direction.wire_name());
    }

    /// Follows a saved setting a press changed as an edit of its menu row does.
    fn show_launched_setting(&mut self, key: &str, value: &str) {
        self.show_value(key, &Value::from(value));
        self.rebase_and_recompose_modulation_key(key);
        self.mark_fast_autosave_dirty();
    }
}
