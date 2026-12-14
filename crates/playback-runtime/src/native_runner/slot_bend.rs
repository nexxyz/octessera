//! Pitch bend per instrument slot. A MIDI keyboard's pitch bend on channel n bends the Live Inst
//! of layer Ln, as its notes play there. An internal slot bends by its Bend Range (semitones at
//! a full bend) and gets its position as two engine Cc events; a MIDI Inst. slot sends the
//! keyboard's pitch bend on its own channel as it came, since the instrument on the other end
//! owns the range.

use super::{InstrumentType, NativeRunner, TriggerAction, LAYER_COUNT};
use crate::protocol::RunnerMessage;
use crate::runtime::{MidiControlChange, CHANNEL_PRESSURE, POLY_PRESSURE};
use platform_core::{MusicalEvent, INSTRUMENT_COUNT};
use realtime_engine::synth::{
    bend_position, BEND_LSB, BEND_MSB, MIRROR_BEND_LSB, MIRROR_BEND_MSB, OUT_CHANNEL_PRESSURE,
    OUT_POLY_KEY, OUT_POLY_PRESSURE,
};
use std::time::{Duration, Instant};

pub(crate) const DEFAULT_BEND_RANGE: u8 = 2;
pub(crate) const MAX_BEND_RANGE: u8 = 24;
const CENTER: u16 = 8192;

/// How long the Transpose page's bend strip takes to reach a held position, and to spring back.
const STRIP_GLIDE_IN: Duration = Duration::from_millis(80);
const STRIP_GLIDE_OUT: Duration = Duration::from_millis(150);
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
        let keyboard = (0..LAYER_COUNT)
            .filter(|&layer| self.layers[layer].link.live_target() == Some(slot))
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
        self.glide_strip_to(f32::from(percent) / 100.0, STRIP_GLIDE_IN, now);
        self.show_toast(format!("Bend {percent:+}%"));
    }

    /// The finger lifts: the strip springs back to no bend.
    pub(super) fn release_bend_strip(&mut self, x: usize, now: Instant) {
        if self.slot_bends.strip_held == Some(x) {
            self.slot_bends.strip_held = None;
            self.glide_strip_to(0.0, STRIP_GLIDE_OUT, now);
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
        let progress = (now
            .saturating_duration_since(glide.started_at)
            .as_secs_f32()
            / glide.duration.as_secs_f32())
        .clamp(0.0, 1.0);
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
    /// destination changed (its type, its MIDI channel) leaves the old one at center first.
    fn queue_slot_bends_at(&mut self, now: Instant) {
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
            self.send_bend(want, mirrors);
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
                    share,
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

    /// Notes Thru passes the keyboard's mod wheel (CC 1), sustain pedal (CC 64), channel pressure
    /// and poly pressure on to the MIDI Inst. slot its layer's Live Inst is, on that slot's
    /// channel; a poly pressure's key moves with In Transp. like the key's note.
    pub(super) fn forward_keyboard_control(&mut self, change: &MidiControlChange) {
        let layer = usize::from(change.channel);
        if !(self.midi.notes_in && self.midi.notes_thru) || layer >= LAYER_COUNT {
            return;
        }
        let Some(instrument) = self.layers[layer]
            .link
            .live_target()
            .and_then(|slot| self.instruments.get(slot))
            .filter(|instrument| instrument.kind == InstrumentType::Midi)
        else {
            return;
        };
        let Some(channel) = instrument.midi_output_channel() else {
            return;
        };
        let cc = |controller, value| MusicalEvent::Cc {
            channel,
            controller,
            value,
        };
        let events = match change.controller {
            1 | 64 => vec![cc(change.controller, change.value)],
            CHANNEL_PRESSURE => vec![cc(OUT_CHANNEL_PRESSURE, change.value)],
            POLY_PRESSURE => {
                let offset = if self.midi.notes_in_transpose {
                    self.play_transpose_offset_for_layer(layer)
                } else {
                    0
                };
                let note = (i16::from(change.detail) + i16::from(offset)).clamp(0, 127) as u8;
                vec![cc(OUT_POLY_KEY, note), cc(OUT_POLY_PRESSURE, change.value)]
            }
            _ => return,
        };
        self.pending_note_offs.midi.extend(events);
    }

    /// Sends `slot`'s own bend again, which a Link Bend lane's latched value no longer matches.
    pub(super) fn resend_slot_bend(&mut self, slot: usize) {
        if let Some(sent) = self.slot_bends.sent[slot].as_mut() {
            sent.position = u16::MAX;
            sent.share = u16::MAX;
        }
        self.queue_slot_bends();
    }

    /// A patch load: the Bend rows are live only, so they start at 0 again.
    pub(super) fn reset_bend_rows(&mut self) {
        for instrument in &mut self.instruments {
            instrument.bend_pct = 0;
        }
        self.slot_bends.lfo = [None; INSTRUMENT_COUNT];
        self.slot_bends.row_shown = [0.0; INSTRUMENT_COUNT];
        self.slot_bends.row_ramp = [None; INSTRUMENT_COUNT];
    }

    /// A patch load or Panic: every slot that was sent a bend goes to no bend.
    pub(super) fn reset_all_slot_bends(&mut self) {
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
