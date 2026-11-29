//! Driving a layer's Delay queue in tests: Delays by name, entries placed in a step, and what
//! lands of it, pulse by pulse or all at once.

use super::*;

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
        crate::native_runner::link_step_span::StepSpan::of_pulses(0, 0, pulses),
    );
    let places = span.hits(link_delay("1/2"), 0);
    runner.queue_link_events(layer, span, places, &events, None);
}

/// Everything `layer` has waiting in its step, landed now through its Arp, one group per place
/// in time order.
pub(super) fn land_waiting(runner: &mut NativeRunner, layer: usize) -> Vec<RoutedMusicalEvents> {
    let mut ticks = Vec::new();
    let limit = crate::native_runner::link_delay_queue::LandingLimit::Step(u64::MAX);
    runner.land_link_events(layer, limit, &mut ticks);
    ticks.into_iter().map(|(_, events)| events).collect()
}

/// Everything `layer` has waiting in its step, landed now through its Arp, as one list.
pub(super) fn land_all(runner: &mut NativeRunner, layer: usize) -> RoutedMusicalEvents {
    let mut all = RoutedMusicalEvents::default();
    for landed in land_waiting(runner, layer) {
        all.extend(landed);
    }
    all
}

/// What `layer` plays up to and at its next step with nothing else stepping: what waits in its
/// step lands, then its Arp plays its turns.
pub(super) fn next_step(runner: &mut NativeRunner, layer: usize) -> RoutedMusicalEvents {
    let mut played = land_all(runner, layer);
    let turns = runner.take_due_arp_turns(layer, None);
    let landed = RoutedMusicalEvents::default();
    played.extend(runner.play_through_arp(layer, landed, turns, Default::default()));
    played
}

/// `pulses` internal pulses one at a time, as the clock sends them, so each Delay and Retrig hit
/// lands on its own pulse.
pub(super) fn pulse_by_pulse(runner: &mut NativeRunner, pulses: u32) -> Vec<RunnerMessage> {
    (0..pulses)
        .flat_map(|_| internal_pulses(runner, 1))
        .collect()
}
