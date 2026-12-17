#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PulseStage {
    Clock,
    Engine,
    Link,
    Arp,
    Modulation,
    Emit,
    Status,
    Other,
}

#[cfg(feature = "profiling")]
impl PulseStage {
    pub(crate) const ALL: [PulseStage; 8] = [
        PulseStage::Clock,
        PulseStage::Engine,
        PulseStage::Link,
        PulseStage::Arp,
        PulseStage::Modulation,
        PulseStage::Emit,
        PulseStage::Status,
        PulseStage::Other,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            PulseStage::Clock => "clock",
            PulseStage::Engine => "engine",
            PulseStage::Link => "link",
            PulseStage::Arp => "arp",
            PulseStage::Modulation => "modulation",
            PulseStage::Emit => "emit",
            PulseStage::Status => "status",
            PulseStage::Other => "other",
        }
    }

    const fn is_last(self) -> bool {
        match self {
            PulseStage::Other => true,
            PulseStage::Clock
            | PulseStage::Engine
            | PulseStage::Link
            | PulseStage::Arp
            | PulseStage::Modulation
            | PulseStage::Emit
            | PulseStage::Status => false,
        }
    }
}

#[cfg(feature = "profiling")]
pub(crate) const STAGE_COUNT: usize = PulseStage::ALL.len();

#[cfg(feature = "profiling")]
const _: () = {
    let mut index = 0;
    while index < STAGE_COUNT {
        assert!(PulseStage::ALL[index] as usize == index);
        index += 1;
    }
    assert!(PulseStage::ALL[STAGE_COUNT - 1].is_last());
};

#[cfg(not(feature = "profiling"))]
#[inline(always)]
pub(crate) fn lap(_stage: PulseStage) {}

#[cfg(feature = "profiling")]
pub(crate) use trace::{begin, finish, lap, note_pulse_events, PulseStageTimes};

#[cfg(feature = "profiling")]
mod trace {
    use super::{PulseStage, STAGE_COUNT};
    use std::cell::RefCell;
    use std::time::{Duration, Instant};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) struct PulseStageTimes {
        pub(crate) elapsed: [Duration; STAGE_COUNT],
        pub(crate) max_pulse_events: usize,
    }

    struct SendLaps {
        last: Instant,
        pulse_step: bool,
        times: PulseStageTimes,
    }

    thread_local! {
        static SEND: RefCell<Option<SendLaps>> = const { RefCell::new(None) };
    }

    /// Starts splitting a runner send that started at `started`; only a pulse step's laps count,
    /// any other send lands whole in Other.
    pub(crate) fn begin(started: Instant, pulse_step: bool) {
        SEND.with_borrow_mut(|send| {
            *send = Some(SendLaps {
                last: started,
                pulse_step,
                times: PulseStageTimes {
                    elapsed: [Duration::ZERO; STAGE_COUNT],
                    max_pulse_events: 0,
                },
            })
        });
    }

    pub(crate) fn lap(stage: PulseStage) {
        SEND.with_borrow_mut(|send| {
            if let Some(send) = send.as_mut().filter(|send| send.pulse_step) {
                lap_at(send, stage, Instant::now());
            }
        });
    }

    fn lap_at(send: &mut SendLaps, stage: PulseStage, now: Instant) {
        send.times.elapsed[stage as usize] += now - send.last;
        send.last = now;
    }

    pub(crate) fn note_pulse_events(count: usize) {
        SEND.with_borrow_mut(|send| {
            if let Some(send) = send.as_mut().filter(|send| send.pulse_step) {
                send.times.max_pulse_events = send.times.max_pulse_events.max(count);
            }
        });
    }

    /// Ends the split at `ended`, the instant the send's own span ends, so the stages add up to it.
    pub(crate) fn finish(ended: Instant) -> Option<PulseStageTimes> {
        SEND.with_borrow_mut(Option::take).map(|mut send| {
            lap_at(&mut send, PulseStage::Other, ended);
            send.times
        })
    }
}
