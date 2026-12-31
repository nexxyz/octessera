//! Pitch bend per instrument slot: what the player bends it by (`played_bends`), one value however
//! many layers play the slot, and its own Bend row. An internal slot bends by its Bend Range (semitones at
//! a full bend) and gets its position as two engine Cc events; a MIDI Inst. slot sends the
//! keyboard's pitch bend on its own channel as it came, since the instrument on the other end
//! owns the range. A Link Bend lane's tile bend replaces the slot's own (the strip and its row) until
//! that moves (or Stop, on an internal slot); the wheels' bend adds to either. All go out the same way,
//! so what was sent tracks what each slot's place was last sent (a bend sent with a later step's offset
//! can still reach the wire after one queued since).

mod bend_row;
mod bend_wire;
mod rest;

use bend_wire::{cc_pair, cc_pair_on, send_bend};

use super::modulation::RoutedMusicalEvents;
use super::{InstrumentType, NativeInstrumentSlot};
use platform_core::INSTRUMENT_COUNT;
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
/// bend (row and strip) and its place (engine slot or MIDI channel, and type) when it
/// came; the slot drops it once either moves.
#[derive(Clone, Copy, Debug)]
struct LaneBend {
    share: u16,
    own: f32,
    place: (bool, u8, InstrumentType),
}

#[derive(Clone, Debug)]
pub(super) struct SlotBends {
    /// What the strip bends each slot by, as a share of its range, as last handed over.
    strip: [f32; INSTRUMENT_COUNT],
    /// What the wheels bend each slot by, on top of its own or its tile's bend.
    wheels: [f32; INSTRUMENT_COUNT],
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
            strip: [0.0; INSTRUMENT_COUNT],
            wheels: [0.0; INSTRUMENT_COUNT],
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
    /// Hands `slot` what the strip and the wheels bend it by, as shares of its range.
    pub(super) fn set_played(&mut self, slot: usize, strip: f32, wheels: f32) {
        self.strip[slot] = strip;
        self.wheels[slot] = wheels;
    }

    /// The own bend of `slot` as a fraction of its range, -1 to +1: the strip's and its Bend row's.
    fn slot_bend_fraction(&self, instruments: &[NativeInstrumentSlot], slot: usize) -> f32 {
        let row = if instruments[slot].kind == InstrumentType::Midi {
            self.row_shown[slot]
        } else {
            self.bend_row_target(instruments, slot)
        };
        (self.strip[slot] + row).clamp(-1.0, 1.0)
    }

    /// When the next MIDI Inst.'s Bend row ramp ends.
    pub(super) fn row_ramp_end(&self) -> Option<Instant> {
        let ramps = self.row_ramp.iter().flatten();
        ramps
            .filter_map(|ramp| ramp.started_at.checked_add(ramp.duration))
            .min()
    }

    /// Sends into `out` the position of every slot whose bend moved since it was last sent. A slot
    /// whose destination changed (its type, its MIDI channel) leaves the old one at center first, and
    /// one that stops copying its bend to MIDI out (MIDI Drum, Off) leaves its copy at center.
    pub(super) fn send_moved(
        &mut self,
        instruments: &[NativeInstrumentSlot],
        now: Instant,
        out: &mut RoutedMusicalEvents,
    ) {
        self.advance_midi_row_ramps(instruments, now);
        for slot in 0..INSTRUMENT_COUNT {
            self.sync_slot_bend(instruments, slot, out);
        }
    }

    /// A Link Bend lane's tile bend `share` for `slot`, sent into `out` in order with the notes
    /// around it; it holds until the slot's own bend moves or, on an internal slot, Stop.
    pub(super) fn play_lane_bend(
        &mut self,
        instruments: &[NativeInstrumentSlot],
        slot: usize,
        share: u16,
        out: &mut RoutedMusicalEvents,
    ) {
        if !instruments.get(slot).is_some_and(takes_bend) {
            return;
        }
        let own = self.slot_bend_fraction(instruments, slot);
        let (place, _) = wanted_bend(instruments, slot, own);
        self.lane[slot] = Some(LaneBend {
            share,
            own,
            place: (place.external, place.channel, instruments[slot].kind),
        });
        let resent = self.sync_slot_bend(instruments, slot, out);
        // Gear may share the channel with another slot or have lost the bend, so a tile always
        // sends it there, as each note did with its own bend before; the engine keeps one copy,
        // and at Bend Range 0, where an internal slot's copy stays at center, nothing goes again.
        if let (false, Some(bend)) = (resent, self.sent[slot]) {
            let copied = instruments[slot].bend_range != 0;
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

    /// Sends `slot`'s bend into `out` if it moved since it was last sent; true when
    /// its place got a bend.
    fn sync_slot_bend(
        &mut self,
        instruments: &[NativeInstrumentSlot],
        slot: usize,
        out: &mut RoutedMusicalEvents,
    ) -> bool {
        let RoutedMusicalEvents { audio, midi, .. } = out;
        let own = self.slot_bend_fraction(instruments, slot);
        let (at_own, _) = wanted_bend(instruments, slot, own);
        let place = (at_own.external, at_own.channel);
        let kind = instruments[slot].kind;
        self.lane[slot] = self.lane[slot]
            .filter(|lane| lane.own == own && lane.place == (place.0, place.1, kind));
        let held = self.lane[slot].map_or(own, |lane| fraction(lane.share));
        let bend = (held + self.wheels[slot]).clamp(-1.0, 1.0);
        let (want, mirrors) = wanted_bend(instruments, slot, bend);
        let mut sent = self.sent[slot];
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
            self.sent[slot] = sent.or(Some(current));
            return false;
        }
        self.sent[slot] = Some(want);
        send_bend(want, mirrors || current.share != want.share, audio, midi);
        true
    }
}

/// Whether a bend is heard on `instrument`: any type but Off and MIDI Drum, a MIDI Inst. while its
/// MIDI Inst. toggle is on.
fn takes_bend(instrument: &NativeInstrumentSlot) -> bool {
    let kind = instrument.kind;
    kind.can_bend() && (!kind.is_midi() || instrument.midi_output_channel().is_some())
}

/// Where `slot`'s bend goes and at what position, and whether Send MIDI copies it: an internal
/// slot's own engine slot, a MIDI Inst.'s channel, and no bend (the slot's engine center) for
/// a slot that cannot bend.
fn wanted_bend(
    instruments: &[NativeInstrumentSlot],
    slot: usize,
    fraction: f32,
) -> (SentBend, bool) {
    let instrument = &instruments[slot];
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
