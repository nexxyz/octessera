use std::time::{Duration, Instant};

use crate::delay_timing::{clamp_visible_bpm, visible_bpm_u16};
use crate::protocol::{ClockArrival, RuntimeTransportState, TempoAnchor};
use crate::timing_units::{BAR_PULSES, BEAT_PULSES};

use super::super::{NativeRunner, SyncSource};

/// A clock gap this long means the external clock stopped, so the next beat is measured anew.
const CLOCK_GAP: Duration = Duration::from_millis(250);
/// The engine tempo clock, and with it everything timed in notes, is retimed once the tempo is
/// off the one it was timed to by more than this share: less than one BPM at 240 (0.42%), so
/// every BPM step retimes, and small enough that under a BPM LFO the lengths timed in notes,
/// a note Delay's Time among them, follow the tempo in short glided steps rather than audible
/// jumps.
const RETIME_SHARE: f64 = 0.0025;
/// A measured clock reading this far off the measured tempo moves it at once; a nearer one
/// moves it only once the reading before is off it by more than the retime share to the same
/// side, so clock jitter, one outlier bar or one late clock (which reads a bar slow and the next
/// fast) leaves the tempo alone.
const MEASURED_JUMP_SHARE: f64 = 0.01;

/// Whether `bpm` is off the tempo something was `timed` to by more than the retime share.
fn moved_off(bpm: f64, timed: Option<f64>) -> bool {
    timed.is_none_or(|timed| (bpm - timed).abs() > timed * RETIME_SHARE)
}

/// Whether a bar's `reading` moves the measured tempo `bpm`: at once when it is off it by more
/// than the jump share, and when it is off by more than the retime share only once the `previous`
/// reading is off it to the same side too, so jitter and one late clock leave it alone.
fn reading_moves_tempo(bpm: f64, reading: f64, previous: Option<f64>) -> bool {
    let same_side_off = |other: f64| {
        moved_off(other, Some(bpm)) && (other - bpm).signum() == (reading - bpm).signum()
    };
    (reading - bpm).abs() > bpm * MEASURED_JUMP_SHARE
        || (same_side_off(reading) && previous.is_none_or(same_side_off))
}

/// The external MIDI clock's tempo, measured over each whole 4/4 bar of clock pulses, and over
/// its first beat after the clock starts again; the last measured tempo holds until then. A
/// reading moves the tempo as `MEASURED_JUMP_SHARE` says.
#[derive(Clone, Debug, Default)]
pub(in crate::native_runner) struct ExternalClockTempo {
    beat_start: Option<Instant>,
    last_clock: Option<Instant>,
    pulses: u64,
    bpm: Option<f64>,
    reading: Option<f64>,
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
        let reading = clamp_visible_bpm(60.0 * beats / seconds.max(f64::EPSILON));
        let previous = self.reading.replace(reading);
        if self
            .bpm
            .is_none_or(|bpm| reading_moves_tempo(bpm, reading, previous))
        {
            self.bpm = Some(reading);
        }
        self.bpm
    }

    pub(in crate::native_runner) fn bpm(&self) -> Option<f64> {
        self.bpm
    }

    /// The whole BPM the clock runs at, from its first timed beat until it stops.
    fn running_bpm(&self, now: Instant) -> Option<u16> {
        let runs = !self.restarted && self.stops_at().is_some_and(|stop| now < stop);
        self.bpm.filter(|_| runs).map(visible_bpm_u16)
    }

    /// When the clock counts as stopped, unless another arrives before.
    pub(in crate::native_runner) fn stops_at(&self) -> Option<Instant> {
        self.last_clock.map(|last| last + CLOCK_GAP)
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
    /// starts from the set BPM until its first beat is timed, and ends what waited for its clock:
    /// Play goes on with the next internal pulse, and an armed resync is dropped.
    pub(in crate::native_runner) fn set_sync_source(&mut self, sync_source: SyncSource) {
        if self.transport.sync_source == SyncSource::External && sync_source != SyncSource::External
        {
            self.play_live.external_clock = ExternalClockTempo::default();
            self.transport.awaiting_external_downbeat = false;
            self.transport.pending_resync = false;
        }
        self.transport.sync_source = sync_source;
    }

    /// The tempo the clock follows before an LFO rides it: the measured external clock under
    /// external sync, otherwise the set tempo.
    pub(in crate::native_runner) fn clock_base_bpm(&self) -> f64 {
        match self.play_live.external_clock.bpm() {
            Some(bpm) if self.transport.sync_source == SyncSource::External => bpm,
            _ => self.transport.bpm,
        }
    }

    /// The whole BPM the external clock brings at `now`, which the BPM menu row shows beside the
    /// set one.
    pub(in crate::native_runner) fn incoming_bpm(&self, now: Instant) -> Option<u16> {
        (self.transport.sync_source == SyncSource::External)
            .then(|| self.play_live.external_clock.running_bpm(now))
            .flatten()
    }

    /// The tempo what sounds timed in notes plays at: the one it was last retimed to, within the
    /// retime share of the clock's, or the clock's before the first retime.
    pub(in crate::native_runner) fn note_timed_bpm(&self) -> f64 {
        self.play_live.timed_bpm.unwrap_or_else(|| self.clock_bpm())
    }

    /// Retimes what is timed in notes and sounds, the engine tempo clock (and with it every note
    /// bus Delay and every Play FX playing, held or ringing on) and an Arp's turn waiting while
    /// the transport does not play, once the tempo has moved off the one they were timed to by
    /// more than the retime share.
    pub(in crate::native_runner) fn retime_note_timed(&mut self) {
        let bpm = self.clock_bpm();
        if !moved_off(bpm, self.play_live.timed_bpm) {
            return;
        }
        if let Some(timed) = self.play_live.timed_bpm.replace(bpm) {
            self.retime_stopped_arp_turns(timed, bpm);
        }
        self.pending.tempo_anchor = Some(TempoAnchor::Tempo { bpm });
    }

    /// A full audio config gives the engine the tempo at once: the first one reaches the engine
    /// the host built at startup, whose clock runs at 120 until it is told otherwise. It moves no
    /// pulse; a load snaps on its next pulse by itself.
    pub(in crate::native_runner) fn anchor_engine_tempo(&mut self) {
        self.pending.tempo_anchor = Some(TempoAnchor::Tempo {
            bpm: self.note_timed_bpm(),
        });
    }

    /// The tempo anchor a played pulse sends: a snap on the first pulse after a rewind or a
    /// Continue, a follow on every bar, otherwise a retime's waiting anchor.
    pub(in crate::native_runner) fn pulse_tempo_anchor(&mut self) -> Option<TempoAnchor> {
        let retime = self.pending.tempo_anchor.take();
        if self.transport.transport != RuntimeTransportState::Playing {
            return retime;
        }
        let bpm = self.note_timed_bpm();
        let pulse = self.transport.current_ppqn_pulse;
        if std::mem::take(&mut self.transport.tempo_snap_due) {
            Some(TempoAnchor::Snap { bpm, pulse })
        } else if pulse.is_multiple_of(BAR_PULSES) {
            Some(TempoAnchor::Follow { bpm, pulse })
        } else {
            retime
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
        let beat = Duration::from_secs_f64(60.0 / self.clock_bpm());
        self.transport.sync_source == SyncSource::External
            && self
                .play_live
                .external_clock
                .last_clock()
                .is_some_and(|at| {
                    self.display.transients.now().saturating_duration_since(at) > beat
                })
    }

    /// Measures the external clock with a clock that arrived at `now`, and retimes what is timed
    /// in notes once a bar has moved the tempo.
    pub(in crate::native_runner) fn observe_external_clock_tempo_at(&mut self, now: Instant) {
        if self.play_live.external_clock.observe(now).is_some() {
            self.retime_note_timed();
            if self.incoming_bpm(now) != self.menu.incoming_bpm {
                self.display.transients.mark_presentation_due();
            }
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
