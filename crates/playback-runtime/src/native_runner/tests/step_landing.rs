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
            .map(|(layer, clocks)| {
                let clock = self.note_clock(layer);
                (clocks.count(clock).ticks, self.since_step(layer, clock))
            })
            .collect()
    }

    /// The swung pulses since `clock` last stepped on `layer`, or since the song's start.
    pub(super) fn since_step(&self, layer: usize, clock: LayerClock) -> u32 {
        let step = i64::from(self.step_pulses(layer, clock));
        let last = (self.next_step_pulse(layer, clock) - step).max(0);
        (self.transport.swung_ppqn_pulse as i64 - last) as u32
    }

    /// Has a runner a test set playing by hand, without Play and its first step, take the first step
    /// of each clock one step length into the song.
    pub(super) fn wait_a_step_before_the_first(&mut self) {
        let transport = &self.transport;
        let by_hand = transport.transport == RuntimeTransportState::Playing
            && transport.unplayed_pulse == 0
            && transport.swung_ppqn_pulse == 0;
        if !by_hand {
            return;
        }
        for layer in 0..self.layers.len() {
            for clock in LayerClock::ALL {
                self.transport.unplayed_pulse = u64::from(self.step_pulses(layer, clock));
                self.start_clock_over(layer, clock);
            }
        }
        self.transport.unplayed_pulse = 0;
    }

    /// Puts the transport on `pulse`, just played, and every layer in time there.
    pub(super) fn stand_on(&mut self, pulse: u64) {
        self.transport.current_ppqn_pulse = pulse;
        self.transport.swung_ppqn_pulse = pulse;
        self.transport.unplayed_pulse = pulse + 1;
        for layer in 0..self.layers.len() {
            for clock in LayerClock::ALL {
                self.count_from_the_song(layer, clock);
            }
        }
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
    events: Vec<crate::native_runner::link_events::LinkEvent>,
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
    let landed = ticks.into_iter().map(|mut tick| {
        runner.land_keys(&mut tick.events.keys);
        tick.events
    });
    landed.collect()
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
