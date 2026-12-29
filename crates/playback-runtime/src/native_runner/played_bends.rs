//! What the player bends: a MIDI keyboard's pitch bend on channel n, which bends the Live Inst of
//! layer Ln as its notes play there, and the Transpose page's bend strip, whose held column glides
//! every slot a Play Transpose layer plays to its share of the Bend Range and springs back to no
//! bend once let go. Which slots they reach is Link's to say, so each slot is handed one bend,
//! theirs together, whenever a keyboard, the strip, a layer or an instrument moves one.

use super::slot_bend::{fraction, BendGlide, CENTER};
use super::{InstrumentType, NativeRunner, TriggerAction, LAYER_COUNT};
use crate::protocol::RunnerMessage;
use crate::runtime::MidiControlChange;
use platform_core::INSTRUMENT_COUNT;
use std::time::{Duration, Instant};

/// The Transpose page's Bend Glide: how long the bend strip takes to reach a held position. The
/// spring back takes 15/8 of it, so the default 80 ms returns over 150 ms.
pub(crate) const DEFAULT_BEND_GLIDE_MS: u16 = 80;
pub(crate) const MAX_BEND_GLIDE_MS: i32 = 1000;
pub(crate) const BEND_GLIDE_KEY: &str = "play.transpose.bendGlideMs";
const SPRING_BACK_NUM: u64 = 15;
const SPRING_BACK_DEN: u64 = 8;
/// The strip's positions, left to right, as shares of each slot's Bend Range.
pub(super) const STRIP_PERCENT: [i16; 7] = [-100, -67, -33, 0, 33, 67, 100];

#[derive(Clone, Debug)]
pub(super) struct PlayedBends {
    /// The pitch bend each keyboard channel last sent, 14 bits.
    keyboard: [u16; LAYER_COUNT],
    /// The strip's current share of the Bend Range, -1 to +1, and the glide moving it.
    strip: f32,
    strip_glide: Option<BendGlide>,
    /// The strip column held down.
    strip_held: Option<usize>,
    /// The Bend Glide row, in ms.
    pub(super) glide_ms: u16,
}

impl Default for PlayedBends {
    fn default() -> Self {
        Self {
            keyboard: [CENTER; LAYER_COUNT],
            strip: 0.0,
            strip_glide: None,
            strip_held: None,
            glide_ms: DEFAULT_BEND_GLIDE_MS,
        }
    }
}

impl NativeRunner {
    /// When the strip's glide or a MIDI Inst.'s Bend row ramp ends, for the host to tick until.
    pub(super) fn next_bend_deadline(&self) -> Option<Instant> {
        self.strip_glide_end()
            .into_iter()
            .chain(self.slot_bends.row_ramp_end())
            .min()
    }

    /// Moves the strip and the Bend row ramps to `now` and queues the slots' new positions.
    pub(super) fn advance_bends_at(&mut self, now: Instant) {
        if self.advance_strip_glide(now) || self.slot_bends.row_ramp_end().is_some() {
            self.queue_slot_bends_at(now);
        }
    }

    pub(super) fn queue_slot_bends(&mut self) {
        self.queue_slot_bends_at(Instant::now());
    }

    /// Hands every slot its played bend, as whatever moves one does, a keyboard, the strip, a
    /// layer or an instrument, and queues the bend of every slot that moved.
    pub(super) fn queue_slot_bends_at(&mut self, now: Instant) {
        for slot in 0..INSTRUMENT_COUNT {
            let share = self.played_bend(slot);
            self.slot_bends.set_played(slot, share);
        }
        let out = &mut self.pending_note_offs;
        self.slot_bends.send_moved(&self.instruments, now, out);
    }

    /// What the player bends `slot` by, as a share of its range: the keyboard's bend on the channel
    /// of each layer whose Live Inst it is, and the strip's when a layer Play Transpose is on for
    /// plays the slot.
    fn played_bend(&self, slot: usize) -> f32 {
        let hears_keyboard =
            self.instruments[slot].kind != InstrumentType::Midi || self.midi.notes_thru;
        let keyboard = (0..LAYER_COUNT)
            .filter(|&layer| hears_keyboard && self.layers[layer].link.live_target() == Some(slot))
            .map(|layer| fraction(self.played_bends.keyboard[layer]))
            .sum::<f32>();
        if self.played_bends.strip != 0.0 && self.strip_bends_slot(slot) {
            keyboard + self.played_bends.strip
        } else {
            keyboard
        }
    }

    /// Whether the strip bends `slot`: a layer Play Transpose is on for plays it, as its Live
    /// Inst or from a note mapping, under the same eligibility as Transpose.
    fn strip_bends_slot(&self, slot: usize) -> bool {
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
    pub(super) fn press_bend_strip(&mut self, x: usize, now: Instant) {
        if !(0..INSTRUMENT_COUNT).any(|slot| self.strip_bends_slot(slot)) {
            return;
        }
        let percent = STRIP_PERCENT[x - 1];
        self.played_bends.strip_held = Some(x);
        self.glide_strip_to(
            f32::from(percent) / 100.0,
            Duration::from_millis(u64::from(self.played_bends.glide_ms)),
            now,
        );
        self.show_toast(format!("Bend {percent:+}%"));
    }

    /// The finger lifts: the strip springs back to no bend.
    pub(super) fn release_bend_strip(&mut self, x: usize, now: Instant) {
        if self.played_bends.strip_held == Some(x) {
            self.played_bends.strip_held = None;
            let back = Duration::from_micros(
                u64::from(self.played_bends.glide_ms) * 1000 * SPRING_BACK_NUM / SPRING_BACK_DEN,
            );
            self.glide_strip_to(0.0, back, now);
        }
    }

    pub(super) fn bend_strip_held(&self) -> Option<usize> {
        self.played_bends.strip_held
    }

    fn glide_strip_to(&mut self, target: f32, duration: Duration, now: Instant) {
        self.advance_bends_at(now);
        self.played_bends.strip_glide = Some(BendGlide {
            from: self.played_bends.strip,
            target,
            started_at: now,
            duration,
        });
        self.advance_bends_at(now);
    }

    /// When the strip's glide ends.
    pub(super) fn strip_glide_end(&self) -> Option<Instant> {
        let glide = self.played_bends.strip_glide?;
        glide.started_at.checked_add(glide.duration)
    }

    /// Moves the strip along its glide to `now`; false while it is not gliding.
    pub(super) fn advance_strip_glide(&mut self, now: Instant) -> bool {
        let Some(glide) = self.played_bends.strip_glide else {
            return false;
        };
        let progress = if glide.duration.is_zero() {
            1.0
        } else {
            (now.saturating_duration_since(glide.started_at)
                .as_secs_f32()
                / glide.duration.as_secs_f32())
            .clamp(0.0, 1.0)
        };
        self.played_bends.strip = glide.from + (glide.target - glide.from) * progress;
        if progress >= 1.0 {
            self.played_bends.strip = glide.target;
            self.played_bends.strip_glide = None;
        }
        true
    }

    /// The strip at rest, with no finger on it.
    pub(super) fn rest_bend_strip(&mut self) {
        self.played_bends.strip = 0.0;
        self.played_bends.strip_glide = None;
        self.played_bends.strip_held = None;
    }

    /// A keyboard's pitch bend on `change.channel` bends the Live Inst of its layer.
    pub(super) fn send_keyboard_bend(
        &mut self,
        change: MidiControlChange,
    ) -> Result<Vec<RunnerMessage>, String> {
        let layer = usize::from(change.channel);
        if self.midi.notes_in && layer < LAYER_COUNT {
            self.played_bends.keyboard[layer] = change.bend14();
            self.queue_slot_bends();
        }
        self.messages_without_snapshot()
    }

    /// Back to no keyboard bend: Reset All Controllers on `channel`, Notes In turning off, a
    /// Panic or a patch load. Every channel when `channel` is `None`.
    pub(super) fn reset_keyboard_bend(&mut self, channel: Option<u8>) {
        for (layer, position) in self.played_bends.keyboard.iter_mut().enumerate() {
            if channel.is_none_or(|channel| usize::from(channel) == layer) {
                *position = CENTER;
            }
        }
        self.queue_slot_bends();
    }
}
