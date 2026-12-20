use playback_runtime::NativeRunnerConfig;
use realtime_engine::synth::AutoStartLoads;

pub(crate) fn desktop_native_runner_config() -> NativeRunnerConfig {
    NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        sample_builtin_favourite_dirs: vec!["userdata".into()],
        ..NativeRunnerConfig::default()
    }
}

/// The simulator always renders inline, as Latency does, and plays as the Orange board there.
pub(crate) const DESKTOP_AUTO_START_LOADS: AutoStartLoads = AutoStartLoads {
    soft_start: 0.86,
    balanced_start: 0.76,
    hard_start: 0.72,
};

#[cfg(test)]
mod tests {
    use super::*;
    use playback_runtime::AudioOptimization;

    #[test]
    fn the_simulator_runs_in_latency_like_the_orange_it_plays_as() {
        assert_eq!(
            desktop_native_runner_config().audio_optimization,
            AudioOptimization::Latency
        );
    }
}
