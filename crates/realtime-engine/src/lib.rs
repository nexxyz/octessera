//! Realtime synth and sample rendering: voices, routing, FX buses, and the final stereo mix.
mod simd;
pub mod sine;

pub mod synth;

#[cfg(all(test, feature = "routing-tree-executor"))]
mod test_hang_guard;
