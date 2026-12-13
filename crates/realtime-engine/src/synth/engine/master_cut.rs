//! Stop and Panic are one cut. Every voice fades out over one steal fade while the master output
//! dips to silence over the same quantum; the bus, master and Play FX tails are cleared at the
//! end of that block, and the master comes back over the next quantum.

use super::super::steal_declick::STEAL_FADE_FRAMES;

const STEP: f32 = 1.0 / STEAL_FADE_FRAMES as f32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum MasterCut {
    #[default]
    Idle,
    /// Frames left until the master is silent.
    Falling(u16),
    /// Frames left until the master is back at full level.
    Rising(u16),
}

impl MasterCut {
    /// Starts the dip from the master's current level.
    pub(super) fn begin(&mut self) {
        *self = match *self {
            Self::Idle => Self::Falling(STEAL_FADE_FRAMES),
            Self::Falling(left) => Self::Falling(left),
            Self::Rising(left) => Self::Falling(STEAL_FADE_FRAMES - left),
        };
    }

    /// Applies the cut's gain to one master block; true once the block ends silent, when the
    /// FX tails are to be cleared.
    pub(super) fn apply(&mut self, left: &mut [f32], right: &mut [f32]) -> bool {
        match self {
            Self::Idle => false,
            Self::Falling(frames_left) => {
                for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                    *frames_left = frames_left.saturating_sub(1);
                    let gain = f32::from(*frames_left) * STEP;
                    *l *= gain;
                    *r *= gain;
                }
                let silent = *frames_left == 0;
                if silent {
                    *self = Self::Rising(STEAL_FADE_FRAMES);
                }
                silent
            }
            Self::Rising(frames_left) => {
                for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                    *frames_left = frames_left.saturating_sub(1);
                    let gain = 1.0 - f32::from(*frames_left) * STEP;
                    *l *= gain;
                    *r *= gain;
                }
                if *frames_left == 0 {
                    *self = Self::Idle;
                }
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_to_silence_in_one_quantum_then_rises_back() {
        let frames = usize::from(STEAL_FADE_FRAMES);
        let mut cut = MasterCut::default();
        cut.begin();
        let (mut left, mut right) = (vec![1.0; frames], vec![-1.0; frames]);
        assert!(cut.apply(&mut left, &mut right));
        assert_eq!(left[frames - 1], 0.0);
        assert!(left
            .windows(2)
            .all(|pair| pair[0] - pair[1] <= STEP + 1.0e-6));
        assert_eq!(right[0], -left[0]);
        let (mut left, mut right) = (vec![1.0; frames], vec![1.0; frames]);
        assert!(!cut.apply(&mut left, &mut right));
        assert!(left
            .windows(2)
            .all(|pair| pair[1] - pair[0] <= STEP + 1.0e-6));
        assert_eq!(left[frames - 1], 1.0);
        assert_eq!(cut, MasterCut::Idle);
    }

    #[test]
    fn a_cut_while_rising_falls_from_the_current_level() {
        let mut cut = MasterCut::Rising(STEAL_FADE_FRAMES / 4);
        cut.begin();
        assert_eq!(cut, MasterCut::Falling(STEAL_FADE_FRAMES * 3 / 4));
    }

    #[test]
    fn a_short_block_keeps_the_rest_of_the_fall_for_the_next() {
        let mut cut = MasterCut::default();
        cut.begin();
        let (mut left, mut right) = (vec![1.0; 16], vec![1.0; 16]);
        assert!(!cut.apply(&mut left, &mut right));
        assert_eq!(cut, MasterCut::Falling(STEAL_FADE_FRAMES - 16));
    }
}
