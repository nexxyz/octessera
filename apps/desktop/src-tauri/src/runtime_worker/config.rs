use playback_runtime::{AudioOptimization, NativeRunnerConfig};

pub(crate) fn desktop_native_runner_config() -> NativeRunnerConfig {
    NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        sample_builtin_favourite_dirs: vec!["userdata".into()],
        ..NativeRunnerConfig::default()
    }
}

/// The simulator plays as many voices as the Orange board in the same Perf. Mode.
pub(crate) fn desktop_voice_cap() -> usize {
    match desktop_native_runner_config().audio_optimization {
        AudioOptimization::Latency => 96,
        AudioOptimization::Capacity => 128,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_simulator_plays_as_many_voices_as_the_orange_in_latency() {
        assert_eq!(
            desktop_native_runner_config().audio_optimization,
            AudioOptimization::Latency
        );
        assert_eq!(desktop_voice_cap(), 96);
    }
}
