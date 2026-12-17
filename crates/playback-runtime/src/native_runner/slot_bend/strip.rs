//! The Transpose page's bend strip: a held column glides every slot a Play Transpose layer plays
//! to its share of the Bend Range, and letting go springs it back to no bend.

use super::StripGlide;
use crate::native_runner::{NativeRunner, TriggerAction, LAYER_COUNT};
use platform_core::INSTRUMENT_COUNT;
use std::time::{Duration, Instant};

const SPRING_BACK_NUM: u64 = 15;
const SPRING_BACK_DEN: u64 = 8;
/// The strip's positions, left to right, as shares of each slot's Bend Range.
pub(in crate::native_runner) const STRIP_PERCENT: [i16; 7] = [-100, -67, -33, 0, 33, 67, 100];

impl NativeRunner {
    /// Whether the strip bends `slot`: a layer Play Transpose is on for plays it, as its Live
    /// Inst or from a note mapping, under the same eligibility as Transpose.
    pub(super) fn strip_bends_slot(&self, slot: usize) -> bool {
        (0..LAYER_COUNT).any(|layer| {
            if !self.play_transpose_layer_on(layer) {
                return false;
            }
            let link = &self.layers[layer].link;
            [
                (link.activate.slot, link.activate.action),
                (link.stable.slot, link.stable.action),
                (link.deactivate.slot, link.deactivate.action),
                (link.live_slot, TriggerAction::NoteOn),
            ]
            .into_iter()
            .any(|(played, action)| {
                played == slot && self.play_transpose_target_eligible(slot, action)
            })
        })
    }

    /// The strip column `x` (1..=7) goes down: its glide in starts, unless no layer that is on
    /// plays a slot it can bend, which Transpose refuses the same way.
    pub(in crate::native_runner) fn press_bend_strip(&mut self, x: usize, now: Instant) {
        if !(0..INSTRUMENT_COUNT).any(|slot| self.strip_bends_slot(slot)) {
            return;
        }
        let percent = STRIP_PERCENT[x - 1];
        self.slot_bends.strip_held = Some(x);
        self.glide_strip_to(
            f32::from(percent) / 100.0,
            Duration::from_millis(u64::from(self.slot_bends.glide_ms)),
            now,
        );
        self.show_toast(format!("Bend {percent:+}%"));
    }

    /// The finger lifts: the strip springs back to no bend.
    pub(in crate::native_runner) fn release_bend_strip(&mut self, x: usize, now: Instant) {
        if self.slot_bends.strip_held == Some(x) {
            self.slot_bends.strip_held = None;
            let back = Duration::from_micros(
                u64::from(self.slot_bends.glide_ms) * 1000 * SPRING_BACK_NUM / SPRING_BACK_DEN,
            );
            self.glide_strip_to(0.0, back, now);
        }
    }

    pub(in crate::native_runner) fn bend_strip_held(&self) -> Option<usize> {
        self.slot_bends.strip_held
    }

    fn glide_strip_to(&mut self, target: f32, duration: Duration, now: Instant) {
        self.advance_bend_strip_at(now);
        self.slot_bends.strip_glide = Some(StripGlide {
            from: self.slot_bends.strip,
            target,
            started_at: now,
            duration,
        });
        self.advance_bend_strip_at(now);
    }

    /// When the strip's glide ends, for the host to tick until.
    pub(in crate::native_runner) fn next_bend_strip_deadline(&self) -> Option<Instant> {
        self.slot_bends
            .strip_glide
            .iter()
            .chain(self.slot_bends.row_ramp.iter().flatten())
            .filter_map(|glide| glide.started_at.checked_add(glide.duration))
            .min()
    }

    /// Moves the strip along its glide to `now` and queues the slots' new positions.
    pub(in crate::native_runner) fn advance_bend_strip_at(&mut self, now: Instant) {
        let Some(glide) = self.slot_bends.strip_glide else {
            if self.slot_bends.row_ramp.iter().any(Option::is_some) {
                self.queue_slot_bends_at(now);
            }
            return;
        };
        let progress = if glide.duration.is_zero() {
            1.0
        } else {
            (now.saturating_duration_since(glide.started_at)
                .as_secs_f32()
                / glide.duration.as_secs_f32())
            .clamp(0.0, 1.0)
        };
        self.slot_bends.strip = glide.from + (glide.target - glide.from) * progress;
        if progress >= 1.0 {
            self.slot_bends.strip = glide.target;
            self.slot_bends.strip_glide = None;
        }
        self.queue_slot_bends_at(now);
    }
}
