use super::super::runtime_state::InstrumentMod;
use super::super::types::INSTRUMENT_SLOT_COUNT;
use super::sample_voice::{SampleBufferView, SampleVoice};
use super::sample_voice_loop::{
    Hermite, SampleCursor, SampleInterpolation, SampleVoiceLoop, WholeFrames,
};
use crate::synth::vibrato::VibratoRate;

#[derive(Clone, Copy)]
pub(super) struct SampleSourceContext {
    pub(super) sample_rate: u32,
    pub(super) mods: [InstrumentMod; INSTRUMENT_SLOT_COUNT],
    pub(super) vibrato_rates: [VibratoRate; INSTRUMENT_SLOT_COUNT],
}

/// The frame path, which picks the voice's cursor every frame; the block paths pick it once.
#[cfg(test)]
pub(super) fn render_sample_voice_frame(voice: &mut SampleVoice, sample_rate: u32) -> Option<f32> {
    match voice.cursor {
        SampleVoiceLoop::Once(cursor) => render_sample_voice_frame_once(voice, cursor, sample_rate),
        SampleVoiceLoop::Forward(cursor) => {
            render_sample_voice_frame_once(voice, cursor, sample_rate)
        }
        SampleVoiceLoop::HardSeam(cursor) => {
            render_sample_voice_frame_once(voice, cursor, sample_rate)
        }
        SampleVoiceLoop::PingPong(cursor) => {
            render_sample_voice_frame_once(voice, cursor, sample_rate)
        }
    }
}

#[cfg(test)]
fn render_sample_voice_frame_once(
    voice: &mut SampleVoice,
    mut cursor: impl SampleCursor,
    sample_rate: u32,
) -> Option<f32> {
    let sample = if !voice.active {
        None
    } else if let Some(buffer) = voice.buffer.take() {
        let view = SampleBufferView::from_buffer(&buffer);
        let filter = SampleFilterTarget::of(voice);
        let sample = render_sample_voice_frame_with::<Hermite>(
            voice,
            &view,
            &mut cursor,
            filter,
            sample_rate,
        );
        voice.buffer = Some(buffer);
        sample
    } else {
        voice.active = false;
        None
    };
    voice.cursor = cursor.into_loop();
    sample
}

/// One frame of a voice whose buffer `view` reads toward `filter`; the voice's own buffer is out
/// meanwhile.
#[inline(always)]
fn render_sample_voice_frame_with<I: SampleInterpolation>(
    voice: &mut SampleVoice,
    view: &SampleBufferView,
    cursor: &mut impl SampleCursor,
    filter: SampleFilterTarget,
    sample_rate: u32,
) -> Option<f32> {
    let SampleFilterTarget { q, cutoff_hz } = filter;
    if !voice.active {
        return None;
    }
    if view.frames() == 0 {
        voice.active = false;
        return None;
    }
    let step = voice.bent_step();
    let Some(sample) = cursor.read::<I>(view, &mut voice.pos, step) else {
        voice.active = false;
        return None;
    };
    let amp = if voice.shape.is_static() {
        let cutoff = voice.shape.static_cutoff(cutoff_hz, sample_rate);
        voice
            .filt
            .prepare(voice.shape.filter_kind, cutoff, q, sample_rate);
        1.0
    } else if let Some(amp) = voice
        .shape
        .next_frame(&mut voice.filt, cutoff_hz, q, sample_rate)
    {
        amp
    } else {
        voice.active = false;
        return None;
    };
    let filtered = voice.filt.process_prepared(sample).clamp(-8.0, 8.0);
    Some(filtered * voice.gain * amp)
}

pub(super) fn render_sample_voice_block(
    voice: &mut SampleVoice,
    frames: usize,
    sample_rate: u32,
    samples: &mut [f32],
) -> usize {
    let lead = if voice.start_delay > 0 && voice.active {
        let lead = (voice.start_delay as usize).min(frames);
        voice.start_delay -= lead as u32;
        samples[..lead].fill(0.0);
        lead
    } else {
        0
    };
    let release = voice.shape.release_frame_in_block(frames);
    let split = release.map_or(frames, |release| release.max(lead));
    let mut rendered =
        lead + render_sample_source_block(voice, split - lead, sample_rate, &mut samples[lead..]);
    if release.is_some() {
        voice.shape.begin_pending_release(sample_rate);
        rendered +=
            render_sample_source_block(voice, frames - split, sample_rate, &mut samples[split..]);
    }
    let Some(faded) = voice.declick.finish_block(
        &mut voice.last_output,
        &mut samples[..rendered],
        sample_rate,
    ) else {
        return rendered;
    };
    voice.active = false;
    faded
}

fn render_sample_source_block(
    voice: &mut SampleVoice,
    frames: usize,
    sample_rate: u32,
    samples: &mut [f32],
) -> usize {
    if frames == 0 || !voice.active {
        return 0;
    }
    let Some(buffer) = voice.buffer.as_ref() else {
        voice.active = false;
        return 0;
    };
    let buffer_frames = buffer.samples.len();
    if buffer_frames == 0 || voice.pos >= buffer_frames as f64 {
        voice.active = false;
        return 0;
    }
    if voice.bent_step() == 1.0 && voice.pos.fract() == 0.0 {
        render_source_block_as::<WholeFrames>(voice, frames, sample_rate, samples)
    } else {
        render_source_block_as::<Hermite>(voice, frames, sample_rate, samples)
    }
}

/// Picks the cursor and the interpolation once per block, so each pair runs its own loop.
#[inline(always)]
fn render_source_block_as<I: SampleInterpolation>(
    voice: &mut SampleVoice,
    frames: usize,
    sample_rate: u32,
    samples: &mut [f32],
) -> usize {
    match voice.cursor {
        SampleVoiceLoop::Once(cursor) => {
            render_source_block_with::<I>(voice, cursor, frames, sample_rate, samples)
        }
        SampleVoiceLoop::Forward(cursor) => {
            render_source_block_with::<I>(voice, cursor, frames, sample_rate, samples)
        }
        SampleVoiceLoop::HardSeam(cursor) => {
            render_source_block_with::<I>(voice, cursor, frames, sample_rate, samples)
        }
        SampleVoiceLoop::PingPong(cursor) => {
            render_source_block_with::<I>(voice, cursor, frames, sample_rate, samples)
        }
    }
}

#[inline(always)]
fn render_source_block_with<I: SampleInterpolation>(
    voice: &mut SampleVoice,
    mut cursor: impl SampleCursor,
    frames: usize,
    sample_rate: u32,
    samples: &mut [f32],
) -> usize {
    if !voice.shape.is_static() {
        let rendered =
            render_shaped_sample_voice_block::<I>(voice, &mut cursor, frames, sample_rate, samples);
        voice.cursor = cursor.into_loop();
        return rendered;
    }
    let Some(buffer) = voice.buffer.as_ref() else {
        return 0;
    };
    let buffer_view = SampleBufferView::from_buffer(buffer);
    let q = sample_filter_q(voice);
    let cutoff = voice
        .shape
        .static_cutoff(sample_filter_cutoff_hz(voice), sample_rate);
    voice
        .filt
        .prepare(voice.shape.filter_kind, cutoff, q, sample_rate);
    let read = PlainSampleRead {
        view: &buffer_view,
        step: voice.bent_step(),
        gain: voice.gain,
    };
    let (rendered_frames, ended) = if voice.filt.is_open() {
        read.frames::<I>(
            &mut cursor,
            &mut voice.pos,
            &mut samples[..frames],
            |input| input,
        )
    } else {
        let filt = &mut voice.filt;
        read.frames::<I>(
            &mut cursor,
            &mut voice.pos,
            &mut samples[..frames],
            |input| filt.process_prepared(input),
        )
    };
    voice.cursor = cursor.into_loop();
    if ended {
        voice.active = false;
    }
    rendered_frames
}

/// One plain block of sample reading; the filter is a closure so an open filter compiles to its
/// own loop with no filter work at all.
struct PlainSampleRead<'a> {
    view: &'a SampleBufferView<'a>,
    step: f64,
    gain: f32,
}

impl PlainSampleRead<'_> {
    #[inline(always)]
    fn frames<I: SampleInterpolation>(
        &self,
        cursor: &mut impl SampleCursor,
        pos: &mut f64,
        samples: &mut [f32],
        mut filter: impl FnMut(f32) -> f32,
    ) -> (usize, bool) {
        let mut rendered_frames = 0;
        for sample in samples.iter_mut() {
            let Some(input) = cursor.read::<I>(self.view, pos, self.step) else {
                return (rendered_frames, true);
            };
            let filtered = filter(input).clamp(-8.0, 8.0);
            *sample = filtered * self.gain;
            rendered_frames += 1;
        }
        (rendered_frames, false)
    }
}

/// The enveloped variant of the block loop, kept separate so plain voices stay on the plain loop;
/// it ends the voice when the amp envelope's release reaches zero.
fn render_shaped_sample_voice_block<I: SampleInterpolation>(
    voice: &mut SampleVoice,
    cursor: &mut impl SampleCursor,
    frames: usize,
    sample_rate: u32,
    samples: &mut [f32],
) -> usize {
    let Some(buffer) = voice.buffer.take() else {
        voice.active = false;
        return 0;
    };
    let view = SampleBufferView::from_buffer(&buffer);
    let filter = SampleFilterTarget::of(voice);
    let mut rendered_frames = 0;
    for sample in samples[..frames].iter_mut() {
        let Some(value) =
            render_sample_voice_frame_with::<I>(voice, &view, cursor, filter, sample_rate)
        else {
            break;
        };
        *sample = value;
        rendered_frames += 1;
        if !voice.active {
            break;
        }
    }
    voice.buffer = Some(buffer);
    rendered_frames
}

/// A voice's filter Q and base cutoff, CC lanes applied; the lanes change once per block, so a
/// block computes them once.
#[derive(Clone, Copy)]
struct SampleFilterTarget {
    q: f32,
    cutoff_hz: f32,
}

impl SampleFilterTarget {
    fn of(voice: &SampleVoice) -> Self {
        Self {
            q: sample_filter_q(voice),
            cutoff_hz: sample_filter_cutoff_hz(voice),
        }
    }
}

/// CC71 replaces the slot's Resonance, as on synth voices.
fn sample_filter_q(voice: &SampleVoice) -> f32 {
    let resonance = voice
        .filter_cc
        .resonance_cc
        .map_or(voice.filter_resonance, |cc| cc * 100.0);
    0.5 + (resonance.clamp(0.0, 100.0) / 100.0) * 11.5
}

/// CC74 moves the slot's Cutoff, its Filter Env and Key Tracking included, as on synth voices.
fn sample_filter_cutoff_hz(voice: &SampleVoice) -> f32 {
    voice
        .filter_cc
        .cutoff_cc
        .map_or(voice.filter_cutoff_hz, |cc| {
            voice.filter_cutoff_hz * super::render_voice::cc_cutoff_ratio(cc)
        })
}
