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

/// The clock in force: `current`, and the latest anchor while its frame is still ahead of the
/// frames being rendered. A routing-tree source renders a block ahead of the master, so it reaches
/// an anchor's frame first; each renderer advances its own copy to its block's first frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TempoClock {
    sample_rate: u32,
    current: TempoSegment,
    pending: Option<TempoSegment>,
}

impl TempoClock {
    pub(crate) fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            current: TempoSegment {
                frame: 0,
                pulse: 0.0,
                bpm: DEFAULT_BPM,
                phase_bpm: f64::from(DEFAULT_BPM),
            },
            pending: None,
        }
    }

    fn segment_at(&self, frame: u64) -> &TempoSegment {
        match &self.pending {
            Some(pending) if pending.frame <= frame => pending,
            _ => &self.current,
        }
    }

    /// Anchors the clock at `frame`. An anchor before a waiting one replaces it; one after it
    /// lets the waiting one take over first.
    pub(crate) fn anchor(&mut self, anchor: TempoAnchor, frame: u64) {
        let segment = self
            .segment_at(frame)
            .anchored(anchor, frame, self.sample_rate);
        if let Some(pending) = self.pending.filter(|pending| pending.frame < frame) {
            self.current = pending;
        }
        self.pending = Some(segment);
    }

    /// Lets a waiting anchor take over once `frame`, the first frame of the next block, reaches
    /// it.
    pub(crate) fn advance_to(&mut self, frame: u64) {
        if let Some(pending) = self.pending.filter(|pending| pending.frame <= frame) {
            self.current = pending;
            self.pending = None;
        }
    }

    /// The tempo lengths follow, as the last anchor the clock advanced to set it.
    pub(crate) fn bpm(&self) -> f32 {
        self.current.bpm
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
