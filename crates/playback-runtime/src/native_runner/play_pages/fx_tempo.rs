use std::time::{Duration, Instant};

use crate::delay_timing::clamp_visible_bpm;
use crate::protocol::{ClockArrival, RuntimeAudioCommand};
use crate::timing_units::{BAR_PULSES, BEAT_PULSES};

use super::super::{NativeRunner, SyncSource};

/// A clock gap this long means the external clock stopped, so the next beat is measured anew.
const CLOCK_GAP: Duration = Duration::from_millis(250);
/// Tempo-synced Play FX are retimed when the measured clock moves by more than this share, so
/// clock jitter does not keep bending a held dub throw's echoes.
const RETIME_SHARE: f64 = 0.01;

/// A bus Delay is retimed when the measured clock moves this far off the whole BPM it was timed
/// to, so a one-BPM master change retimes it and clock jitter does not.
const BUS_DELAY_BAND_BPM: f64 = 0.75;

/// Whether `bpm` is off the tempo something was `timed` to by more than the retime share.
fn moved_off(bpm: f64, timed: Option<f64>) -> bool {
    timed.is_none_or(|timed| (bpm - timed).abs() > timed * RETIME_SHARE)
}

/// The external MIDI clock's tempo, measured over each whole 4/4 bar of clock pulses, and over
/// its first beat after the clock starts again; the last measured tempo holds until then.
#[derive(Clone, Debug, Default)]
pub(in crate::native_runner) struct ExternalClockTempo {
    beat_start: Option<Instant>,
    last_clock: Option<Instant>,
    pulses: u64,
    bpm: Option<f64>,
    restarted: bool,
    read: Option<ClockArrival>,
    unread: u32,
    read_so_far: u32,
}

impl ExternalClockTempo {
    /// Counts a clock that arrived at `now`; returns the tempo once a bar completes.
    pub(in crate::native_runner) fn observe(&mut self, now: Instant) -> Option<f64> {
        let gap = self
            .last_clock
            .is_none_or(|last| now.saturating_duration_since(last) > CLOCK_GAP);
        self.last_clock = Some(now);
        if gap {
            self.beat_start = Some(now);
            self.pulses = 0;
            self.restarted = true;
            return None;
        }
        self.pulses += 1;
        let start = self.beat_start?;
        let span = if self.restarted {
            BEAT_PULSES
        } else {
            BAR_PULSES
        };
        if self.pulses < span {
            return None;
        }
        self.restarted = false;
        let seconds = now.saturating_duration_since(start).as_secs_f64();
        self.beat_start = Some(now);
        let beats = self.pulses as f64 / BEAT_PULSES as f64;
        self.pulses = 0;
        let bpm = clamp_visible_bpm(60.0 * beats / seconds.max(f64::EPSILON));
        self.bpm = Some(bpm);
        Some(bpm)
    }

    pub(in crate::native_runner) fn bpm(&self) -> Option<f64> {
        self.bpm
    }

    /// When the last clock counted arrived.
    pub(in crate::native_runner) fn last_clock(&self) -> Option<Instant> {
        self.last_clock
    }

    /// Takes a read of `pulses` clocks that arrived as `arrival` says.
    pub(in crate::native_runner) fn start_read(&mut self, pulses: u32, arrival: ClockArrival) {
        self.read = Some(arrival);
        self.unread = pulses;
        self.read_so_far = 0;
    }

    /// The read's next clock: when it arrived, and how long after the read's first.
    fn next_clock(&mut self) -> Option<(Instant, Duration)> {
        let read = self.read.filter(|_| self.unread > 0)?;
        let after = read.apart * self.read_so_far;
        self.unread -= 1;
        self.read_so_far += 1;
        Some((read.at + after, after))
    }
}

impl NativeRunner {
    /// Sets the sync source. Leaving External forgets the measured tempo, so a return to it
    /// starts from the set BPM until its first beat is timed. A held Play FX retimes to the
    /// tempo it now follows.
    pub(in crate::native_runner) fn set_sync_source(&mut self, sync_source: SyncSource) {
        if self.transport.sync_source == SyncSource::External && sync_source != SyncSource::External
        {
            self.play_live.external_clock = ExternalClockTempo::default();
        }
        self.transport.sync_source = sync_source;
        self.retime_held_play_fx_if_tempo_moved();
    }

    /// Retimes the held Play FX when the tempo they follow has moved off the one they were timed to.
    pub(in crate::native_runner) fn retime_held_play_fx_if_tempo_moved(&mut self) {
        let held = self.play_live.held_fx_bpm;
        if held.is_some() && moved_off(self.play_fx_tempo_bpm(), held) {
            self.retime_held_play_fx();
        }
    }

    /// The tempo tempo-synced Play FX follow: the measured external clock under external sync,
    /// otherwise the transport tempo.
    pub(in crate::native_runner) fn play_fx_tempo_bpm(&self) -> f64 {
        match self.play_live.external_clock.bpm() {
            Some(bpm) if self.transport.sync_source == SyncSource::External => bpm,
            _ => self.transport.bpm,
        }
    }

    /// Measures the tempo with the current clock read's next clock, at its arrival; returns how
    /// many nanoseconds after the read's first clock it arrived.
    pub(in crate::native_runner) fn observe_next_external_clock(&mut self) -> Option<u64> {
        let (at, after) = self.play_live.external_clock.next_clock()?;
        self.observe_external_clock_tempo_at(at);
        Some(after.as_nanos() as u64)
    }

    /// Whether the external clock last counted arrived more than a beat ago, at the tempo it
    /// plays at: a stall left it behind.
    pub(in crate::native_runner) fn external_clock_a_beat_behind(&self) -> bool {
        let beat = Duration::from_secs_f64(60.0 / self.play_fx_tempo_bpm());
        self.transport.sync_source == SyncSource::External
            && self
                .play_live
                .external_clock
                .last_clock()
                .is_some_and(|at| {
                    self.display.transients.now().saturating_duration_since(at) > beat
                })
    }

    /// Retimes the held Play FX and the note-mode bus Delays once the tempo has moved off the
    /// one they were timed to, so a slow drift retimes them once it adds up. A bus Delay follows a
    /// move over 1%, and over the 0.75 BPM band, at once, a smaller one only once the reading
    /// before is off to the same side, so one outlier bar or one late clock, which reads a bar
    /// slow and the next fast, does not retime it, nor a slow master on a half BPM.
    pub(in crate::native_runner) fn observe_external_clock_tempo_at(&mut self, now: Instant) {
        let previous = self.play_live.external_clock.bpm();
        if self.play_live.external_clock.observe(now).is_none() {
            return;
        }
        let bpm = self.play_fx_tempo_bpm();
        let timed = self.play_live.bus_delay_bpm;
        let off_band = |reading: f64| {
            timed.is_none_or(|timed| {
                (reading - timed).abs() > BUS_DELAY_BAND_BPM
                    && (reading - timed).signum() == (bpm - timed).signum()
            })
        };
        let far_off = timed.is_none_or(|timed| {
            (bpm - timed).abs() > (timed * RETIME_SHARE).max(BUS_DELAY_BAND_BPM)
        });
        if far_off || (off_band(bpm) && previous.is_none_or(off_band)) {
            self.retime_note_mode_bus_delays();
        }
        if self.play_live.held_fx_bpm.is_some() && moved_off(bpm, self.play_live.held_fx_bpm) {
            self.retime_held_play_fx();
        }
    }

    /// Sends the held tempo-synced Play FX their lengths at the current tempo.
    pub(in crate::native_runner) fn retime_held_play_fx(&mut self) {
        let bpm = self.play_fx_tempo_bpm();
        self.play_live.held_fx_bpm = Some(bpm);
        let updates = self
            .active_play_fx
            .iter()
            .filter_map(|active| {
                let assignment = self.held_play_fx_assignment(active)?;
                assignment.config.synced_audio_params(bpm).map(|params| {
                    RuntimeAudioCommand::MomentaryFxUpdate {
                        id: active.voice_id.clone(),
                        epoch: 0,
                        params,
                    }
                })
            })
            .collect::<Vec<_>>();
        for update in updates {
            self.queue_audio_command(update);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ExternalClockTempo;
    use std::time::{Duration, Instant};

    fn clocks(tempo: &mut ExternalClockTempo, start: Instant, bpm: f64, count: u32) -> Vec<f64> {
        let pulse = Duration::from_secs_f64(60.0 / bpm / 24.0);
        (1..=count)
            .filter_map(|index| tempo.observe(start + pulse * index))
            .collect()
    }

    #[test]
    fn measures_each_bar_of_clock_pulses() {
        let mut tempo = ExternalClockTempo::default();
        let start = Instant::now();
        let measured = clocks(&mut tempo, start, 128.0, 96 * 3 + 1);
        assert_eq!(measured.len(), 3);
        for bpm in measured {
            assert!((bpm - 128.0).abs() < 0.01, "{bpm}");
        }
    }

    #[test]
    fn a_clock_gap_restarts_the_beat_instead_of_reading_a_slow_tempo() {
        let mut tempo = ExternalClockTempo::default();
        let start = Instant::now();
        let _ = clocks(&mut tempo, start, 120.0, 97);
        let resumed = start + Duration::from_secs(5);
        assert_eq!(tempo.observe(resumed), None);
        let measured = clocks(&mut tempo, resumed, 90.0, 96);
        assert_eq!(measured.len(), 1);
        assert!((measured[0] - 90.0).abs() < 0.01, "{}", measured[0]);
    }

    #[test]
    fn the_previous_tempo_holds_until_the_first_beat_after_a_gap_is_measured() {
        let mut tempo = ExternalClockTempo::default();
        let start = Instant::now();
        let _ = clocks(&mut tempo, start, 120.0, 97);
        let before = tempo.bpm().unwrap();
        let resumed = start + Duration::from_secs(5);
        assert_eq!(tempo.observe(resumed), None);
        assert_eq!(tempo.bpm(), Some(before));
        let _ = clocks(&mut tempo, resumed, 90.0, 23);
        assert_eq!(tempo.bpm(), Some(before));
        let _ = clocks(
            &mut tempo,
            resumed + Duration::from_secs_f64(23.0 * 60.0 / 90.0 / 24.0),
            90.0,
            1,
        );
        assert!((tempo.bpm().unwrap() - 90.0).abs() < 0.01);
    }
}
