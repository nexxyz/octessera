//! A slot's live Bend row: its value with a Link LFO on it, and the short ramp a MIDI Inst. slot
//! sends it as.

use super::{BendGlide, SlotBends};
use crate::native_runner::{InstrumentType, NativeInstrumentSlot, NativeRunner};
use platform_core::INSTRUMENT_COUNT;
use std::time::{Duration, Instant};

/// How long a MIDI Inst. slot's Bend row takes to ramp, as an internal slot's glide does.
const ROW_GLIDE: Duration = Duration::from_millis(10);

impl SlotBends {
    /// The Bend row's value for `slot` as a share of its range, with a Link LFO on it.
    pub(super) fn bend_row_target(&self, instruments: &[NativeInstrumentSlot], slot: usize) -> f32 {
        self.lfo[slot].map_or(f32::from(instruments[slot].bend_pct), |lfo| lfo as f32) / 100.0
    }

    /// Moves a MIDI Inst. slot's Bend row to `now` along its glide (the engine glides an internal
    /// slot's own), so the slot sends a pitch bend ramp, one value a tick, not a step.
    pub(super) fn advance_midi_row_ramps(
        &mut self,
        instruments: &[NativeInstrumentSlot],
        now: Instant,
    ) {
        for slot in 0..INSTRUMENT_COUNT {
            if instruments[slot].kind != InstrumentType::Midi {
                self.row_ramp[slot] = None;
                self.row_shown[slot] = self.bend_row_target(instruments, slot);
                continue;
            }
            let target = self.bend_row_target(instruments, slot);
            let shown = self.row_shown[slot];
            let moving = self.row_ramp[slot].is_some_and(|ramp| ramp.target == target);
            if !moving && shown != target {
                self.row_ramp[slot] = Some(BendGlide {
                    from: shown,
                    target,
                    started_at: now,
                    duration: ROW_GLIDE,
                });
            }
            let Some(ramp) = self.row_ramp[slot] else {
                continue;
            };
            let progress = (now.saturating_duration_since(ramp.started_at).as_secs_f32()
                / ramp.duration.as_secs_f32())
            .clamp(0.0, 1.0);
            self.row_shown[slot] = ramp.from + (ramp.target - ramp.from) * progress;
            if progress >= 1.0 {
                self.row_shown[slot] = ramp.target;
                self.row_ramp[slot] = None;
            }
        }
    }
}

impl NativeRunner {
    /// Ends every MIDI Inst. slot's Bend row ramp at its target, as the ramp's time running out
    /// does, so a test needs no made-up time past its end.
    #[cfg(test)]
    pub(in crate::native_runner) fn finish_midi_row_ramps(&mut self) {
        for slot in 0..INSTRUMENT_COUNT {
            self.slot_bends.row_ramp[slot] = None;
            let target = self.slot_bends.bend_row_target(&self.instruments, slot);
            self.slot_bends.row_shown[slot] = target;
        }
    }

    /// A Link LFO's value for slot `index`'s Bend row, or `None` once it stops.
    pub(in crate::native_runner) fn set_bend_row_lfo(&mut self, index: usize, value: Option<f64>) {
        if let Some(lfo) = self.slot_bends.lfo.get_mut(index) {
            *lfo = value;
        }
    }
}
