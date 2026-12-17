//! Pitch bend per instrument slot. A MIDI keyboard's pitch bend on channel n bends the Live Inst
//! of layer Ln, as its notes play there. An internal slot bends by its Bend Range (semitones at
//! a full bend) and gets its position as two engine Cc events; a MIDI Inst. slot sends the
//! keyboard's pitch bend on its own channel as it came, since the instrument on the other end
//! owns the range. A Link Bend lane's tile bend replaces the slot's own until that moves, and
//! goes out the same way, so what was sent tracks what each slot's place was last sent (a bend
//! sent with a later step's offset can still reach the wire after one queued since).

mod strip;

use super::modulation::RoutedMusicalEvents;
use super::{InstrumentType, NativeRunner, LAYER_COUNT};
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
pub(crate) const BEND_GLIDE_KEY: &str = "play.transpose.bendGlideMs";
/// How long a MIDI Inst. slot's Bend row takes to ramp, as an internal slot's glide does.
const ROW_GLIDE: Duration = Duration::from_millis(10);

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

/// A tile's bend latched from a Link Bend lane: its 14-bit share of the range, and the slot's own
/// bend (keyboard, row and strip) and its place (engine slot or MIDI channel, and type) when it
/// came; the slot drops it once either moves.
#[derive(Clone, Copy, Debug)]
struct LaneBend {
    share: u16,
    own: f32,
    place: (bool, u8, InstrumentType),
}

#[derive(Clone, Debug)]
pub(super) struct SlotBends {
    /// The pitch bend each keyboard channel last sent, 14 bits.
    keyboard: [u16; LAYER_COUNT],
    /// The bend last sent to each slot's destination, `None` until one went out or after a reset.
    sent: [Option<SentBend>; INSTRUMENT_COUNT],
    /// A Link LFO on a slot's Bend row: the row's value with the LFO on it, in percent.
    lfo: [Option<f64>; INSTRUMENT_COUNT],
    /// A Link Bend lane's last tile bend on each slot, until the slot's own bend moves.
    lane: [Option<LaneBend>; INSTRUMENT_COUNT],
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
            lane: [None; INSTRUMENT_COUNT],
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

/// Sends `bend` to the engine slot, with Send MIDI's copy of its share when `mirrors`, or to its
/// MIDI channel.
fn send_bend(
    bend: SentBend,
    mirrors: bool,
    audio: &mut Vec<MusicalEvent>,
    midi: &mut Vec<MusicalEvent>,
) {
    if bend.external {
        midi.extend(cc_pair(bend.channel, bend.position));
        return;
    }
    audio.extend(cc_pair(bend.channel, bend.position));
    if mirrors {
        audio.extend(cc_pair_on(
            bend.channel,
            bend.share,
            MIRROR_BEND_MSB,
            MIRROR_BEND_LSB,
        ));
    }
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

    /// A Link LFO's value for slot `index`'s Bend row, or `None` once it stops.
    pub(super) fn set_bend_row_lfo(&mut self, index: usize, value: Option<f64>) {
        if let Some(lfo) = self.slot_bends.lfo.get_mut(index) {
            *lfo = value;
        }
    }

    /// When the strip's glide or a MIDI Inst.'s Bend row ramp ends, for the host to tick until.
    pub(super) fn next_bend_deadline(&self) -> Option<Instant> {
        self.strip_glide_end()
            .into_iter()
            .chain(
                self.slot_bends
                    .row_ramp
                    .iter()
                    .flatten()
                    .filter_map(|ramp| ramp.started_at.checked_add(ramp.duration)),
            )
            .min()
    }

    /// Moves the strip and the Bend row ramps to `now` and queues the slots' new positions.
    pub(super) fn advance_bends_at(&mut self, now: Instant) {
        let gliding = self.advance_strip_glide(now);
        if gliding || self.slot_bends.row_ramp.iter().any(Option::is_some) {
            self.queue_slot_bends_at(now);
        }
    }

    pub(super) fn queue_slot_bends(&mut self) {
        self.queue_slot_bends_at(Instant::now());
    }

    /// Queues the position of every slot whose bend moved since it was last sent. A slot whose
    /// destination changed (its type, its MIDI channel) leaves the old one at center first, and
    /// one that stops copying its bend to MIDI out (MIDI Drum, Off) leaves its copy at center.
    pub(super) fn queue_slot_bends_at(&mut self, now: Instant) {
        self.advance_midi_row_ramps(now);
        let mut audio = std::mem::take(&mut self.pending_note_offs.audio);
        let mut midi = std::mem::take(&mut self.pending_note_offs.midi);
        for slot in 0..INSTRUMENT_COUNT {
            self.sync_slot_bend(slot, &mut audio, &mut midi);
        }
        self.pending_note_offs.audio = audio;
        self.pending_note_offs.midi = midi;
    }

    /// A Link Bend lane's tile bend `share` for `slot`, sent into `out` in order with the notes
    /// around it; it holds until the slot's own bend moves.
    pub(super) fn play_lane_bend(
        &mut self,
        slot: usize,
        share: u16,
        out: &mut RoutedMusicalEvents,
    ) {
        if slot >= INSTRUMENT_COUNT {
            return;
        }
        let own = self.slot_bend_fraction(slot);
        let (place, _) = self.wanted_bend(slot, own);
        self.slot_bends.lane[slot] = Some(LaneBend {
            share,
            own,
            place: (place.external, place.channel, self.instruments[slot].kind),
        });
        let resent = self.sync_slot_bend(slot, &mut out.audio, &mut out.midi);
        // Gear may share the channel with another slot or have lost the bend, so a tile always
        // sends it there, as each note did with its own bend before; the engine keeps one copy,
        // and at Bend Range 0, where an internal slot's copy stays at center, nothing goes again.
        if let (false, Some(bend)) = (resent, self.slot_bends.sent[slot]) {
            let copied = self.instruments[slot].bend_range != 0 || bend.share != CENTER;
            if bend.external {
                out.midi.extend(cc_pair(bend.channel, bend.position));
            } else if copied {
                out.audio.extend(cc_pair_on(
                    bend.channel,
                    bend.share,
                    MIRROR_BEND_MSB,
                    MIRROR_BEND_LSB,
                ));
            }
        }
    }

    /// Sends `slot`'s bend into `audio` and `midi` if it moved since it was last sent; true when
    /// its place got a bend.
    fn sync_slot_bend(
        &mut self,
        slot: usize,
        audio: &mut Vec<MusicalEvent>,
        midi: &mut Vec<MusicalEvent>,
    ) -> bool {
        let own = self.slot_bend_fraction(slot);
        let (mut want, mut mirrors) = self.wanted_bend(slot, own);
        let place = (want.external, want.channel);
        let kind = self.instruments[slot].kind;
        self.slot_bends.lane[slot] = self.slot_bends.lane[slot]
            .filter(|lane| lane.own == own && lane.place == (place.0, place.1, kind));
        if let Some(lane) = self.slot_bends.lane[slot] {
            (want, mirrors) = self.wanted_bend(slot, fraction(lane.share));
        }
        let mut sent = self.slot_bends.sent[slot];
        if let Some(old) = sent.filter(|old| (old.external, old.channel) != place) {
            if old.position != CENTER || old.share != CENTER {
                let rest = SentBend {
                    position: CENTER,
                    share: CENTER,
                    ..old
                };
                send_bend(rest, old.share != CENTER, audio, midi);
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
            return false;
        }
        self.slot_bends.sent[slot] = Some(want);
        send_bend(want, mirrors || current.share != want.share, audio, midi);
        true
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

    /// A Bend lane switched off: `slot` goes back to its own bend.
    pub(super) fn forget_lane_bend(&mut self, slot: usize) {
        self.slot_bends.lane[slot] = None;
        self.queue_slot_bends();
    }

    /// Panic: every slot that can bend (any type but Off and MIDI Drum, a MIDI Inst. while its
    /// MIDI Inst. toggle is on) sends its bend again on the next queue, whatever went last, so
    /// gear that lost it hears it.
    pub(super) fn resend_all_bends(&mut self) {
        for slot in 0..INSTRUMENT_COUNT {
            let instrument = &self.instruments[slot];
            let can_bend = match instrument.kind {
                InstrumentType::Midi => instrument.midi_output_channel().is_some(),
                InstrumentType::MidiDrum | InstrumentType::None => false,
                _ => true,
            };
            if let Some(sent) = self.slot_bends.sent[slot].as_mut().filter(|_| can_bend) {
                sent.position = u16::MAX;
                sent.share = u16::MAX;
            }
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
        self.slot_bends.lane[slot] = None;
        self.slot_bends.row_shown[slot] = 0.0;
        self.slot_bends.row_ramp[slot] = None;
    }

    /// Panic and a patch load: the live Bend rows, the Bend lanes' tile bends and the strip come
    /// to rest too; a slot the load moved leaves its old place at center.
    pub(super) fn rest_all_bends(&mut self) {
        self.reset_bend_rows();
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
