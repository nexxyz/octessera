//! Stop and Panic are one cut. Every voice fades out over one steal fade while the master output
//! dips to silence over the same frames and stays silent to the end of that block; the bus, master
//! and Play FX tails are cleared there, and the master is back at full level from the next block.
//! A note struck during the cut starts at that block, so it keeps its whole attack.

use super::super::steal_declick::STEAL_FADE_FRAMES;

const STEP: f32 = 1.0 / STEAL_FADE_FRAMES as f32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum MasterCut {
    #[default]
    Idle,
    /// Frames left until the master is silent, and the clock of the first frame after the cut.
    Cutting { frames_left: u16, end: u64 },
}

impl MasterCut {
    /// Starts the dip at `start`; the cut ends with the block of `block_frames` it falls silent in.
    pub(super) fn begin(&mut self, start: u64, block_frames: usize) {
        if *self != Self::Idle {
            return;
        }
        let fade = usize::from(STEAL_FADE_FRAMES);
        let block = if block_frames == 0 {
            fade
        } else {
            block_frames
        };
        *self = Self::Cutting {
            frames_left: STEAL_FADE_FRAMES,
            end: start + fade.div_ceil(block).saturating_mul(block) as u64,
        };
    }

    /// The clock a note struck now starts at: after the cut, so the dip leaves its attack alone.
    pub(super) fn start_after(&self, clock: u64) -> u64 {
        match self {
            Self::Idle => clock,
            Self::Cutting { end, .. } => clock.max(*end),
        }
    }

    /// Applies the cut's gain to one master block; true once the block ends silent, when the
    /// FX tails are to be cleared.
    pub(super) fn apply(&mut self, left: &mut [f32], right: &mut [f32]) -> bool {
        let Self::Cutting { frames_left, .. } = self else {
            return false;
        };
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            *frames_left = frames_left.saturating_sub(1);
            let gain = f32::from(*frames_left) * STEP;
            *l *= gain;
            *r *= gain;
        }
        let silent = *frames_left == 0;
        if silent {
            *self = Self::Idle;
        }
        silent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_to_silence_in_one_quantum_and_holds_it_to_the_block_end() {
        let frames = usize::from(STEAL_FADE_FRAMES);
        let mut cut = MasterCut::default();
        cut.begin(1_000, frames * 2);
        assert_eq!(cut.start_after(1_000), 1_000 + frames as u64 * 2);
        let (mut left, mut right) = (vec![1.0; frames * 2], vec![-1.0; frames * 2]);
        assert!(cut.apply(&mut left, &mut right));
        assert!(left
            .windows(2)
            .all(|pair| pair[0] - pair[1] <= STEP + 1.0e-6));
        assert!(left[frames - 1..].iter().all(|sample| *sample == 0.0));
        assert_eq!(right[0], -left[0]);
        assert_eq!(cut, MasterCut::Idle);
        assert_eq!(cut.start_after(1_000), 1_000);
    }

    #[test]
    fn short_blocks_carry_the_fall_on_and_end_the_cut_on_a_block_edge() {
        let mut cut = MasterCut::default();
        cut.begin(0, 48);
        assert_eq!(cut.start_after(0), 144);
        let (mut left, mut right) = (vec![1.0; 48], vec![1.0; 48]);
        assert!(!cut.apply(&mut left, &mut right));
        cut.begin(48, 48);
        assert_eq!(
            cut,
            MasterCut::Cutting {
                frames_left: STEAL_FADE_FRAMES - 48,
                end: 144
            }
        );
    }
}
