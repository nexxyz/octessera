//! The engine's tempo clock: the runner's 24-PPQN pulses in absolute output frames. It runs at
//! 120 BPM from pulse 0 until the first anchor. The runner anchors it on Start, Continue and a
//! relocate (the pulse snaps to the anchor's frame), on every bar while playing (the pulse stays
//! continuous and a small error folds into the phase rate until the next bar) and on each retime
//! (only the tempo moves). Anchors are absolute, so applying one twice changes nothing.

use super::types::{MAX_TEMPO_BPM, MIN_TEMPO_BPM};

const PULSES_PER_BEAT: f32 = 24.0;
const BAR_PULSES: f64 = 96.0;
/// The tempo before the first anchor, and the one a new Play FX voice holds until its first block.
pub(crate) const DEFAULT_BPM: f32 = 120.0;

/// Where the runner puts its clock, at the output frame its event is placed on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TempoAnchor {
    /// `pulse` sounds at the anchor's frame: Start, Continue and a relocate.
    Snap { bpm: f32, pulse: f64 },
    /// `pulse` sounds at the anchor's frame while playing, on a bar. The engine keeps its own
    /// pulse there and folds the error into the phase rate until the next bar; an error over one
    /// pulse snaps instead.
    Follow { bpm: f32, pulse: f64 },
    /// Only the tempo moves: a retime keeps the pulse where it is.
    Tempo { bpm: f32 },
}

/// The clock from one anchor on: `pulse` at `frame`, lengths at `bpm`, phases at `phase_bpm`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct TempoSegment {
    frame: u64,
    pulse: f64,
    bpm: f32,
    phase_bpm: f64,
}

impl TempoSegment {
    fn pulse_at(&self, frame: u64, sample_rate: u32) -> f64 {
        let frames = frame as f64 - self.frame as f64;
        self.pulse
            + frames * self.phase_bpm * f64::from(PULSES_PER_BEAT) / (60.0 * f64::from(sample_rate))
    }

    fn anchored(&self, anchor: TempoAnchor, frame: u64, sample_rate: u32) -> Self {
        let here = self.pulse_at(frame, sample_rate);
        let (bpm, pulse, fold) = match anchor {
            TempoAnchor::Snap { bpm, pulse } => (bpm, pulse, 1.0),
            TempoAnchor::Follow { bpm, pulse } if (pulse - here).abs() > 1.0 => (bpm, pulse, 1.0),
            TempoAnchor::Follow { bpm, pulse } => (bpm, here, 1.0 + (pulse - here) / BAR_PULSES),
            TempoAnchor::Tempo { bpm } => (bpm, here, self.phase_bpm / f64::from(self.bpm)),
        };
        let bpm = clamp_bpm(bpm);
        Self {
            frame,
            pulse,
            bpm,
            phase_bpm: f64::from(bpm) * fold,
        }
    }
}

fn clamp_bpm(bpm: f32) -> f32 {
    if bpm.is_finite() {
        bpm.clamp(MIN_TEMPO_BPM, MAX_TEMPO_BPM)
    } else {
        DEFAULT_BPM
    }
}

/// Frames in `pulses` clock pulses at `bpm`: the one length formula every synced length uses.
pub(crate) fn pulse_frames(pulses: f32, bpm: f32, sample_rate: u32) -> f32 {
    pulses * 60.0 * sample_rate as f32 / (bpm * PULSES_PER_BEAT)
}

/// The rate of a cycle `pulses` clock pulses long at `bpm`: the one rate formula every synced
/// rate uses, in f64 for a phase tempo.
pub(crate) fn pulse_hz_f64(pulses: f64, bpm: f64) -> f64 {
    bpm * f64::from(PULSES_PER_BEAT) / (60.0 * pulses)
}

/// [`pulse_hz_f64`] at a tempo lengths and free rates follow.
pub(crate) fn pulse_hz(pulses: f32, bpm: f32) -> f32 {
    pulse_hz_f64(f64::from(pulses), f64::from(bpm)) as f32
}

/// The clock at one frame: the pulse sounding there, the tempo lengths and free rates follow,
/// and the tempo a locked phase runs at, the bar's small error folded in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Beat {
    pub(crate) pulse: f64,
    pub(crate) bpm: f32,
    pub(crate) phase_bpm: f64,
}

impl Beat {
    /// The clock before its first anchor, at its first frame.
    pub(crate) const DEFAULT: Self = Self {
        pulse: 0.0,
        bpm: DEFAULT_BPM,
        phase_bpm: DEFAULT_BPM as f64,
    };

    /// How far through a cycle `pulses` long the clock is, in turns from 0 up to 1.
    pub(crate) fn cycle_turns(&self, pulses: f32) -> f64 {
        (self.pulse / f64::from(pulses)).rem_euclid(1.0)
    }

    /// The rate of a cycle `pulses` long at the phase tempo, which a locked phase runs at.
    pub(crate) fn phase_hz(&self, pulses: f32) -> f64 {
        pulse_hz_f64(f64::from(pulses), self.phase_bpm)
    }
}

/// Anchors whose frame is still ahead that the clock holds: a routing-tree source renders a block
/// ahead of the master, so anchors of two blocks can wait at once, at most one a pulse plus a
/// retime each.
const WAITING: usize = 4;

/// The clock in force: `current`, and the anchors whose frames are still ahead of the frames being
/// rendered, in frame order. Each renderer advances its own copy to its block's first frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TempoClock {
    sample_rate: u32,
    current: TempoSegment,
    waiting: [(TempoAnchor, TempoSegment); WAITING],
    waiting_len: usize,
}

impl TempoClock {
    pub(crate) fn new(sample_rate: u32) -> Self {
        let current = TempoSegment {
            frame: 0,
            pulse: 0.0,
            bpm: DEFAULT_BPM,
            phase_bpm: f64::from(DEFAULT_BPM),
        };
        Self {
            sample_rate: sample_rate.max(1),
            current,
            waiting: [(TempoAnchor::Tempo { bpm: DEFAULT_BPM }, current); WAITING],
            waiting_len: 0,
        }
    }

    fn waiting(&self) -> &[(TempoAnchor, TempoSegment)] {
        &self.waiting[..self.waiting_len]
    }

    /// How many waiting anchors have taken over by `frame`.
    fn reached(&self, frame: u64) -> usize {
        self.waiting()
            .iter()
            .take_while(|(_, segment)| segment.frame <= frame)
            .count()
    }

    fn segment_at(&self, frame: u64) -> &TempoSegment {
        match self.reached(frame) {
            0 => &self.current,
            reached => &self.waiting[reached - 1].1,
        }
    }

    /// Anchors the clock at `frame`, among the waiting anchors in frame order; one on a waiting
    /// anchor's frame replaces it (a Tempo there only retimes it, so a Snap or Follow keeps its
    /// pulse), and the waiting anchors after it re-anchor on it. With every place taken the
    /// earliest waiting anchor takes over first, or, when the new anchor comes before it, gives up
    /// its place, so no anchor builds on a clock from after its own frame.
    pub(crate) fn anchor(&mut self, anchor: TempoAnchor, frame: u64) {
        let mut at = self
            .waiting()
            .iter()
            .take_while(|(_, s)| s.frame < frame)
            .count();
        let same_frame = self
            .waiting()
            .get(at)
            .filter(|(_, s)| s.frame == frame)
            .map(|(waiting, _)| *waiting);
        let anchor = match (anchor, same_frame) {
            (TempoAnchor::Tempo { bpm }, Some(TempoAnchor::Snap { pulse, .. })) => {
                TempoAnchor::Snap { bpm, pulse }
            }
            (TempoAnchor::Tempo { bpm }, Some(TempoAnchor::Follow { pulse, .. })) => {
                TempoAnchor::Follow { bpm, pulse }
            }
            _ => anchor,
        };
        let replaces = same_frame.is_some() || (self.waiting_len == WAITING && at == 0);
        if !replaces {
            if self.waiting_len == WAITING {
                self.take_over(1);
                at = at.saturating_sub(1);
            }
            self.waiting.copy_within(at..self.waiting_len, at + 1);
            self.waiting_len += 1;
        }
        self.waiting[at] = (
            anchor,
            TempoSegment {
                frame,
                ..self.current
            },
        );
        for index in at..self.waiting_len {
            let base = match index {
                0 => self.current,
                _ => self.waiting[index - 1].1,
            };
            let (anchor, segment) = self.waiting[index];
            self.waiting[index].1 = base.anchored(anchor, segment.frame, self.sample_rate);
        }
    }

    /// Lets the waiting anchors take over once `frame`, the first frame of the next block,
    /// reaches them.
    pub(crate) fn advance_to(&mut self, frame: u64) {
        self.take_over(self.reached(frame));
    }

    fn take_over(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        self.current = self.waiting[count - 1].1;
        self.waiting.copy_within(count..self.waiting_len, 0);
        self.waiting_len -= count;
    }

    /// The tempo lengths follow, as the last anchor the clock advanced to set it.
    pub(crate) fn bpm(&self) -> f32 {
        self.current.bpm
    }

    /// The clock at `frame`, anchors waiting before it included: what a block starting there
    /// reads once.
    pub(crate) fn beat_at(&self, frame: u64) -> Beat {
        let segment = self.segment_at(frame);
        Beat {
            pulse: segment.pulse_at(frame, self.sample_rate),
            bpm: segment.bpm,
            phase_bpm: segment.phase_bpm,
        }
    }

    /// The pulse sounding at `frame`.
    #[cfg(test)]
    fn pulse_at(&self, frame: u64) -> f64 {
        self.segment_at(frame).pulse_at(frame, self.sample_rate)
    }

    #[cfg(test)]
    fn phase_bpm_at(&self, frame: u64) -> f64 {
        self.segment_at(frame).phase_bpm
    }
}

#[cfg(test)]
mod tests;
