//! Where a sample voice reads next: once to the end, round a forward loop whose tail crossfades
//! into its head, or back and forth between the loop points. A voice picks its cursor when it
//! starts, and each block runs the read loop built for that cursor.

use super::super::types::{SampleLoopMode, SamplePlaybackConfig};
use super::sample_voice::SampleBufferView;
use crate::synth::SampleBuffer;

/// A forward loop shorter than this, in seconds of the sample, plays with a hard seam: a
/// crossfade would smear a grain or a single cycle.
const LOOP_FADE_MIN_LOOP_SECONDS: f64 = 0.020;

/// How a cursor reads the input at a position. A block picks one for its whole read loop.
pub(super) trait SampleInterpolation {
    fn at(source: &SampleBufferView, pos: f64) -> f32;

    /// The input at `pos` inside the loop over frames `start..end`, whose neighbours wrap round
    /// the loop instead of reading the frames outside it.
    fn at_in_loop(source: &SampleBufferView, pos: f64, start: usize, end: usize) -> f32;
}

/// Playback at the sample's own rate from a whole frame stays on whole frames, so it reads them
/// as they are.
pub(super) struct WholeFrames;

impl SampleInterpolation for WholeFrames {
    #[inline(always)]
    fn at(source: &SampleBufferView, pos: f64) -> f32 {
        source.mono_frame(pos as usize)
    }

    #[inline(always)]
    fn at_in_loop(source: &SampleBufferView, pos: f64, _start: usize, _end: usize) -> f32 {
        Self::at(source, pos)
    }
}

/// 4-point, 3rd-order Hermite between frames; the neighbours clamp to the sample's first and
/// last frame. It passes exactly through every frame.
pub(super) struct Hermite;

impl SampleInterpolation for Hermite {
    #[inline(always)]
    fn at(source: &SampleBufferView, pos: f64) -> f32 {
        let frame = pos as usize;
        let t = (pos - frame as f64) as f32;
        let last = source.frames() - 1;
        let before = source.mono_frame(frame.saturating_sub(1));
        let x0 = source.mono_frame(frame);
        let x1 = source.mono_frame((frame + 1).min(last));
        let x2 = source.mono_frame((frame + 2).min(last));
        Self::interpolate([before, x0, x1, x2], t)
    }

    #[inline(always)]
    fn at_in_loop(source: &SampleBufferView, pos: f64, start: usize, end: usize) -> f32 {
        let frame = pos as usize;
        let t = (pos - frame as f64) as f32;
        let wrap = |frame: usize| {
            if frame >= end {
                start + (frame - end)
            } else {
                frame
            }
        };
        let before = if frame == start {
            end - 1
        } else {
            frame.saturating_sub(1)
        };
        Self::interpolate(
            [
                source.mono_frame(before),
                source.mono_frame(frame),
                source.mono_frame(wrap(frame + 1)),
                source.mono_frame(wrap(frame + 2)),
            ],
            t,
        )
    }
}

impl Hermite {
    #[inline(always)]
    fn interpolate([before, x0, x1, x2]: [f32; 4], t: f32) -> f32 {
        let c1 = 0.5 * (x1 - before);
        let c2 = before - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
        let c3 = 0.5 * (x2 - before) + 1.5 * (x0 - x1);
        ((c3 * t + c2) * t + c1) * t + x0
    }
}

/// Reads the input at `pos` and moves `pos` on by `step`; `None` once a one-shot read has run
/// off the end of the sample.
pub(super) trait SampleCursor: Copy {
    fn read<I: SampleInterpolation>(
        &mut self,
        source: &SampleBufferView,
        pos: &mut f64,
        step: f64,
    ) -> Option<f32>;
    fn into_loop(self) -> SampleVoiceLoop;
}

#[derive(Clone, Copy, Debug)]
pub(super) enum SampleVoiceLoop {
    Once(OnceThrough),
    Forward(ForwardLoop),
    HardSeam(HardSeamLoop),
    PingPong(PingPongLoop),
}

impl SampleVoiceLoop {
    pub(super) const OFF: Self = Self::Once(OnceThrough);

    /// The cursor for a voice and the frame it starts on. A loop that would be shorter than two
    /// frames plays once instead; a looping start past Loop End begins at Loop Start.
    pub(super) fn start(playback: &SamplePlaybackConfig, buffer: &SampleBuffer) -> (Self, f64) {
        let frames = buffer.samples.len() / usize::from(buffer.channels.max(1));
        let at = |pct: f32| (frames as f64 * f64::from(pct) / 100.0).floor();
        let start = at(playback.start_pct);
        let loop_start = at(playback.loop_start_pct);
        let loop_end = at(playback.loop_end_pct);
        let loop_frames = loop_end - loop_start;
        if playback.loop_mode == SampleLoopMode::Off || loop_frames < 2.0 {
            return (Self::OFF, start);
        }
        let start = if start >= loop_end { loop_start } else { start };
        let cursor = if playback.loop_mode == SampleLoopMode::Forward {
            let rate = f64::from(buffer.sample_rate);
            let fade = if loop_frames < LOOP_FADE_MIN_LOOP_SECONDS * rate {
                0.0
            } else {
                (f64::from(playback.loop_fade_ms) / 1000.0 * rate)
                    .round()
                    .min((loop_frames / 2.0).floor())
            };
            if fade > 0.0 {
                Self::Forward(ForwardLoop {
                    end: loop_end,
                    fade_start: loop_end - fade,
                    inverse_fade: (1.0 / fade) as f32,
                    jump: loop_frames - fade,
                })
            } else {
                Self::HardSeam(HardSeamLoop {
                    start: loop_start as usize,
                    end: loop_end as usize,
                })
            }
        } else {
            Self::PingPong(PingPongLoop {
                start: loop_start,
                end: loop_end - 1.0,
                reverse: false,
            })
        };
        (cursor, start)
    }
}

/// Plays to the end of the sample, then stops.
#[derive(Clone, Copy, Debug)]
pub(super) struct OnceThrough;

impl SampleCursor for OnceThrough {
    #[inline(always)]
    fn read<I: SampleInterpolation>(
        &mut self,
        source: &SampleBufferView,
        pos: &mut f64,
        step: f64,
    ) -> Option<f32> {
        if *pos >= source.end_position() {
            return None;
        }
        let input = I::at(source, *pos);
        *pos += step;
        Some(input)
    }

    fn into_loop(self) -> SampleVoiceLoop {
        SampleVoiceLoop::Once(self)
    }
}

/// Loops forward: over the last `fade` frames before Loop End it blends linearly into the
/// first `fade` frames after Loop Start, then jumps on past them, so the seam never steps (noise
/// can dip about 3 dB mid-fade) and each pass lasts the loop less the fade.
#[derive(Clone, Copy, Debug)]
pub(super) struct ForwardLoop {
    end: f64,
    fade_start: f64,
    inverse_fade: f32,
    jump: f64,
}

impl SampleCursor for ForwardLoop {
    #[inline(always)]
    fn read<I: SampleInterpolation>(
        &mut self,
        source: &SampleBufferView,
        pos: &mut f64,
        step: f64,
    ) -> Option<f32> {
        let at = *pos;
        let mut input = I::at(source, at);
        if at >= self.fade_start {
            let blend = (at - self.fade_start) as f32 * self.inverse_fade;
            input += (I::at(source, at - self.jump) - input) * blend;
        }
        let next = at + step;
        *pos = if next >= self.end {
            self.end - self.jump + (next - self.end) % self.jump
        } else {
            next
        };
        Some(input)
    }

    fn into_loop(self) -> SampleVoiceLoop {
        SampleVoiceLoop::Forward(self)
    }
}

/// Loops forward with no fade: it jumps straight from Loop End to Loop Start, and reads its
/// interpolation neighbours round the loop, so a transposed single cycle stays one smooth wave.
#[derive(Clone, Copy, Debug)]
pub(super) struct HardSeamLoop {
    start: usize,
    end: usize,
}

impl SampleCursor for HardSeamLoop {
    #[inline(always)]
    fn read<I: SampleInterpolation>(
        &mut self,
        source: &SampleBufferView,
        pos: &mut f64,
        step: f64,
    ) -> Option<f32> {
        let input = I::at_in_loop(source, *pos, self.start, self.end);
        let end = self.end as f64;
        let length = (self.end - self.start) as f64;
        let next = *pos + step;
        *pos = if next >= end {
            end - length + (next - end) % length
        } else {
            next
        };
        Some(input)
    }

    fn into_loop(self) -> SampleVoiceLoop {
        SampleVoiceLoop::HardSeam(self)
    }
}

/// Bounces between Loop Start and the last frame before Loop End; the turn mirrors the read
/// position, so the waveform stays continuous.
#[derive(Clone, Copy, Debug)]
pub(super) struct PingPongLoop {
    start: f64,
    end: f64,
    reverse: bool,
}

impl SampleCursor for PingPongLoop {
    #[inline(always)]
    fn read<I: SampleInterpolation>(
        &mut self,
        source: &SampleBufferView,
        pos: &mut f64,
        step: f64,
    ) -> Option<f32> {
        let input = I::at(source, *pos);
        if self.reverse {
            let next = *pos - step;
            if next < self.start {
                *pos = (2.0 * self.start - next).min(self.end);
                self.reverse = false;
            } else {
                *pos = next;
            }
        } else {
            let next = *pos + step;
            if next > self.end {
                *pos = (2.0 * self.end - next).max(self.start);
                self.reverse = true;
            } else {
                *pos = next;
            }
        }
        Some(input)
    }

    fn into_loop(self) -> SampleVoiceLoop {
        SampleVoiceLoop::PingPong(self)
    }
}

#[cfg(test)]
mod tests;
