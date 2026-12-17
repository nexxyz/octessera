//! Pitch bend per instrument slot. A MIDI keyboard's pitch bend on channel n bends the Live Inst
//! of layer Ln, as its notes play there. An internal slot bends by its Bend Range (semitones at
//! a full bend) and gets its position as two engine Cc events; a MIDI Inst. slot sends the
//! keyboard's pitch bend on its own channel as it came, since the instrument on the other end
//! owns the range.

use super::{InstrumentType, NativeRunner, TriggerAction, LAYER_COUNT};
use crate::protocol::RunnerMessage;
use crate::runtime::MidiControlChange;
use platform_core::{MusicalEvent, INSTRUMENT_COUNT};
use realtime_engine::synth::{bend_position, BEND_LSB, BEND_MSB, MIRROR_BEND_LSB, MIRROR_BEND_MSB};
use std::time::{Duration, Instant};

pub(crate) const DEFAULT_BEND_RANGE: u8 = 2;
pub(crate) const MAX_BEND_RANGE: u8 = 24;
const CENTER: u16 = 8192;

/// The Transpose page's Bend Glide: how long the bend strip takes to reach a held position. The
/// spring back takes 15/8 of it, so the default 80 ms returns over 150 ms.
pub(crate) const DEFAULT_BEND_GLIDE_MS: u16 = 80;
pub(crate) const MAX_BEND_GLIDE_MS: i32 = 1000;
const SPRING_BACK_NUM: u64 = 15;
const SPRING_BACK_DEN: u64 = 8;
pub(crate) const BEND_GLIDE_KEY: &str = "play.transpose.bendGlideMs";
/// How long a MIDI Inst. slot's Bend row takes to ramp, as an internal slot's glide does.
const ROW_GLIDE: Duration = Duration::from_millis(10);

/// The strip's positions, left to right, as shares of each slot's Bend Range.
pub(super) const STRIP_PERCENT: [i16; 7] = [-100, -67, -33, 0, 33, 67, 100];

#[derive(Clone, Copy, Debug)]
struct StripGlide {
    from: f32,
    target: f32,
    started_at: Instant,
    duration: Duration,
}

/// A bend sent to a slot: where (the engine slot, or a MIDI channel) and its 14-bit position, and
/// the slot's share of its Bend Range that Send MIDI copies.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SentBend {
    external: bool,
    channel: u8,
    position: u16,
    share: u16,
}

#[derive(Clone, Debug)]
pub(super) struct SlotBends {
    /// The pitch bend each keyboard channel last sent, 14 bits.
    keyboard: [u16; LAYER_COUNT],
    /// The bend last sent to each slot's destination, `None` until one went out or after a reset.
    sent: [Option<SentBend>; INSTRUMENT_COUNT],
    /// A Link LFO on a slot's Bend row: the row's value with the LFO on it, in percent.
    lfo: [Option<f64>; INSTRUMENT_COUNT],
    /// The strip's current share of the Bend Range, -1 to +1, and the glide moving it.
    strip: f32,
    strip_glide: Option<StripGlide>,
    /// The strip column held down.
    strip_held: Option<usize>,
    /// The Bend Glide row, in ms.
    pub(super) glide_ms: u16,
    /// What a MIDI Inst. slot has sent of its Bend row so far (a share of the range, -1 to +1) and
    /// the glide still moving it to the row's value.
    row_shown: [f32; INSTRUMENT_COUNT],
    row_ramp: [Option<StripGlide>; INSTRUMENT_COUNT],
}

impl Default for SlotBends {
    fn default() -> Self {
        Self {
            keyboard: [CENTER; LAYER_COUNT],
            sent: [None; INSTRUMENT_COUNT],
            lfo: [None; INSTRUMENT_COUNT],
            strip: 0.0,
            strip_glide: None,
            strip_held: None,
            glide_ms: DEFAULT_BEND_GLIDE_MS,
            row_shown: [0.0; INSTRUMENT_COUNT],
            row_ramp: [None; INSTRUMENT_COUNT],
        }
    }
}

/// A 14-bit bend position as its share of the range either side of the center, -1 to 1.
pub(super) fn fraction(position: u16) -> f32 {
    (f32::from(position) - f32::from(CENTER)) / f32::from(CENTER)
}

fn cc_pair(channel: u8, position: u16) -> [MusicalEvent; 2] {
    cc_pair_on(channel, position, BEND_MSB, BEND_LSB)
}

fn cc_pair_on(channel: u8, position: u16, msb: u8, lsb: u8) -> [MusicalEvent; 2] {
    [
        MusicalEvent::Cc {
            channel,
            controller: msb,
            value: (position >> 7) as u8,
        },
        MusicalEvent::Cc {
            channel,
            controller: lsb,
            value: (position & 0x7F) as u8,
        },
    ]
}

impl NativeRunner {
    /// The bend of `slot` as a fraction of its range, -1 to +1: the keyboard's pitch bend on the
    /// channel of the layer whose Live Inst it is, the slot's Bend row, and the Transpose page's
    /// strip when a layer it is on plays the slot.
    fn slot_bend_fraction(&self, slot: usize) -> f32 {
        let hears_keyboard =
            self.instruments[slot].kind != InstrumentType::Midi || self.midi.notes_thru;
        let keyboard = (0..LAYER_COUNT)
            .filter(|&layer| hears_keyboard && self.layers[layer].link.live_target() == Some(slot))
            .map(|layer| fraction(self.slot_bends.keyboard[layer]))
            .sum::<f32>();
        let row = if self.instruments[slot].kind == InstrumentType::Midi {
            self.slot_bends.row_shown[slot]
        } else {
            self.bend_row_target(slot)
        };
        let strip = if self.slot_bends.strip != 0.0 && self.strip_bends_slot(slot) {
            self.slot_bends.strip
        } else {
            0.0
        };
        (keyboard + row + strip).clamp(-1.0, 1.0)
    }

    /// The Bend row's value for `slot` as a share of its range, with a Link LFO on it.
    fn bend_row_target(&self, slot: usize) -> f32 {
        self.slot_bends.lfo[slot]
            .map_or(f32::from(self.instruments[slot].bend_pct), |lfo| lfo as f32)
            / 100.0
    }

    /// Moves a MIDI Inst. slot's Bend row to `now` along its glide (the engine glides an internal
    /// slot's own), so the slot sends a pitch bend ramp, one value a tick, not a step.
    fn advance_midi_row_ramps(&mut self, now: Instant) {
        for slot in 0..INSTRUMENT_COUNT {
            if self.instruments[slot].kind != InstrumentType::Midi {
                self.slot_bends.row_ramp[slot] = None;
                self.slot_bends.row_shown[slot] = self.bend_row_target(slot);
                continue;
            }
            let target = self.bend_row_target(slot);
            let shown = self.slot_bends.row_shown[slot];
            let moving = self.slot_bends.row_ramp[slot].is_some_and(|ramp| ramp.target == target);
            if !moving && shown != target {
                self.slot_bends.row_ramp[slot] = Some(StripGlide {
                    from: shown,
                    target,
                    started_at: now,
                    duration: ROW_GLIDE,
                });
            }
            let Some(ramp) = self.slot_bends.row_ramp[slot] else {
                continue;
            };
            let progress = (now.saturating_duration_since(ramp.started_at).as_secs_f32()
                / ramp.duration.as_secs_f32())
            .clamp(0.0, 1.0);
            self.slot_bends.row_shown[slot] = ramp.from + (ramp.target - ramp.from) * progress;
            if progress >= 1.0 {
                self.slot_bends.row_shown[slot] = ramp.target;
                self.slot_bends.row_ramp[slot] = None;
            }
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

    /// A Link LFO's value for slot `index`'s Bend row, or `None` once it stops.
    pub(super) fn set_bend_row_lfo(&mut self, index: usize, value: Option<f64>) {
        if let Some(lfo) = self.slot_bends.lfo.get_mut(index) {
            *lfo = value;
        }
    }

    /// The strip column `x` (1..=7) goes down: its glide in starts, unless no layer that is on
    /// plays a slot it can bend, which Transpose refuses the same way.
    pub(super) fn press_bend_strip(&mut self, x: usize, now: Instant) {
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
    pub(super) fn release_bend_strip(&mut self, x: usize, now: Instant) {
        if self.slot_bends.strip_held == Some(x) {
            self.slot_bends.strip_held = None;
            let back = Duration::from_micros(
                u64::from(self.slot_bends.glide_ms) * 1000 * SPRING_BACK_NUM / SPRING_BACK_DEN,
            );
            self.glide_strip_to(0.0, back, now);
        }
    }

    pub(super) fn bend_strip_held(&self) -> Option<usize> {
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
    pub(super) fn next_bend_strip_deadline(&self) -> Option<Instant> {
        self.slot_bends
            .strip_glide
            .iter()
            .chain(self.slot_bends.row_ramp.iter().flatten())
            .filter_map(|glide| glide.started_at.checked_add(glide.duration))
            .min()
    }

    /// Moves the strip along its glide to `now` and queues the slots' new positions.
    pub(super) fn advance_bend_strip_at(&mut self, now: Instant) {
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

    pub(super) fn queue_slot_bends(&mut self) {
        self.queue_slot_bends_at(Instant::now());
    }

    /// Queues the position of every slot whose bend moved since it was last sent. A slot whose
    /// destination changed (its type, its MIDI channel) leaves the old one at center first, and
    /// one that stops copying its bend to MIDI out (MIDI Drum, Off) leaves its copy at center.
    pub(super) fn queue_slot_bends_at(&mut self, now: Instant) {
        self.advance_midi_row_ramps(now);
        for slot in 0..INSTRUMENT_COUNT {
            let fraction = self.slot_bend_fraction(slot);
            let (want, mirrors) = self.wanted_bend(slot, fraction);
            let mut sent = self.slot_bends.sent[slot];
            if let Some(old) =
                sent.filter(|old| (old.external, old.channel) != (want.external, want.channel))
            {
                if old.position != CENTER || old.share != CENTER {
                    self.send_bend(
                        SentBend {
                            position: CENTER,
                            share: CENTER,
                            ..old
                        },
                        old.share != CENTER,
                    );
                }
                sent = None;
            }
            let current = sent.unwrap_or(SentBend {
                position: CENTER,
                share: CENTER,
                ..want
            });
            if (current.position, current.share) == (want.position, want.share) {
                self.slot_bends.sent[slot] = sent.or(Some(current));
                continue;
            }
            self.slot_bends.sent[slot] = Some(want);
            self.send_bend(want, mirrors || current.share != want.share);
        }
    }

    /// Where `slot`'s bend goes and at what position, and whether Send MIDI copies it: an internal
    /// slot's own engine slot, a MIDI Inst.'s channel, and no bend (the slot's engine center) for
    /// a slot that cannot bend.
    fn wanted_bend(&self, slot: usize, fraction: f32) -> (SentBend, bool) {
        let instrument = &self.instruments[slot];
        let share = (f32::from(CENTER) + fraction * f32::from(CENTER))
            .round()
            .clamp(0.0, 16383.0) as u16;
        let mirrored = if instrument.bend_range == 0 {
            CENTER
        } else {
            share
        };
        let internal = |position, share| SentBend {
            external: false,
            channel: slot as u8,
            position,
            share,
        };
        match instrument.kind {
            InstrumentType::Synth
            | InstrumentType::Sampler
            | InstrumentType::Fm
            | InstrumentType::Pluck
            | InstrumentType::Drum => (
                internal(
                    bend_position(fraction * f32::from(instrument.bend_range)),
                    mirrored,
                ),
                true,
            ),
            InstrumentType::Midi => match instrument.midi_output_channel() {
                Some(channel) => (
                    SentBend {
                        external: true,
                        channel,
                        position: share,
                        share,
                    },
                    false,
                ),
                None => (internal(CENTER, CENTER), false),
            },
            InstrumentType::MidiDrum | InstrumentType::None => (internal(CENTER, CENTER), false),
        }
    }

    fn send_bend(&mut self, bend: SentBend, mirrors: bool) {
        if bend.external {
            self.pending_note_offs
                .midi
                .extend(cc_pair(bend.channel, bend.position));
            return;
        }
        self.pending_note_offs
            .audio
            .extend(cc_pair(bend.channel, bend.position));
        if mirrors {
            self.pending_note_offs.audio.extend(cc_pair_on(
                bend.channel,
                bend.share,
                MIRROR_BEND_MSB,
                MIRROR_BEND_LSB,
            ));
        }
    }

    /// A keyboard's pitch bend on `change.channel` bends the Live Inst of its layer.
    pub(super) fn send_keyboard_bend(
        &mut self,
        change: MidiControlChange,
    ) -> Result<Vec<RunnerMessage>, String> {
        let layer = usize::from(change.channel);
        if self.midi.notes_in && layer < LAYER_COUNT {
            self.slot_bends.keyboard[layer] = change.bend14();
            self.queue_slot_bends();
        }
        self.messages_without_snapshot()
    }

    /// Sends `slot`'s own bend again, which a Link Bend lane's latched value no longer matches.
    pub(super) fn resend_slot_bend(&mut self, slot: usize) {
        self.force_bend_resend(slot);
        self.queue_slot_bends();
    }

    /// Makes the next queue send `slot`'s bend whatever was sent last, where it was sent: a slot
    /// that moved since leaves that place at center first.
    fn force_bend_resend(&mut self, slot: usize) {
        let place = self.slot_bends.sent[slot].unwrap_or(self.wanted_bend(slot, 0.0).0);
        self.slot_bends.sent[slot] = Some(SentBend {
            position: u16::MAX,
            share: u16::MAX,
            ..place
        });
    }

    /// Sends `slot`'s bend again on the next queue when the slot can bend (any type but Off and
    /// MIDI Drum, a MIDI Inst. with a channel), and puts the place it last went at center when the
    /// slot moved: a tile's Bend lane may have bent either without `sent` knowing.
    pub(super) fn force_resting_bend(&mut self, slot: usize) {
        let want = self.wanted_bend(slot, 0.0).0;
        let moved = self.slot_bends.sent[slot]
            .is_some_and(|old| (old.external, old.channel) != (want.external, want.channel));
        let instrument = &self.instruments[slot];
        let can_bend = match instrument.kind {
            InstrumentType::Midi => instrument.midi_output_channel().is_some(),
            InstrumentType::MidiDrum | InstrumentType::None => false,
            _ => true,
        };
        if moved || can_bend {
            self.force_bend_resend(slot);
        }
    }

    /// A patch load: the Bend rows are live only, so they start at 0 again.
    pub(super) fn reset_bend_rows(&mut self) {
        for slot in 0..INSTRUMENT_COUNT {
            self.reset_bend_row(slot);
        }
    }

    /// `slot`'s Bend row back at 0, after a load or when Clone or Reset replaces the slot.
    pub(super) fn reset_bend_row(&mut self, slot: usize) {
        self.instruments[slot].bend_pct = 0;
        self.slot_bends.lfo[slot] = None;
        self.slot_bends.row_shown[slot] = 0.0;
        self.slot_bends.row_ramp[slot] = None;
    }

    /// Panic and a patch load: the live Bend rows and the strip come to rest too, and every slot
    /// that can bend sends its bend again, so a tile's latched bend goes to no bend as well; a
    /// slot that moved leaves its old place at center.
    pub(super) fn rest_all_bends(&mut self) {
        self.reset_bend_rows();
        for slot in 0..INSTRUMENT_COUNT {
            self.force_resting_bend(slot);
        }
        for slot in 0..INSTRUMENT_COUNT {
            let key = format!("instruments.{slot}.bend");
            self.menu.set_number_value_for_key(&key, 0);
            self.rebase_and_recompose_modulation_key(&key);
        }
        self.slot_bends.strip = 0.0;
        self.slot_bends.strip_glide = None;
        self.slot_bends.strip_held = None;
        self.reset_keyboard_bend(None);
    }

    /// Back to no keyboard bend: Reset All Controllers on `channel`, Notes In turning off, a
    /// Panic or a patch load. Every channel when `channel` is `None`.
    pub(super) fn reset_keyboard_bend(&mut self, channel: Option<u8>) {
        for (layer, position) in self.slot_bends.keyboard.iter_mut().enumerate() {
            if channel.is_none_or(|channel| usize::from(channel) == layer) {
                *position = CENTER;
            }
        }
        self.queue_slot_bends();
    }
}
