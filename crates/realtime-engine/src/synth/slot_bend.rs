//! A slot's pitch bend as the engine receives it: two Control Change events on the slot, the
//! most significant 7 bits and then the least significant 7 bits, like a MIDI pitch bend, but
//! spanning plus and minus `BEND_SPAN_ST` semitones.

/// The Control Change number carrying a bend's most significant 7 bits.
pub const BEND_MSB: u8 = 128;
/// The Control Change number carrying a bend's least significant 7 bits; it applies the bend.
pub const BEND_LSB: u8 = 129;
/// The Control Change numbers the runtime uses on events to MIDI out for a channel pressure, and
/// for a poly pressure's key and then its pressure, which sends it: they ride the same events
/// as a bend.
pub const OUT_CHANNEL_PRESSURE: u8 = 130;
pub const OUT_POLY_KEY: u8 = 131;
pub const OUT_POLY_PRESSURE: u8 = 132;
/// An internal slot's bend as a share of its Bend Range, 14 bits with 8192 the center, which Send
/// MIDI All copies to MIDI out as the pitch bend; the runtime keeps it and the engine never
/// receives it.
pub const MIRROR_BEND_MSB: u8 = 133;
pub const MIRROR_BEND_LSB: u8 = 134;
/// The MIDI Control Change numbers a Link Filter Cutoff and Filter Res lane send, which an
/// internal slot plays as its filter cutoff and resonance.
pub const FILTER_CUTOFF_CC: u8 = 74;
pub const FILTER_RESONANCE_CC: u8 = 71;
/// Makes a slot forget a latched filter CC, as a Link filter lane switched off does: value
/// `FILTER_CUTOFF_CC` forgets its cutoff, `FILTER_RESONANCE_CC` its resonance, any other
/// nothing. For the engine only, MIDI out never sees it.
pub const FORGET_FILTER_CC: u8 = 135;
/// The semitones a full bend of 16383 or 0 reaches either side of the center, 8192.
pub const BEND_SPAN_ST: f32 = 24.0;

/// The 14-bit bend position as semitones.
pub fn bend_semitones(position: u16) -> f32 {
    ((f32::from(position) - 8192.0) / 8192.0 * BEND_SPAN_ST).clamp(-BEND_SPAN_ST, BEND_SPAN_ST)
}

/// The pitch ratio of a bend of `semitones`, exactly 1.0 at none, which is how a source tells a
/// bent slot from an unbent one. Every instrument takes its ratio from here.
pub(super) fn bend_ratio(semitones: f32) -> f64 {
    if semitones == 0.0 {
        1.0
    } else {
        f64::from(semitones / 12.0).exp2()
    }
}

/// The 14-bit bend position of `semitones`, nearest.
pub fn bend_position(semitones: f32) -> u16 {
    (8192.0 + semitones.clamp(-BEND_SPAN_ST, BEND_SPAN_ST) / BEND_SPAN_ST * 8192.0)
        .round()
        .clamp(0.0, 16383.0) as u16
}
