//! The two clocks of a layer, which know nothing of each other: Step Rate moves its behavior, and
//! while it scans Scan Unit moves its scan line, which reads the tiles as they stand. Each counts its
//! steps from its own origin, Play or where it started over, and can stand still by itself. Where
//! both step at one time the behavior goes first.

use crate::native_runner::{NativeRunner, RuntimeTransportState, ScanMode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native_runner) enum LayerClock {
    Behavior,
    Line,
}

impl LayerClock {
    pub(in crate::native_runner) const ALL: [Self; 2] = [Self::Behavior, Self::Line];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::native_runner) struct StepCount {
    /// The swung pulse step 0 falls on. While paused, where it lies from the pulse the clock stands
    /// on, the first it has not played.
    origin: i64,
    /// The number of the next step, which is also the one the engine plays then.
    pub(in crate::native_runner) ticks: u64,
    pub(in crate::native_runner) paused: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::native_runner) struct LayerClocks {
    pub(in crate::native_runner) behavior: StepCount,
    pub(in crate::native_runner) line: StepCount,
}

impl LayerClocks {
    pub(super) fn count_mut(&mut self, clock: LayerClock) -> &mut StepCount {
        match clock {
            LayerClock::Behavior => &mut self.behavior,
            LayerClock::Line => &mut self.line,
        }
    }

    pub(in crate::native_runner) fn count(&self, clock: LayerClock) -> &StepCount {
        match clock {
            LayerClock::Behavior => &self.behavior,
            LayerClock::Line => &self.line,
        }
    }

    /// Whether the whole layer is paused: both clocks are.
    pub(in crate::native_runner) fn paused(&self) -> bool {
        self.behavior.paused && self.line.paused
    }

    /// Puts both at the top, a paused one paused.
    pub(in crate::native_runner) fn rewind(&mut self) {
        for clock in LayerClock::ALL {
            let count = self.count_mut(clock);
            *count = StepCount {
                paused: count.paused,
                ..StepCount::default()
            };
        }
    }
}

/// The clocks of a layer that step at one step time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native_runner) struct DueSteps {
    pub(in crate::native_runner) behavior: bool,
    pub(in crate::native_runner) line: bool,
}

impl DueSteps {
    pub(super) fn has(self, clock: LayerClock) -> bool {
        match clock {
            LayerClock::Behavior => self.behavior,
            LayerClock::Line => self.line,
        }
    }
}

impl NativeRunner {
    /// Whether layer `index` plays with a scan line.
    pub(in crate::native_runner) fn layer_scans(&self, index: usize) -> bool {
        let layer = self.layers.get(index);
        layer.is_some_and(|layer| layer.link.scan_mode == ScanMode::Scanning)
    }

    /// The clock whose steps play layer `index`'s notes, in which their Delay and Retrig fall: the
    /// line's while it scans, else the behavior's.
    pub(in crate::native_runner) fn note_clock(&self, index: usize) -> LayerClock {
        match self.layer_scans(index) {
            true => LayerClock::Line,
            false => LayerClock::Behavior,
        }
    }

    /// Whether the clock that plays layer `index`'s notes stands still.
    pub(in crate::native_runner) fn notes_are_paused(&self, index: usize) -> bool {
        let clock = self.note_clock(index);
        let clocks = self.transport.layer_clocks.get(index);
        clocks.is_some_and(|clocks| clocks.count(clock).paused)
    }

    /// The length of the steps `clock` counts on layer `index`, which for the line is the one it has
    /// as soon as the layer scans.
    pub(in crate::native_runner) fn step_pulses(&self, index: usize, clock: LayerClock) -> u32 {
        let pulses = match clock {
            LayerClock::Behavior => self.layer_step_rate_pulses(index),
            LayerClock::Line => self.layers.get(index).map_or(0, |layer| {
                crate::timing_units::note_unit_to_pulses(&layer.link.scan_unit)
            }),
        };
        pulses.max(1)
    }

    /// The Build Step Rate layer `index` plays at.
    pub(in crate::native_runner) fn layer_step_rate_pulses(&self, index: usize) -> u32 {
        self.transport
            .layer_algorithm_step_pulses
            .get(index)
            .copied()
            .unwrap_or(crate::native_runner::DEFAULT_ALGORITHM_STEP_RED)
    }

    /// Sets layer `index`'s Build Step Rate; true when it changed.
    pub(in crate::native_runner) fn set_layer_step_rate_pulses(
        &mut self,
        index: usize,
        pulses: u32,
    ) -> bool {
        if index >= self.layers.len() || self.layer_step_rate_pulses(index) == pulses {
            return false;
        }
        self.transport.layer_algorithm_step_pulses[index] = pulses;
        self.count_in_time(index, LayerClock::Behavior);
        true
    }

    /// The first swung pulse `clock` has not played on layer `index`, from where its origin counts.
    fn stands_on(&self, index: usize, clock: LayerClock) -> i64 {
        match self.transport.layer_clocks[index].count(clock).paused {
            true => 0,
            false => self.transport.unplayed_pulse as i64,
        }
    }

    /// The swung pulse `clock`'s next step on layer `index` falls on while it runs.
    pub(in crate::native_runner) fn next_step_pulse(&self, index: usize, clock: LayerClock) -> i64 {
        let count = self.transport.layer_clocks[index].count(clock);
        count.origin + count.ticks as i64 * i64::from(self.step_pulses(index, clock))
    }

    /// Puts `clock` on layer `index`, and what it moves, where it would be had it run as it does now
    /// since its origin: its next step is the next multiple of its step length from there.
    pub(in crate::native_runner) fn count_in_time(&mut self, index: usize, clock: LayerClock) {
        let step = i64::from(self.step_pulses(index, clock));
        let stands_on = self.stands_on(index, clock);
        let count = self.transport.layer_clocks[index].count_mut(clock);
        count.ticks = ((stands_on - count.origin + step - 1) / step).max(0) as u64;
        self.play_next_step_counted(index, clock);
    }

    /// Both clocks of layer `index` as `count_in_time` puts one.
    pub(in crate::native_runner) fn count_layer_in_time(&mut self, index: usize) {
        for clock in LayerClock::ALL {
            self.count_in_time(index, clock);
        }
    }

    /// Has what `clock` moves on layer `index` play the step it counts next.
    pub(in crate::native_runner) fn play_next_step_counted(
        &mut self,
        index: usize,
        clock: LayerClock,
    ) {
        let ticks = self.transport.layer_clocks[index].count(clock).ticks;
        let step = usize::try_from(ticks).unwrap_or(usize::MAX);
        let engine = &mut self.layers[index].engine;
        match clock {
            LayerClock::Behavior => {
                engine.start_world_at(step);
                self.play_page_due(index);
            }
            LayerClock::Line => engine.start_line_at(step),
        }
    }

    /// `clock` on layer `index` stands still, or goes on where it stood. False when it did already.
    pub(in crate::native_runner) fn set_clock_paused(
        &mut self,
        index: usize,
        clock: LayerClock,
        paused: bool,
    ) -> bool {
        let unplayed = self.transport.unplayed_pulse as i64;
        let count = self.transport.layer_clocks[index].count_mut(clock);
        if count.paused == paused {
            return false;
        }
        count.origin += if paused { -unplayed } else { unplayed };
        count.paused = paused;
        if clock == LayerClock::Behavior {
            if paused {
                self.layers[index].engine.pause_world();
            }
            self.play_page_due(index);
        }
        true
    }

    /// `clock` on layer `index` starts over with its step 0 on the pulse it stands on, or while the
    /// transport is paused on its next step in the song, so it goes on with the beat.
    pub(in crate::native_runner) fn start_clock_over(&mut self, index: usize, clock: LayerClock) {
        let mut start = self.stands_on(index, clock);
        if self.transport.transport == RuntimeTransportState::Paused {
            let step = i64::from(self.step_pulses(index, clock));
            start = (start + step - 1) / step * step;
        }
        self.transport.layer_clocks[index].count_mut(clock).origin = start;
        self.count_in_time(index, clock);
    }

    /// `clock` on layer `index` goes where it would be had it run as it does now since Play.
    pub(in crate::native_runner) fn count_from_the_song(
        &mut self,
        index: usize,
        clock: LayerClock,
    ) {
        self.transport.layer_clocks[index].count_mut(clock).origin = 0;
        self.count_in_time(index, clock);
    }

    /// The scan line of layer `index` was put elsewhere: it counts on from there, its next step at
    /// the time it had.
    pub(in crate::native_runner) fn count_on_from_the_line(&mut self, index: usize) {
        let next = self.next_step_pulse(index, LayerClock::Line);
        let step = i64::from(self.step_pulses(index, LayerClock::Line));
        let ticks = self.layers[index].engine.interpretation_tick();
        let count = &mut self.transport.layer_clocks[index].line;
        count.ticks = ticks as u64;
        count.origin = next - ticks as i64 * step;
    }

    /// The `steps` layer `index` just took by hand leave the next ones the time they had.
    pub(in crate::native_runner) fn leave_the_next_step_its_time(
        &mut self,
        index: usize,
        steps: DueSteps,
    ) {
        for clock in LayerClock::ALL
            .into_iter()
            .filter(|clock| steps.has(*clock))
        {
            let step = i64::from(self.step_pulses(index, clock));
            self.transport.layer_clocks[index].count_mut(clock).origin -= step;
        }
    }

    /// Whether `clock` on layer `index` steps where it would had it run as it does now since Play,
    /// and what it moves stands there too, each within its own cycle.
    pub(in crate::native_runner) fn clock_stands_in_time(
        &self,
        index: usize,
        clock: LayerClock,
    ) -> bool {
        let step = i64::from(self.step_pulses(index, clock));
        let next = self.next_step_pulse(index, clock);
        let song_step = usize::try_from(next / step).unwrap_or(0);
        let engine = &self.layers[index].engine;
        next % step == 0
            && match clock {
                LayerClock::Behavior => engine.world_stands_at(song_step),
                LayerClock::Line => engine.line_stands_at(song_step),
            }
    }

    /// Counts `pulses` more, which no layer has played yet.
    pub(super) fn count_swung_pulses(&mut self, pulses: u32) {
        let swung = self.transport.swung_ppqn_pulse;
        self.transport.unplayed_pulse = (swung + 1).saturating_sub(u64::from(pulses));
    }

    /// The swung pulse layer `index`'s last step that played notes fell on, and the one its next falls
    /// on; none while the clock that plays them stands still.
    pub(in crate::native_runner) fn note_step_pulses(&self, index: usize) -> Option<(u64, u64)> {
        if self.notes_are_paused(index) {
            return None;
        }
        let clock = self.note_clock(index);
        let next = self.next_step_pulse(index, clock);
        let last = next - i64::from(self.step_pulses(index, clock));
        Some((last.max(0) as u64, next.max(0) as u64))
    }

    /// How far into its step layer `index`'s behavior is, out of how many pulses; none while it stands
    /// still.
    pub(super) fn since_behavior_step(&self, index: usize) -> Option<(u32, u32)> {
        let clock = LayerClock::Behavior;
        if self.transport.layer_clocks[index].behavior.paused {
            return None;
        }
        let step = self.step_pulses(index, clock);
        let left = self.next_step_pulse(index, clock) - self.transport.swung_ppqn_pulse as i64;
        Some(((i64::from(step) - left).max(0) as u32, step))
    }

    /// How many pulses ago `clock`'s next step on layer `index` fell, if it is due.
    fn rest_after_next_step(&self, index: usize, clock: LayerClock) -> Option<u32> {
        if self.transport.layer_clocks[index].count(clock).paused
            || clock == LayerClock::Line && !self.layer_scans(index)
        {
            return None;
        }
        let rest = self.transport.swung_ppqn_pulse as i64 - self.next_step_pulse(index, clock);
        u32::try_from(rest).ok()
    }

    /// How many pulses ago the earliest step fell that is due on any layer.
    pub(super) fn rest_after_next_steps(&self) -> Option<u32> {
        (0..self.layers.len())
            .flat_map(|index| LayerClock::ALL.map(|clock| self.rest_after_next_step(index, clock)))
            .flatten()
            .max()
    }

    /// The clocks of layer `index` whose next step fell `rest` pulses ago.
    pub(super) fn due_steps(&self, index: usize, rest: u32) -> DueSteps {
        let due = |clock| self.rest_after_next_step(index, clock) == Some(rest);
        DueSteps {
            behavior: due(LayerClock::Behavior),
            line: due(LayerClock::Line),
        }
    }
}
