//! Pitch bend per instrument slot: what the player bends it by (`played_bends`), one value however
//! many layers play the slot, and its own Bend row. An internal slot bends by its Bend Range (semitones at
//! a full bend) and gets its position as two engine Cc events; a MIDI Inst. slot sends the
//! keyboard's pitch bend on its own channel as it came, since the instrument on the other end
//! owns the range. A Link Bend lane's tile bend replaces the slot's own until that moves (or
//! Stop, on an internal slot), and goes out the same way, so what was sent tracks what each
//! slot's place was last sent (a bend sent with a later step's offset can still reach the wire
//! after one queued since).

mod bend_row;
mod bend_wire;
mod rest;

use bend_wire::{cc_pair, cc_pair_on, send_bend};

use super::modulation::RoutedMusicalEvents;
use super::{InstrumentType, NativeRunner};
use platform_core::{MusicalEvent, INSTRUMENT_COUNT};
use realtime_engine::synth::{bend_position, MIRROR_BEND_LSB, MIRROR_BEND_MSB};
use std::time::{Duration, Instant};

pub(crate) const DEFAULT_BEND_RANGE: u8 = 2;
pub(crate) const MAX_BEND_RANGE: u8 = 24;
pub(super) const CENTER: u16 = 8192;

/// A bend moving from one share of the Bend Range to another.
#[derive(Clone, Copy, Debug)]
pub(super) struct BendGlide {
    pub(super) from: f32,
    pub(super) target: f32,
    pub(super) started_at: Instant,
    pub(super) duration: Duration,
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
    /// What the player bends each slot by, as a share of its range, as last handed over.
    played: [f32; INSTRUMENT_COUNT],
    /// The bend last sent to each slot's destination, `None` until one went out or after a reset.
    sent: [Option<SentBend>; INSTRUMENT_COUNT],
    /// A Link LFO on a slot's Bend row: the row's value with the LFO on it, in percent.
    lfo: [Option<f64>; INSTRUMENT_COUNT],
    /// A Link Bend lane's last tile bend on each slot, until the slot's own bend moves.
    lane: [Option<LaneBend>; INSTRUMENT_COUNT],
    /// What a MIDI Inst. slot has sent of its Bend row so far (a share of the range, -1 to +1) and
    /// the glide still moving it to the row's value.
    row_shown: [f32; INSTRUMENT_COUNT],
    row_ramp: [Option<BendGlide>; INSTRUMENT_COUNT],
}

impl Default for SlotBends {
    fn default() -> Self {
        Self {
            played: [0.0; INSTRUMENT_COUNT],
            sent: [None; INSTRUMENT_COUNT],
            lfo: [None; INSTRUMENT_COUNT],
            lane: [None; INSTRUMENT_COUNT],
            row_shown: [0.0; INSTRUMENT_COUNT],
            row_ramp: [None; INSTRUMENT_COUNT],
        }
    }
}

/// A 14-bit bend position as its share of the range either side of the center, -1 to 1.
pub(super) fn fraction(position: u16) -> f32 {
    (f32::from(position) - f32::from(CENTER)) / f32::from(CENTER)
}

impl SlotBends {
    pub(super) fn set_played(&mut self, slot: usize, share: f32) {
        self.played[slot] = share;
    }
}

impl NativeRunner {
    /// The bend of `slot` as a fraction of its range, -1 to +1: what the player bends it by and
    /// the slot's Bend row.
    fn slot_bend_fraction(&self, slot: usize) -> f32 {
        let row = if self.instruments[slot].kind == InstrumentType::Midi {
            self.slot_bends.row_shown[slot]
        } else {
            self.bend_row_target(slot)
        };
        (self.slot_bends.played[slot] + row).clamp(-1.0, 1.0)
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
        self.hand_over_played_bends();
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
    /// around it; it holds until the slot's own bend moves or, on an internal slot, Stop.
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
            let copied = self.instruments[slot].bend_range != 0;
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
        match (instrument.kind.can_bend(), instrument.kind.is_midi()) {
            (true, false) => (
                internal(
                    bend_position(fraction * f32::from(instrument.bend_range)),
                    mirrored,
                ),
                true,
            ),
            (true, true) => match instrument.midi_output_channel() {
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
            (false, _) => (internal(CENTER, CENTER), false),
        }
    }
}
