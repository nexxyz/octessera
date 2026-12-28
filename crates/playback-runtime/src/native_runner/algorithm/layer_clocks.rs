//! The two clocks of a layer, which know nothing of each other: Step Rate moves its behavior, and
//! while it scans Scan Unit moves its scan line, which reads the tiles as they stand. Both count from
//! the layer's origin, Play or the bar it started over on. Where both step at one time the behavior
//! goes first.

use crate::native_runner::{NativeRunner, ScanMode, LAYER_COUNT};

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
    /// The steps played since the layer's origin, as if the present step length had run all along.
    /// With Change At at `step` the line, or what the behavior counts, may stand elsewhere, which
    /// only the engine knows.
    pub(in crate::native_runner) ticks: u64,
    /// The swung pulses since the last step.
    pub(in crate::native_runner) pulses: u32,
    /// The step length `pulses` last counted against; 0 until the first pulses after Play, and
    /// while the line stands still as the layer does not scan.
    counted: u32,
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
}

/// The clocks of a layer that step at one step time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native_runner) struct DueSteps {
    pub(super) behavior: bool,
    pub(super) line: bool,
}

impl DueSteps {
    /// A step of the behavior and one of the scan line, as a single step by hand takes.
    pub(in crate::native_runner) const ONE_EACH: Self = Self {
        behavior: true,
        line: true,
    };

    pub(super) fn has(self, clock: LayerClock) -> bool {
        match clock {
            LayerClock::Behavior => self.behavior,
            LayerClock::Line => self.line,
        }
    }
}

impl NativeRunner {
    /// Whether layer `index` plays with a scan line now, whatever change of it waits.
    pub(super) fn layer_scans(&self, index: usize) -> bool {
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

    /// Starts every clock with its first step due: step n falls n step lengths after Play.
    pub(in crate::native_runner) fn prime_layer_origins(&mut self) {
        for index in 0..self.layers.len() {
            for clock in LayerClock::ALL {
                let step = self.step_pulses(index, clock);
                self.transport.layer_clocks[index].count_mut(clock).pulses = step;
            }
        }
        let swing_lead = self.consume_swung_pulses();
        if swing_lead > 0 {
            self.accumulate_layer_pulses(swing_lead);
        }
    }

    /// Counts `pulses` more on every clock that runs. One whose step length changed since its last
    /// pulses counts its steps anew, so its next step lands on the next multiple of the new length;
    /// the line and what the behavior counts go on from where they are.
    pub(super) fn accumulate_layer_pulses(&mut self, pulses: u32) {
        self.transport.unstepped_pulses = pulses;
        for index in 0..LAYER_COUNT {
            self.accumulate_pulses(index, LayerClock::Behavior, pulses);
            if self.layer_scans(index) {
                self.accumulate_pulses(index, LayerClock::Line, pulses);
            } else {
                self.transport.layer_clocks[index].line = StepCount::default();
            }
        }
    }

    fn accumulate_pulses(&mut self, index: usize, clock: LayerClock, pulses: u32) {
        let step = self.step_pulses(index, clock);
        let count = self.transport.layer_clocks[index].count_mut(clock);
        let counted = std::mem::replace(&mut count.counted, step);
        if counted != 0 && counted != step {
            self.count_steps(index, clock);
        } else {
            count.pulses = count.pulses.saturating_add(pulses);
        }
    }

    /// Counts `clock`'s steps on layer `index` as if they had run with their present length since the
    /// layer's origin, and puts the next one on that grid. Returns that step's number. Stopped, or
    /// before an external Start's first clock, the count stays as it is: Play starts every layer over.
    pub(in crate::native_runner) fn count_steps(
        &mut self,
        index: usize,
        clock: LayerClock,
    ) -> usize {
        if !self.steps_are_running() {
            let ticks = self.transport.layer_clocks[index].count(clock).ticks;
            return usize::try_from(ticks).unwrap_or(usize::MAX);
        }
        let origin = self.transport.layer_origins[index];
        let next = self.stepped_pulse().max(origin) + 1;
        self.start_steps(index, clock, origin, next)
    }

    /// Counts `clock`'s steps on layer `index` from `origin`, with the next one the first from
    /// `pulse` on, which this pulse step reached but not played. Returns that step's number.
    pub(in crate::native_runner) fn start_steps(
        &mut self,
        index: usize,
        clock: LayerClock,
        origin: u64,
        pulse: u64,
    ) -> usize {
        let step = self.step_pulses(index, clock);
        let transport = &mut self.transport;
        let next = (pulse - origin).div_ceil(u64::from(step));
        let next_pulse = origin + next * u64::from(step);
        transport.layer_origins[index] = origin;
        *transport.layer_clocks[index].count_mut(clock) = StepCount {
            ticks: next,
            pulses: (u64::from(step) + transport.swung_ppqn_pulse - next_pulse) as u32,
            counted: step,
        };
        usize::try_from(next).unwrap_or(usize::MAX)
    }

    /// Puts what `clock` moves on layer `index`, the scan line or what the behavior counts, where it
    /// would be on `pulse` had it run as it does now since `origin`. The other clock's stays.
    pub(in crate::native_runner) fn put_in_time(
        &mut self,
        index: usize,
        clock: LayerClock,
        origin: u64,
        pulse: u64,
    ) {
        let step = self.start_steps(index, clock, origin, pulse);
        self.go_to_step(index, clock, step);
    }

    /// Lets what `clock` moves on layer `index` play its step `step` next.
    pub(in crate::native_runner) fn go_to_step(
        &mut self,
        index: usize,
        clock: LayerClock,
        step: usize,
    ) {
        let engine = &mut self.layers[index].engine;
        match clock {
            LayerClock::Behavior => engine.start_world_at(step),
            LayerClock::Line => engine.start_line_at(step),
        }
    }

    /// Puts all of layer `index` where it would be on `pulse` had it run as it is now since `origin`.
    pub(in crate::native_runner) fn put_layer_in_time(
        &mut self,
        index: usize,
        origin: u64,
        pulse: u64,
    ) {
        for clock in LayerClock::ALL {
            self.put_in_time(index, clock, origin, pulse);
        }
    }

    /// Whether every clock layer `index` runs on steps where it would had it run as now since Play,
    /// and what they move stands there too.
    pub(in crate::native_runner) fn layer_stands_in_time(&self, index: usize) -> bool {
        let next = LayerClock::ALL.map(|clock| {
            let step = u64::from(self.step_pulses(index, clock));
            let on_grid = self.transport.layer_origins[index].is_multiple_of(step)
                || clock == LayerClock::Line && !self.layer_scans(index);
            on_grid.then_some((self.transport.swung_ppqn_pulse / step + 1) as usize)
        });
        let [Some(step), Some(line)] = next else {
            return false;
        };
        self.layers[index].engine.stands_at(step, line)
    }

    /// The swung pulse the layers' steps have played up to.
    pub(in crate::native_runner) fn stepped_pulse(&self) -> u64 {
        let transport = &self.transport;
        transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(transport.unstepped_pulses))
    }

    /// The swung pulse layer `index`'s last step that played notes fell on, and the one its next falls
    /// on.
    pub(in crate::native_runner) fn note_step_pulses(&self, index: usize) -> (u64, u64) {
        let clock = self.note_clock(index);
        let step = u64::from(self.step_pulses(index, clock));
        let into = u64::from(self.transport.layer_clocks[index].count(clock).pulses);
        let now = self.transport.swung_ppqn_pulse;
        (now.saturating_sub(into), (now + step).saturating_sub(into))
    }

    /// How many pulses ago `clock`'s next step on layer `index` fell, if it is due.
    fn rest_after_next_step(&self, index: usize, clock: LayerClock) -> Option<u32> {
        if clock == LayerClock::Line && !self.layer_scans(index) {
            return None;
        }
        let into = self.transport.layer_clocks[index].count(clock).pulses;
        into.checked_sub(self.step_pulses(index, clock))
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
