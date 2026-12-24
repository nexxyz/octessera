use super::super::steal_declick::STEAL_FADE_FRAMES;
use super::super::voice_pool::PooledVoice;
use super::*;
use crate::synth::vibrato::VibratoRate;
#[cfg(test)]
use std::cell::Cell;

#[cfg(test)]
thread_local! {
    static SAMPLE_BUFFER_VIEW_RESOLVES: Cell<usize> = const { Cell::new(0) };
}

#[derive(Clone, Copy)]
pub(super) struct SampleBufferView<'a> {
    samples: &'a [f32],
    frames: usize,
    end_position: f64,
}

impl<'a> SampleBufferView<'a> {
    pub(super) fn from_buffer(buffer: &'a SampleBuffer) -> Self {
        #[cfg(test)]
        SAMPLE_BUFFER_VIEW_RESOLVES.with(|resolves| resolves.set(resolves.get() + 1));
        let frames = buffer.samples.len();
        Self {
            samples: buffer.samples.as_ref(),
            frames,
            end_position: frames as f64,
        }
    }

    pub(super) fn frames(&self) -> usize {
        self.frames
    }

    pub(super) fn end_position(&self) -> f64 {
        self.end_position
    }

    pub(super) fn mono_frame(&self, frame: usize) -> f32 {
        self.samples.get(frame).copied().unwrap_or(0.0)
    }
}

#[cfg(test)]
pub(super) fn reset_sample_buffer_view_resolves_for_test() {
    SAMPLE_BUFFER_VIEW_RESOLVES.with(|resolves| resolves.set(0));
}

#[cfg(test)]
pub(super) fn sample_buffer_view_resolves_for_test() -> usize {
    SAMPLE_BUFFER_VIEW_RESOLVES.with(Cell::get)
}

#[derive(Clone, Debug)]
pub(super) struct SampleVoice {
    pub(super) active: bool,
    pub(super) instrument_slot: u8,
    pub(super) sample_slot: usize,
    pub(super) tile: Option<u8>,
    pub(super) buffer: Option<SampleBuffer>,
    pub(super) filter_cutoff_hz: f32,
    pub(super) filter_resonance: f32,
    /// The slot's CC74/CC71 positions, taken at the start of every block.
    pub(super) filter_cc: InstrumentMod,
    /// The pitch ratio of `bend_st`, applied to `step`.
    pub(super) bend_ratio: f64,
    /// The slot's bend plus the voice's vibrato, in semitones, as of this block.
    pub(super) bend_st: f32,
    pub(super) vibrato: crate::synth::vibrato::VibratoVoice,
    pub(super) glide: crate::synth::note_glide::GlideVoice,
    /// The hit's pitch in semitones, which Glide matches chords by.
    pub(super) note_st: f32,
    /// The engine sample a note-off releases the hit on; `u64::MAX` until one comes.
    pub(super) released_sample: u64,
    pub(super) pos: f64,
    pub(super) step: f64,
    /// Where the next read goes: on to the end, or round the slot's loop.
    pub(super) cursor: super::sample_voice_loop::SampleVoiceLoop,
    pub(super) gain: f32,
    /// The hit's velocity, which a steal weighs as it does a synth note's.
    pub(super) velocity: u8,
    pub(super) filt: BiquadState,
    pub(super) shape: super::sample_voice_shape::SampleVoiceShape,
    pub(super) last_output: f32,
    pub(super) declick: StealDeclick,
    /// Silent frames left before the voice starts, for an event placed inside a block.
    pub(super) start_delay: u32,
    /// The engine sample the voice started on; among equally quiet voices the oldest goes first.
    pub(super) started_sample: u64,
}

impl SampleVoice {
    /// The read step under the slot's pitch bend this block.
    #[inline]
    pub(super) fn bent_step(&self) -> f64 {
        self.step * self.bend_ratio
    }

    /// Takes the slot's mods for the next `frames`; a moved bend or vibrato recomputes the pitch
    /// ratio once.
    #[inline]
    pub(super) fn follow_slot_mods(
        &mut self,
        mods: InstrumentMod,
        rate: &VibratoRate,
        frames: usize,
        sample_rate: u32,
    ) {
        let bend_st = crate::synth::note_glide::with_glide_st(
            crate::synth::vibrato::voice_pitch_st(
                mods.bend_st,
                &mods.vibrato,
                rate,
                &mut self.vibrato,
                frames,
                sample_rate,
            ),
            &mut self.glide,
            frames,
        );
        if bend_st != self.bend_st {
            self.bend_ratio = crate::synth::slot_bend::bend_ratio(bend_st);
            self.shape.follow_bend(bend_st);
            self.bend_st = bend_st;
        }
        self.filter_cc = mods;
    }

    pub(super) fn off() -> Self {
        Self {
            active: false,
            instrument_slot: 0,
            sample_slot: 0,
            tile: None,
            buffer: None,
            filter_cutoff_hz: 8000.0,
            filter_resonance: 20.0,
            filter_cc: InstrumentMod::new(),
            bend_ratio: 1.0,
            bend_st: 0.0,
            vibrato: Default::default(),
            glide: Default::default(),
            note_st: 0.0,
            released_sample: u64::MAX,
            pos: 0.0,
            step: 1.0,
            cursor: super::sample_voice_loop::SampleVoiceLoop::OFF,
            gain: 0.0,
            velocity: 0,
            filt: BiquadState::new(),
            shape: super::sample_voice_shape::SampleVoiceShape::off(),
            last_output: 0.0,
            declick: StealDeclick::default(),
            start_delay: 0,
            started_sample: 0,
        }
    }
}

impl PooledVoice for SampleVoice {
    fn off() -> Self {
        SampleVoice::off()
    }

    fn is_active(&self) -> bool {
        self.active
    }

    fn deactivate(&mut self) {
        self.active = false;
    }

    fn instrument_slot(&self) -> usize {
        self.instrument_slot as usize
    }

    fn declick(&self) -> &StealDeclick {
        &self.declick
    }

    fn declick_mut(&mut self) -> &mut StealDeclick {
        &mut self.declick
    }

    fn last_output(&self) -> f32 {
        self.last_output
    }

    /// Active, but its filter history went non-finite, so it would never recover. A non-finite
    /// output alone can be one bad sample in the source data, which the next sample replaces.
    fn is_poisoned(&self) -> bool {
        self.active && !self.filt.is_finite()
    }
}

#[derive(Clone, Debug)]
/// A browser audition: the file at its own pitch and level, mixed straight into the master.
pub(super) struct PreviewSampleVoice {
    pub(super) buffer: SampleBuffer,
    pub(super) pos: f64,
    pub(super) step: f64,
    /// Frames left in a Stop fade; zero while the preview plays on.
    pub(super) fade_left: u16,
}

impl PreviewSampleVoice {
    pub(super) fn begin_fade(&mut self) {
        if self.fade_left == 0 {
            self.fade_left = STEAL_FADE_FRAMES;
        }
    }

    /// The fade's gain for the next frame, counting the fade down.
    pub(super) fn fade_gain(&mut self) -> f32 {
        if self.fade_left == 0 {
            return 1.0;
        }
        self.fade_left -= 1;
        f32::from(self.fade_left + 1) / f32::from(STEAL_FADE_FRAMES + 1)
    }
}

pub(super) fn sample_slot_for_note(note: u8) -> usize {
    note.saturating_sub(SAMPLER_FIRST_NOTE)
        .min((SAMPLE_SLOTS_PER_INSTRUMENT - 1) as u8) as usize
}
