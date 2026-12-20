//! An instrument slot's Glide: each new note slides into its pitch from the previous chord's,
//! linearly in semitones over Glide Time. Notes that start on the same frame form a chord; a
//! chord's notes take the previous chord's notes in pitch order, extras and single notes the
//! nearest previous pitch. In Legato mode only a chord that starts while another note of the slot
//! is still held glides.

use super::scalar_param::ScalarMutation;
use serde::{Deserialize, Serialize};

pub const GLIDE_TIME_MS_MAX: f32 = 2000.0;

/// Notes a chord keeps for the next one to glide from: the largest slot voice limit.
const CHORD_NOTES: usize = super::types::MAX_SYNTH_VOICES_PER_SLOT;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GlideMode {
    #[default]
    Always,
    Legato,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GlideConfig {
    pub time_ms: f32,
    pub mode: GlideMode,
}

impl GlideConfig {
    /// Whether new notes glide at all; at Glide Time 0 every voice keeps the plain path.
    #[inline(always)]
    pub(super) fn is_active(&self) -> bool {
        self.time_ms > 0.0
    }

    pub(super) fn clamped(self) -> Self {
        Self {
            time_ms: self.time_ms.clamp(0.0, GLIDE_TIME_MS_MAX),
            mode: self.mode,
        }
    }

    pub(super) fn set_time_ms(&mut self, value: f32) -> ScalarMutation {
        if !value.is_finite() {
            return ScalarMutation::Rejected;
        }
        let value = value.clamp(0.0, GLIDE_TIME_MS_MAX);
        if self.time_ms.to_bits() == value.to_bits() {
            return ScalarMutation::Unchanged;
        }
        self.time_ms = value;
        ScalarMutation::Changed
    }

    /// Legato takes `1`, Always `0`.
    pub(super) fn set_legato(&mut self, value: f32) -> ScalarMutation {
        if !value.is_finite() {
            return ScalarMutation::Rejected;
        }
        let mode = if value >= 0.5 {
            GlideMode::Legato
        } else {
            GlideMode::Always
        };
        if self.mode == mode {
            return ScalarMutation::Unchanged;
        }
        self.mode = mode;
        ScalarMutation::Changed
    }
}

/// One voice's slide: the pitch offset it starts from and how many frames it still has to go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct GlideVoice {
    from_st: f32,
    remaining: u32,
    total: u32,
}

impl GlideVoice {
    /// A slide from `from_st` semitones off the note to the note over the slot's Glide Time.
    pub(super) fn start(from_st: f32, config: &GlideConfig, sample_rate: u32) -> Self {
        let total = (config.time_ms * 0.001 * sample_rate as f32).round() as u32;
        if total == 0 || from_st == 0.0 || !from_st.is_finite() {
            return Self::default();
        }
        Self {
            from_st,
            remaining: total,
            total,
        }
    }

    #[inline(always)]
    pub(super) fn is_active(&self) -> bool {
        self.remaining > 0
    }

    /// The offset in semitones for the block starting now, then moves the slide `frames` on.
    #[inline]
    pub(super) fn next_block_st(&mut self, frames: usize) -> f32 {
        let offset = self.from_st * self.remaining as f32 / self.total as f32;
        self.remaining = self.remaining.saturating_sub(frames as u32);
        offset
    }
}

/// The pitch a voice plays this block: its bend and vibrato pitch plus its slide while it runs.
#[inline(always)]
pub(super) fn with_glide_st(pitch_st: f32, glide: &mut GlideVoice, frames: usize) -> f32 {
    if glide.is_active() {
        pitch_st + glide.next_block_st(frames)
    } else {
        pitch_st
    }
}

/// A slot's current chord and the one before it, as note pitches in semitones, sorted low to
/// high.
#[derive(Clone, Copy, Debug)]
pub(super) struct GlideChords {
    clock: u64,
    current: [f32; CHORD_NOTES],
    current_len: usize,
    previous: [f32; CHORD_NOTES],
    previous_len: usize,
    /// Whether the current chord glides: always in Always mode, in Legato mode only when another
    /// note was held as it started.
    glides: bool,
}

impl Default for GlideChords {
    fn default() -> Self {
        Self {
            clock: u64::MAX,
            current: [0.0; CHORD_NOTES],
            current_len: 0,
            previous: [0.0; CHORD_NOTES],
            previous_len: 0,
            glides: false,
        }
    }
}

impl GlideChords {
    /// Adds a note starting at `clock`: a new frame closes the current chord and starts the next,
    /// which glides when `held` says another note of the slot is still held, or in Always mode.
    pub(super) fn note_on(
        &mut self,
        clock: u64,
        pitch_st: f32,
        mode: GlideMode,
        held: impl FnOnce() -> bool,
    ) {
        if clock != self.clock {
            if self.current_len > 0 {
                self.previous = self.current;
                self.previous_len = self.current_len;
            }
            self.clock = clock;
            self.current_len = 0;
            self.glides = mode == GlideMode::Always || held();
        }
        if self.current_len == CHORD_NOTES {
            return;
        }
        let at = self.current[..self.current_len].partition_point(|pitch| *pitch <= pitch_st);
        self.current.copy_within(at..self.current_len, at + 1);
        self.current[at] = pitch_st;
        self.current_len += 1;
    }

    /// The frame the current chord started on.
    pub(super) fn clock(&self) -> u64 {
        self.clock
    }

    /// The pitch the current chord's note at `pitch_st` glides from, if it glides: the previous
    /// chord's note of the same rank, or for a single note or an extra one the nearest previous
    /// pitch.
    pub(super) fn source_st(&self, pitch_st: f32) -> Option<f32> {
        if !self.glides || self.previous_len == 0 {
            return None;
        }
        let previous = &self.previous[..self.previous_len];
        let rank = self.current[..self.current_len].partition_point(|pitch| *pitch < pitch_st);
        if self.current_len > 1 && rank < previous.len() {
            return Some(previous[rank]);
        }
        previous.iter().copied().reduce(|best, next| {
            if (next - pitch_st).abs() < (best - pitch_st).abs() {
                next
            } else {
                best
            }
        })
    }
}

#[cfg(test)]
mod tests;
