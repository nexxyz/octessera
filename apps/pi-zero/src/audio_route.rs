use playback_runtime::AudioOutputSet;
use std::sync::{Arc, Condvar, Mutex};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum RouteOpenError {
    Disconnected,
    Busy,
    Unsupported(String),
    Fault(String),
}

impl RouteOpenError {
    pub(crate) fn is_waiting(&self) -> bool {
        matches!(self, Self::Disconnected)
    }
}

impl std::fmt::Display for RouteOpenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disconnected => formatter.write_str("audio route is disconnected"),
            Self::Busy => formatter.write_str("audio route is busy"),
            Self::Unsupported(message) | Self::Fault(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for RouteOpenError {}

/// The audio outputs System currently selects. The side outputs follow it
/// while the app runs; each change bumps a generation so a waiting side output
/// notices even a quick off/on.
pub(crate) struct SelectedOutputs {
    state: Mutex<(AudioOutputSet, u64)>,
    changed: Condvar,
}

impl SelectedOutputs {
    pub(crate) fn new(outputs: AudioOutputSet) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((outputs, 0)),
            changed: Condvar::new(),
        })
    }

    pub(crate) fn get(&self) -> (AudioOutputSet, u64) {
        *self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub(crate) fn set(&self, outputs: AudioOutputSet) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        *state = (outputs, state.1.wrapping_add(1));
        self.changed.notify_all();
    }

    pub(crate) fn wake(&self) {
        let _state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        self.changed.notify_all();
    }

    pub(crate) fn wait_for_change(
        &self,
        seen: u64,
        timeout: Option<std::time::Duration>,
        stop: &std::sync::atomic::AtomicBool,
    ) -> (AudioOutputSet, u64) {
        let unchanged = |state: &mut (AudioOutputSet, u64)| {
            state.1 == seen && !stop.load(std::sync::atomic::Ordering::Acquire)
        };
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let state = match timeout {
            Some(timeout) => {
                self.changed
                    .wait_timeout_while(state, timeout, unchanged)
                    .unwrap_or_else(|error| error.into_inner())
                    .0
            }
            None => self
                .changed
                .wait_while(state, unchanged)
                .unwrap_or_else(|error| error.into_inner()),
        };
        *state
    }
}

#[cfg(test)]
mod tests {
    use crate::audio::AudioSink;
    use playback_runtime::AudioOutputSet;

    #[test]
    fn all_output_sets_select_only_enabled_routes() {
        for flags in [
            (true, false, false),
            (false, true, false),
            (false, false, true),
            (true, true, false),
            (true, false, true),
            (false, true, true),
            (true, true, true),
        ] {
            let outputs = AudioOutputSet::from_flags(flags.0, flags.1, flags.2).unwrap();
            let selected = AudioSink::selected(outputs);
            assert_eq!(selected.contains(&AudioSink::Jack), flags.0);
            assert_eq!(selected.contains(&AudioSink::Usb), flags.1);
            assert_eq!(selected.contains(&AudioSink::Hdmi), flags.2);
        }
    }
}
