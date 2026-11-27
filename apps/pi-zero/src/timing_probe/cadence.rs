use super::live_probe::{LiveProbeHost, LiveProbeRunner};
use super::runtime_probe::cadence::{
    crossed_boundaries, encoder_delta, play_page, pulses_stress_actions,
};
pub(super) use super::runtime_probe::cadence::{
    observe_advance, wake_endpoints, AdvanceCorrelation,
};
use super::TimingProbeScenario;
use super::{send_device_input, send_fn_play, send_play_page_input};
use playback_runtime::PlaybackRuntime;
use std::time::{Duration, Instant};

pub(super) struct LiveCadence {
    epoch: Instant,
    last_tick: Instant,
}

impl LiveCadence {
    pub(super) fn new() -> Self {
        let epoch = Instant::now();
        Self {
            epoch,
            last_tick: epoch,
        }
    }

    pub(super) fn target(&self, endpoint_ms: u64) -> Instant {
        self.epoch + Duration::from_millis(endpoint_ms)
    }

    pub(super) fn elapsed_until(&mut self, now: Instant) -> Duration {
        let elapsed = now.saturating_duration_since(self.last_tick);
        self.last_tick = now;
        elapsed
    }

    #[cfg(test)]
    fn at(epoch: Instant) -> Self {
        Self {
            epoch,
            last_tick: epoch,
        }
    }
}

fn stop_start_actions(previous_ms: u64, current_ms: u64) -> Vec<(u64, bool)> {
    let mut actions = crossed_boundaries(previous_ms, current_ms, 1000, 1000)
        .into_iter()
        .map(|boundary_ms| (boundary_ms, true))
        .chain(
            crossed_boundaries(previous_ms, current_ms, 1000, 1100)
                .into_iter()
                .map(|boundary_ms| (boundary_ms, false)),
        )
        .collect::<Vec<_>>();
    actions.sort_by_key(|(boundary_ms, is_stop)| (*boundary_ms, !*is_stop));
    actions
}

pub(super) fn apply_scenario(
    scenario: TimingProbeScenario,
    now_ms: u64,
    previous_ms: u64,
    snapshots: bool,
    playback: &mut PlaybackRuntime,
    runner: &mut LiveProbeRunner,
    host: &mut LiveProbeHost,
) -> Result<(), String> {
    match scenario {
        TimingProbeScenario::Idle => Ok(()),
        TimingProbeScenario::PulsesStress if now_ms == 0 => send_device_input(
            playback,
            runner,
            host,
            serde_json::json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
            snapshots,
        ),
        TimingProbeScenario::PulsesStress => {
            for (_, action) in pulses_stress_actions(previous_ms, now_ms) {
                send_device_input(
                    playback,
                    runner,
                    host,
                    if action == 0 {
                        serde_json::json!({ "type": "encoder_press", "id": "main" })
                    } else {
                        serde_json::json!({ "type": "button_a", "pressed": true })
                    },
                    snapshots,
                )?;
            }
            Ok(())
        }
        TimingProbeScenario::StopStart => {
            for (_, is_stop) in stop_start_actions(previous_ms, now_ms) {
                super::send_runtime_message(
                    playback,
                    runner,
                    host,
                    if is_stop {
                        playback_runtime::HostMessage::MidiRealtimeStop
                    } else {
                        playback_runtime::HostMessage::MidiRealtimeStart
                    },
                )?;
            }
            Ok(())
        }
        TimingProbeScenario::EncoderStress if now_ms == 0 => send_device_input(
            playback,
            runner,
            host,
            serde_json::json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
            snapshots,
        ),
        TimingProbeScenario::EncoderStress => {
            for boundary_ms in crossed_boundaries(previous_ms, now_ms, 40, 0) {
                send_device_input(
                    playback,
                    runner,
                    host,
                    serde_json::json!({ "type": "encoder_turn", "delta": encoder_delta(boundary_ms), "id": "main" }),
                    snapshots,
                )?;
            }
            Ok(())
        }
        TimingProbeScenario::MuteStress if now_ms == 0 => send_fn_play(playback, runner, host),
        TimingProbeScenario::MuteStress => {
            for _ in crossed_boundaries(previous_ms, now_ms, 500, 0) {
                send_fn_play(playback, runner, host)?;
            }
            Ok(())
        }
        TimingProbeScenario::PlayPageStress if now_ms == 0 => {
            send_play_page_input(playback, runner, host, 0)
        }
        TimingProbeScenario::PlayPageStress => {
            for boundary_ms in crossed_boundaries(previous_ms, now_ms, 250, 0) {
                send_play_page_input(playback, runner, host, play_page(boundary_ms))?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{stop_start_actions, wake_endpoints, LiveCadence};
    use std::time::{Duration, Instant};

    #[test]
    fn live_cadence_ignores_setup_time_and_reaches_the_final_endpoint() {
        let setup_started = Instant::now();
        let cadence_epoch = setup_started + Duration::from_millis(137);
        let endpoints = wake_endpoints(13, 4);
        let mut cadence = LiveCadence::at(cadence_epoch);
        let mut previous_endpoint = 0;
        let mut cumulative_elapsed = Duration::ZERO;

        for endpoint_ms in endpoints {
            let target = cadence.target(endpoint_ms);
            assert_eq!(
                target.duration_since(cadence_epoch),
                Duration::from_millis(endpoint_ms)
            );
            let elapsed = cadence.elapsed_until(target);
            assert_eq!(
                elapsed,
                Duration::from_millis(endpoint_ms - previous_endpoint)
            );
            cumulative_elapsed += elapsed;
            previous_endpoint = endpoint_ms;
        }

        assert_eq!(cumulative_elapsed, Duration::from_millis(12));
        assert_eq!(previous_endpoint, 12);
    }

    #[test]
    fn stop_start_actions_remain_chronological_when_a_wake_crosses_both_phases() {
        assert_eq!(
            stop_start_actions(1000, 2_000),
            vec![(1100, false), (2000, true)]
        );
    }
}
