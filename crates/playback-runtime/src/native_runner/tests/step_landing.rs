//! Driving a layer's Delay queue in tests: Delays by name, entries placed in a step, and what
//! lands of it, pulse by pulse or all at once.

use super::*;

impl NativeRunner {
    /// The length of the steps `layer` plays its notes in: Scan Unit while it scans, else Step Rate.
    pub(super) fn step_pulses_for_layer(&self, layer: usize) -> u32 {
        self.step_pulses(layer, self.note_clock(layer))
    }

    /// How many of those steps each layer has played, and the swung pulses since the last.
    pub(super) fn note_steps(&self) -> Vec<(u64, u32)> {
        let clocks = self.transport.layer_clocks.iter().enumerate();
        clocks
            .map(|(layer, clocks)| clocks.count(self.note_clock(layer)))
            .map(|count| (count.ticks, count.pulses))
            .collect()
    }
}

/// The Link Delay named `name`, a fraction of a step such as `1/2`.
pub(super) fn link_delay(name: &str) -> crate::timing_units::LinkDelay {
    crate::timing_units::LinkDelay::from_wire_name(name).unwrap()
}

/// Queues `events` on `layer` half way into its step, as a Delay of 1/2 does.
pub(super) fn queue_half_step(
    runner: &mut NativeRunner,
    layer: usize,
    events: RoutedMusicalEvents,
) {
    let pulses = u64::from(runner.step_pulses_for_layer(layer));
    let span = runner.layer_step_span(layer).unwrap_or(
        crate::native_runner::link_step_span::StepSpan::of_pulses(0, pulses),
    );
    let places = span.hits(link_delay("1/2"), 0);
    runner.queue_link_events(layer, places, &events, None);
}

/// Everything `layer` has waiting in its step, landed now through its Arp, one group per place
/// in time order, with the Arp turns due up to the last of them.
pub(super) fn land_waiting(runner: &mut NativeRunner, layer: usize) -> Vec<RoutedMusicalEvents> {
    let mut ticks = Vec::new();
    let last = runner.delayed_link_events[layer]
        .iter()
        .map(|entry| entry.due)
        .max();
    let Some(last) = last else {
        return Vec::new();
    };
    let limit = crate::native_runner::link_delay_queue::LandingLimit::Step(last + 1);
    let rounds = crate::native_runner::algorithm::LandingRounds::With(0);
    runner.land_link_events(layer, limit, rounds, &mut ticks);
    ticks.into_iter().map(|tick| tick.events).collect()
}

/// Everything `layer` has waiting in its step, landed now through its Arp, as one list.
pub(super) fn land_all(runner: &mut NativeRunner, layer: usize) -> RoutedMusicalEvents {
    let mut all = RoutedMusicalEvents::default();
    for landed in land_waiting(runner, layer) {
        all.extend(landed);
    }
    all
}

/// `pulses` internal pulses one at a time, as the clock sends them, so each Delay and Retrig hit
/// lands on its own pulse.
pub(super) fn pulse_by_pulse(runner: &mut NativeRunner, pulses: u32) -> Vec<RunnerMessage> {
    (0..pulses)
        .flat_map(|_| internal_pulses(runner, 1))
        .collect()
}
