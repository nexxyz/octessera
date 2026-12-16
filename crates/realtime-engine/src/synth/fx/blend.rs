//! The dry/wet blends every effect shares. Each call site picks its style by the function it
//! calls, so no style is matched per sample; the amount is shaped at the call site.

type Frame = (f32, f32);

/// Mix 0 is the dry signal and mix 1 the wet signal; the dry signal falls as the wet one rises.
#[inline(always)]
pub(in crate::synth) fn crossfade(dry: f32, wet: f32, mix: f32) -> f32 {
    dry * (1.0 - mix) + wet * mix
}

#[inline(always)]
pub(in crate::synth) fn crossfade2(dry: Frame, wet: Frame, mix: f32) -> Frame {
    (crossfade(dry.0, wet.0, mix), crossfade(dry.1, wet.1, mix))
}

/// A crossfade that returns the dry frame untouched at mix 0, so -0.0 survives and a wet
/// signal that is not finite cannot leak through.
#[inline(always)]
pub(in crate::synth) fn crossfade_or_dry2(dry: Frame, wet: Frame, mix: f32) -> Frame {
    if mix == 0.0 {
        return dry;
    }
    crossfade2(dry, wet, mix)
}

/// Moves from the dry signal toward the wet one by `amount`.
#[inline(always)]
pub(in crate::synth) fn lerp2(dry: Frame, wet: Frame, amount: f32) -> Frame {
    (
        dry.0 + (wet.0 - dry.0) * amount,
        dry.1 + (wet.1 - dry.1) * amount,
    )
}

/// Adds the wet signal on top of the dry one, which stays at full level.
#[inline(always)]
pub(in crate::synth) fn send2(dry: Frame, wet: Frame, mix: f32) -> Frame {
    (dry.0 + wet.0 * mix, dry.1 + wet.1 * mix)
}
